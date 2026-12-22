/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! PNG / JPEG / TIFF through the `image` crate. These are decoded whole (the
//! 27360 × 13680 16-bit moon TIFF is ~2.2 GB), so `image`'s default 512 MiB
//! allocation limit is lifted.

use std::path::Path;

use image::{DynamicImage, ImageReader};
use rayon::prelude::*;

use super::Progress;
use crate::{
    color::{self, Transfer},
    filter::{AreaResampler, LinearImage},
};

/// Source rows converted and pushed per batch.
const BATCH_ROWS: usize = 64;

fn reader(path: &Path) -> Result<ImageReader<std::io::BufReader<std::fs::File>>, String> {
    let mut reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    reader.no_limits();
    Ok(reader)
}

pub fn dimensions(path: &Path) -> Result<(usize, usize), String> {
    let (w, h) = reader(path)?
        .into_dimensions()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((w as usize, h as usize))
}

pub fn load(
    path: &Path,
    transfer: Transfer,
    width: usize,
    height: usize,
) -> Result<LinearImage, String> {
    println!("    decoding {}", path.display());
    let image = reader(path)?
        .decode()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let (src_w, src_h) = (image.width() as usize, image.height() as usize);
    println!("    decoded {src_w}x{src_h} {:?}", image.color());
    let mut resampler = AreaResampler::new(src_w, src_h, width, height, 3);

    match &image {
        DynamicImage::ImageRgb16(buffer) => {
            let table = color::decode_table_u16(transfer);
            push(&mut resampler, buffer.as_raw(), src_w, src_h, 3, |v| {
                table[usize::from(v)]
            });
        }
        DynamicImage::ImageRgba16(buffer) => {
            let table = color::decode_table_u16(transfer);
            push(&mut resampler, buffer.as_raw(), src_w, src_h, 4, |v| {
                table[usize::from(v)]
            });
        }
        DynamicImage::ImageRgb8(buffer) => {
            let table = color::decode_table_u8(transfer);
            push(&mut resampler, buffer.as_raw(), src_w, src_h, 3, |v| {
                table[usize::from(v)]
            });
        }
        DynamicImage::ImageRgba8(buffer) => {
            let table = color::decode_table_u8(transfer);
            push(&mut resampler, buffer.as_raw(), src_w, src_h, 4, |v| {
                table[usize::from(v)]
            });
        }
        other => {
            let converted = other.to_rgb32f();
            let decode = |v: f32| match transfer {
                Transfer::Srgb => color::srgb_to_linear(v),
                Transfer::Linear => v,
            };
            push(&mut resampler, converted.as_raw(), src_w, src_h, 3, decode);
        }
    }
    drop(image);
    resampler.finish()
}

/// Decodes channel 0 of `path` (greyscale maps: roughness, occlusion,
/// height, alpha) as linear data and resamples it to `width × height`, one
/// channel.
pub fn load_channel(path: &Path, width: usize, height: usize) -> Result<LinearImage, String> {
    println!("    decoding {}", path.display());
    let image = reader(path)?
        .decode()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let (src_w, src_h) = (image.width() as usize, image.height() as usize);
    println!("    decoded {src_w}x{src_h} {:?}", image.color());
    let mut resampler = AreaResampler::new(src_w, src_h, width, height, 1);
    match &image {
        DynamicImage::ImageLuma16(buffer) => {
            push_channel(&mut resampler, buffer.as_raw(), src_w, src_h, 1, |v| {
                f32::from(v) / 65535.0
            });
        }
        DynamicImage::ImageLumaA16(buffer) => {
            push_channel(&mut resampler, buffer.as_raw(), src_w, src_h, 2, |v| {
                f32::from(v) / 65535.0
            });
        }
        DynamicImage::ImageLuma8(buffer) => {
            push_channel(&mut resampler, buffer.as_raw(), src_w, src_h, 1, |v| {
                f32::from(v) / 255.0
            });
        }
        DynamicImage::ImageLumaA8(buffer) => {
            push_channel(&mut resampler, buffer.as_raw(), src_w, src_h, 2, |v| {
                f32::from(v) / 255.0
            });
        }
        DynamicImage::ImageRgb16(buffer) => {
            push_channel(&mut resampler, buffer.as_raw(), src_w, src_h, 3, |v| {
                f32::from(v) / 65535.0
            });
        }
        DynamicImage::ImageRgba16(buffer) => {
            push_channel(&mut resampler, buffer.as_raw(), src_w, src_h, 4, |v| {
                f32::from(v) / 65535.0
            });
        }
        DynamicImage::ImageRgb8(buffer) => {
            push_channel(&mut resampler, buffer.as_raw(), src_w, src_h, 3, |v| {
                f32::from(v) / 255.0
            });
        }
        DynamicImage::ImageRgba8(buffer) => {
            push_channel(&mut resampler, buffer.as_raw(), src_w, src_h, 4, |v| {
                f32::from(v) / 255.0
            });
        }
        other => {
            let converted = other.to_luma32f();
            push_channel(&mut resampler, converted.as_raw(), src_w, src_h, 1, |v| v);
        }
    }
    drop(image);
    resampler.finish()
}

/// Decodes the alpha channel of `path` and resamples it to `width × height`,
/// one channel. A source without alpha is opaque.
pub fn load_alpha(path: &Path, width: usize, height: usize) -> Result<LinearImage, String> {
    println!("    decoding alpha of {}", path.display());
    let image = reader(path)?
        .decode()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let (src_w, src_h) = (image.width() as usize, image.height() as usize);
    let alpha: Vec<u8> = image.to_rgba8().pixels().map(|p| p.0[3]).collect();
    drop(image);
    let mut resampler = AreaResampler::new(src_w, src_h, width, height, 1);
    push_channel(&mut resampler, &alpha, src_w, src_h, 1, |v| {
        f32::from(v) / 255.0
    });
    resampler.finish()
}

/// Feeds channel 0 of interleaved samples (`channels` per pixel) to a
/// one-channel resampler.
fn push_channel<T: Copy + Sync>(
    resampler: &mut AreaResampler,
    samples: &[T],
    width: usize,
    height: usize,
    channels: usize,
    decode: impl Fn(T) -> f32 + Sync,
) {
    let mut progress = Progress::new(height);
    let mut rows = vec![0.0f32; BATCH_ROWS * width];
    for first in (0..height).step_by(BATCH_ROWS) {
        let count = BATCH_ROWS.min(height - first);
        let rows = &mut rows[..count * width];
        let src = &samples[first * width * channels..(first + count) * width * channels];
        rows.par_chunks_mut(width)
            .zip(src.par_chunks(width * channels))
            .for_each(|(dst, src)| {
                for (d, s) in dst.iter_mut().zip(src.chunks_exact(channels)) {
                    *d = decode(s[0]);
                }
            });
        resampler.push_rows(first, rows);
        progress.advance(count);
    }
}

/// Converts interleaved samples (`channels` per pixel, alpha ignored) to
/// linear RGB rows in parallel and feeds them to the resampler.
fn push<T: Copy + Sync>(
    resampler: &mut AreaResampler,
    samples: &[T],
    width: usize,
    height: usize,
    channels: usize,
    decode: impl Fn(T) -> f32 + Sync,
) {
    let mut progress = Progress::new(height);
    let mut rows = vec![0.0f32; BATCH_ROWS * width * 3];
    for first in (0..height).step_by(BATCH_ROWS) {
        let count = BATCH_ROWS.min(height - first);
        let rows = &mut rows[..count * width * 3];
        let src = &samples[first * width * channels..(first + count) * width * channels];
        rows.par_chunks_mut(width * 3)
            .zip(src.par_chunks(width * channels))
            .for_each(|(dst, src)| {
                for (d, s) in dst
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(src.chunks_exact(channels))
                {
                    d[0] = decode(s[0]);
                    d[1] = decode(s[1]);
                    d[2] = decode(s[2]);
                }
            });
        resampler.push_rows(first, rows);
        progress.advance(count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_16_bit_srgb_is_decoded_to_linear_and_resampled() {
        let dir = std::env::temp_dir().join("compress_textures_raster_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("grey.png");
        // 8×4 image, sRGB code 0.5 everywhere except one white pixel per 2×2.
        let mut img = image::ImageBuffer::<image::Rgb<u16>, Vec<u16>>::new(8, 4);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let v = if x % 2 == 0 && y % 2 == 0 {
                65535
            } else {
                32768
            };
            *p = image::Rgb([v, v, v]);
        }
        img.save(&path).unwrap();

        assert_eq!(dimensions(&path).unwrap(), (8, 4));
        let out = load(&path, Transfer::Srgb, 4, 2).unwrap();
        let grey = color::srgb_to_linear(32768.0 / 65535.0);
        let expected = (1.0 + 3.0 * grey) / 4.0;
        for v in &out.data {
            assert!((v - expected).abs() < 1e-5, "{v} vs {expected}");
        }
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn grey_png_channel_is_linear_and_resampled() {
        let dir = std::env::temp_dir().join("compress_textures_raster_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("grey16.png");
        // 4×2 16-bit greyscale: left half 0, right half full scale.
        let mut img = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::new(4, 2);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = image::Luma([if x < 2 { 0 } else { 65535 }]);
        }
        img.save(&path).unwrap();
        let out = load_channel(&path, 2, 1).unwrap();
        assert_eq!(out.channels, 1);
        assert_eq!(out.data, vec![0.0, 1.0]);
        let half = load_channel(&path, 1, 1).unwrap();
        assert!((half.data[0] - 0.5).abs() < 1e-6);
        std::fs::remove_file(&path).ok();
    }
}
