/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Single-channel floating-point height maps (e.g. LOLA `ldem_64.tif`,
//! 23040 × 11520 float32 km) read with the `tiff` crate, which handles
//! 32/64-bit float greyscale that `image`'s `DynamicImage` cannot hold. The
//! file is read strip by strip (or whole, for tiled files) with limits lifted.

use std::{fs::File, io::BufReader, path::Path};

use tiff::decoder::{Decoder, DecodingResult, Limits};

use super::Progress;
use crate::filter::{AreaResampler, LinearImage};

type TiffDecoder = Decoder<BufReader<File>>;

fn open(path: &Path) -> Result<TiffDecoder, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Decoder::new(BufReader::with_capacity(1 << 20, file))
        .map(|d| d.with_limits(Limits::unlimited()))
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn dimensions(path: &Path) -> Result<(usize, usize), String> {
    let (w, h) = open(path)?
        .dimensions()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((w as usize, h as usize))
}

/// Float samples of a decoded chunk; NaN (no data) becomes 0.
fn floats(result: DecodingResult, path: &Path) -> Result<Vec<f32>, String> {
    let values = match result {
        DecodingResult::F32(v) => v,
        DecodingResult::F64(v) => v.into_iter().map(|x| x as f32).collect(),
        _ => {
            return Err(format!(
                "{}: height maps must be 32/64-bit float greyscale",
                path.display()
            ));
        }
    };
    Ok(values
        .into_iter()
        .map(|v| if v.is_nan() { 0.0 } else { v })
        .collect())
}

/// Decodes the height map and area-resamples it to `width × height`.
pub fn load(path: &Path, width: usize, height: usize) -> Result<LinearImage, String> {
    let mut decoder = open(path)?;
    let err = |e: tiff::TiffError| format!("{}: {e}", path.display());
    let (src_w, src_h) = decoder.dimensions().map_err(err)?;
    let (src_w, src_h) = (src_w as usize, src_h as usize);
    let color = decoder.colortype().map_err(err)?;
    if !matches!(color, tiff::ColorType::Gray(32 | 64)) {
        return Err(format!(
            "{}: expected float greyscale, found {color:?}",
            path.display()
        ));
    }
    println!("    streaming {src_w}x{src_h} {color:?} -> {width}x{height}");

    let mut resampler = AreaResampler::new(src_w, src_h, width, height, 1);
    let mut progress = Progress::new(src_h);
    match decoder.strip_count() {
        Ok(strips) => {
            let mut row = 0;
            for strip in 0..strips {
                let values = floats(decoder.read_chunk(strip).map_err(err)?, path)?;
                let rows = values.len() / src_w;
                resampler.push_rows(row, &values[..rows * src_w]);
                row += rows;
                progress.advance(rows);
            }
        }
        // Tiled: decode whole (the ~1 GB LOLA map fits in memory).
        Err(_) => {
            let values = floats(decoder.read_image().map_err(err)?, path)?;
            resampler.push_rows(0, &values);
            progress.advance(src_h);
        }
    }
    resampler.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_tiff_strips_are_streamed_and_resampled() {
        let dir = std::env::temp_dir().join("compress_textures_height_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("height.tif");
        let (w, h) = (16u32, 8u32);
        let data: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 * 0.5 - 2.0).collect();
        {
            let file = File::create(&path).unwrap();
            let mut encoder = tiff::encoder::TiffEncoder::new(file).unwrap();
            encoder
                .write_image::<tiff::encoder::colortype::Gray32Float>(w, h, &data)
                .unwrap();
        }
        assert_eq!(dimensions(&path).unwrap(), (16, 8));
        let out = load(&path, 8, 4).unwrap();
        assert_eq!(out.channels, 1);
        for y in 0..4 {
            for x in 0..8 {
                // Mean of columns 2x and 2x+1.
                let expected = ((2 * x) as f32 + 0.5) * 0.5 - 2.0;
                assert!((out.data[y * 8 + x] - expected).abs() < 1e-5);
            }
        }
        std::fs::remove_file(&path).ok();
    }
}
