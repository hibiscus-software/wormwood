/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! BC7 / BC6H block compression with Intel's ISPC kernels (`intel_tex_2`),
//! parallel over strips of block rows.

use half::f16;
use intel_tex_2::{RgSurface, RgbaSurface, bc5, bc6h, bc7};
use rayon::prelude::*;

use crate::{color, filter::LinearImage, format::Format};

/// Block rows compressed per task. One block row of a 16K level is 4096
/// blocks, so this gives a few hundred tasks for the large levels.
const BLOCK_ROWS_PER_TASK: usize = 4;

/// Largest finite half-float; BC6H UFLOAT cannot represent more.
const F16_MAX: f32 = 65504.0;

/// Compresses one level. Partial edge blocks are padded by clamping.
///
/// `Bc7Srgb` and `Bc6hUfloat` take linear RGB; `Bc7Unorm` takes three data
/// channels in [0, 1], stored as they are; `Bc5Unorm` takes two channels
/// already in [0, 1].
pub fn encode(image: &LinearImage, format: Format) -> Vec<u8> {
    let expected_channels = match format {
        Format::Bc5Unorm => 2,
        Format::Bc6hUfloat | Format::Bc7Srgb | Format::Bc7Unorm => 3,
    };
    assert_eq!(
        image.channels, expected_channels,
        "{format:?} input channels"
    );
    let blocks_x = image.width.div_ceil(4);
    let blocks_y = image.height.div_ceil(4);
    let row_bytes = blocks_x * format.block_bytes();
    let mut out = vec![0u8; row_bytes * blocks_y];

    out.par_chunks_mut(row_bytes * BLOCK_ROWS_PER_TASK)
        .enumerate()
        .for_each(|(task, blocks)| {
            let first_block_row = task * BLOCK_ROWS_PER_TASK;
            let block_rows = blocks.len() / row_bytes;
            let width = blocks_x * 4;
            let height = block_rows * 4;
            let y0 = first_block_row * 4;
            match format {
                Format::Bc7Srgb => {
                    let pixels = srgb8_strip(image, y0, width, height);
                    let surface = RgbaSurface {
                        data: &pixels,
                        width: width as u32,
                        height: height as u32,
                        stride: (width * 4) as u32,
                    };
                    bc7::compress_blocks_into(&bc7::opaque_slow_settings(), &surface, blocks);
                }
                Format::Bc7Unorm => {
                    let pixels = unorm8_rgba_strip(image, y0, width, height);
                    let surface = RgbaSurface {
                        data: &pixels,
                        width: width as u32,
                        height: height as u32,
                        stride: (width * 4) as u32,
                    };
                    bc7::compress_blocks_into(&bc7::opaque_slow_settings(), &surface, blocks);
                }
                Format::Bc6hUfloat => {
                    let pixels = half_strip(image, y0, width, height);
                    let surface = RgbaSurface {
                        data: &pixels,
                        width: width as u32,
                        height: height as u32,
                        stride: (width * 8) as u32,
                    };
                    bc6h::compress_blocks_into(&bc6h::slow_settings(), &surface, blocks);
                }
                Format::Bc5Unorm => {
                    let pixels = unorm8_rg_strip(image, y0, width, height);
                    let surface = RgSurface {
                        data: &pixels,
                        width: width as u32,
                        height: height as u32,
                        stride: (width * 2) as u32,
                    };
                    bc5::compress_blocks_into(&surface, blocks);
                }
            }
        });
    out
}

/// Compresses one level of a cut-out colour map as BC7 sRGB with alpha:
/// `colour` is linear RGB, `alpha` one channel of the same size.
pub fn encode_with_alpha(colour: &LinearImage, alpha: &LinearImage) -> Vec<u8> {
    assert_eq!(colour.channels, 3, "colour channels");
    assert_eq!(alpha.channels, 1, "alpha channels");
    assert_eq!(
        (colour.width, colour.height),
        (alpha.width, alpha.height),
        "colour and alpha size"
    );
    let format = Format::Bc7Srgb;
    let blocks_x = colour.width.div_ceil(4);
    let blocks_y = colour.height.div_ceil(4);
    let row_bytes = blocks_x * format.block_bytes();
    let mut out = vec![0u8; row_bytes * blocks_y];
    out.par_chunks_mut(row_bytes * BLOCK_ROWS_PER_TASK)
        .enumerate()
        .for_each(|(task, blocks)| {
            let width = blocks_x * 4;
            let height = blocks.len() / row_bytes * 4;
            let y0 = task * BLOCK_ROWS_PER_TASK * 4;
            let mut pixels = srgb8_strip(colour, y0, width, height);
            for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (i % width).min(alpha.width - 1);
                let y = (y0 + i / width).min(alpha.height - 1);
                let a = alpha.data[y * alpha.width + x];
                let a = if a.is_nan() { 0.0 } else { a.clamp(0.0, 1.0) };
                pixel[3] = (a * 255.0 + 0.5) as u8;
            }
            let surface = RgbaSurface {
                data: &pixels,
                width: width as u32,
                height: height as u32,
                stride: (width * 4) as u32,
            };
            bc7::compress_blocks_into(&bc7::alpha_slow_settings(), &surface, blocks);
        });
    out
}

/// RGBA8 sRGB strip (alpha 255), `width × height` pixels starting at row `y0`.
fn srgb8_strip(image: &LinearImage, y0: usize, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in y0..y0 + height {
        for x in 0..width {
            let p = image.pixel_clamped(x, y);
            pixels.extend_from_slice(&[
                color::linear_to_srgb_u8(p[0]),
                color::linear_to_srgb_u8(p[1]),
                color::linear_to_srgb_u8(p[2]),
                255,
            ]);
        }
    }
    pixels
}

/// RGBA8 UNORM strip (alpha 255) from a three-channel data image in [0, 1].
fn unorm8_rgba_strip(image: &LinearImage, y0: usize, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in y0..y0 + height {
        for x in 0..width {
            for v in image.pixel_clamped(x, y) {
                let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
                pixels.push((v * 255.0 + 0.5) as u8);
            }
            pixels.push(255);
        }
    }
    pixels
}

/// RG8 UNORM strip from a two-channel image in [0, 1].
fn unorm8_rg_strip(image: &LinearImage, y0: usize, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width * height * 2);
    for y in y0..y0 + height {
        let row = image.row(y.min(image.height - 1));
        for x in 0..width {
            let x = x.min(image.width - 1);
            for v in &row[x * 2..x * 2 + 2] {
                let v = if v.is_nan() { 0.5 } else { v.clamp(0.0, 1.0) };
                pixels.push((v * 255.0 + 0.5) as u8);
            }
        }
    }
    pixels
}

/// RGBA16F strip (alpha 1), little-endian bytes as the ISPC BC6H kernel
/// expects. Values are clamped to the representable unsigned range.
fn half_strip(image: &LinearImage, y0: usize, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width * height * 8);
    let one = f16::from_f32(1.0).to_bits().to_le_bytes();
    for y in y0..y0 + height {
        for x in 0..width {
            for v in image.pixel_clamped(x, y) {
                let v = if v.is_nan() {
                    0.0
                } else {
                    v.clamp(0.0, F16_MAX)
                };
                pixels.extend_from_slice(&f16::from_f32(v).to_bits().to_le_bytes());
            }
            pixels.extend_from_slice(&one);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: usize, height: usize, scale: f32) -> LinearImage {
        let mut data = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let v = (y as f32 + 0.5) / height as f32;
                data.extend_from_slice(&[u * scale, v * scale, (1.0 - u) * scale]);
            }
        }
        LinearImage {
            width,
            height,
            channels: 3,
            data,
        }
    }

    /// Decodes BC7 to RGBA8 with `bcdec_rs` (independent decoder).
    fn decode_bc7(blocks: &[u8], width: usize, height: usize) -> Vec<u8> {
        let bx = width.div_ceil(4);
        let by = height.div_ceil(4);
        let mut out = vec![0u8; bx * 4 * by * 4 * 4];
        let pitch = bx * 4 * 4;
        for j in 0..by {
            for i in 0..bx {
                let block = &blocks[(j * bx + i) * 16..][..16];
                bcdec_rs::bc7(block, &mut out[j * 4 * pitch + i * 16..], pitch);
            }
        }
        out
    }

    fn decode_bc6h(blocks: &[u8], width: usize, height: usize) -> Vec<f32> {
        let bx = width.div_ceil(4);
        let by = height.div_ceil(4);
        let pitch = bx * 4 * 3;
        let mut out = vec![0f32; pitch * by * 4];
        for j in 0..by {
            for i in 0..bx {
                let block = &blocks[(j * bx + i) * 16..][..16];
                bcdec_rs::bc6h_float(block, &mut out[j * 4 * pitch + i * 12..], pitch, false);
            }
        }
        out
    }

    #[test]
    fn bc7_keeps_alpha() {
        let image = gradient(32, 32, 1.0);
        let alpha = LinearImage {
            width: 32,
            height: 32,
            channels: 1,
            data: (0..32 * 32)
                .map(|i| if i % 32 < 16 { 0.0 } else { 1.0 })
                .collect(),
        };
        let blocks = encode_with_alpha(&image, &alpha);
        let decoded = decode_bc7(&blocks, 32, 32);
        for (i, texel) in decoded.chunks_exact(4).enumerate() {
            let want = if i % 32 < 16 { 0 } else { 255 };
            assert!(
                (i32::from(texel[3]) - want).abs() <= 3,
                "{} at {i}",
                texel[3]
            );
        }
    }

    #[test]
    fn bc7_round_trip_is_close_in_srgb() {
        let image = gradient(64, 32, 1.0);
        let blocks = encode(&image, Format::Bc7Srgb);
        assert_eq!(blocks.len(), Format::Bc7Srgb.level_bytes(64, 32));
        let decoded = decode_bc7(&blocks, 64, 32);
        let mut max_error = 0i32;
        for y in 0..32 {
            for x in 0..64 {
                let p = image.pixel_clamped(x, y);
                let d = &decoded[(y * 64 + x) * 4..][..4];
                for c in 0..3 {
                    let expected = i32::from(color::linear_to_srgb_u8(p[c]));
                    max_error = max_error.max((expected - i32::from(d[c])).abs());
                }
                assert_eq!(d[3], 255);
            }
        }
        // Independent R/G gradients are a 2D colour distribution, the hard case
        // for BC7; a few code values of error is normal.
        assert!(max_error <= 5, "BC7 max error {max_error}");
    }

    #[test]
    fn bc6h_round_trip_is_close_relative() {
        // Colours on a line through RGB (BC6H stores one index per texel for
        // all channels), spanning a wide HDR range: 200..2000.
        let (w, h) = (32, 16);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let t = 200.0 + 1800.0 * (x + y) as f32 / (w + h) as f32;
                data.extend_from_slice(&[t, 0.7 * t, 0.4 * t]);
            }
        }
        let image = LinearImage {
            width: w,
            height: h,
            channels: 3,
            data,
        };
        let blocks = encode(&image, Format::Bc6hUfloat);
        let decoded = decode_bc6h(&blocks, 32, 16);
        let pitch = 32 * 3;
        let mut max_rel = 0.0f32;
        for y in 0..16 {
            for x in 0..32 {
                let p = image.pixel_clamped(x, y);
                for c in 0..3 {
                    let got = decoded[y * pitch + x * 3 + c];
                    let rel = (got - p[c]).abs() / p[c];
                    max_rel = max_rel.max(rel);
                }
            }
        }
        assert!(max_rel < 0.04, "BC6H max relative error {max_rel}");
    }

    #[test]
    fn bc5_round_trip_is_close() {
        let (w, h) = (64, 32);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&[x as f32 / (w - 1) as f32, y as f32 / (h - 1) as f32]);
            }
        }
        let image = LinearImage {
            width: w,
            height: h,
            channels: 2,
            data,
        };
        let blocks = encode(&image, Format::Bc5Unorm);
        assert_eq!(blocks.len(), Format::Bc5Unorm.level_bytes(w, h));
        let bx = w / 4;
        let pitch = w * 2;
        let mut decoded = vec![0u8; w * h * 2];
        for j in 0..h / 4 {
            for i in 0..bx {
                let block = &blocks[(j * bx + i) * 16..][..16];
                bcdec_rs::bc5(block, &mut decoded[j * 4 * pitch + i * 8..], pitch, false);
            }
        }
        for (got, want) in decoded.iter().zip(&image.data) {
            let want = (want * 255.0 + 0.5) as i32;
            assert!((i32::from(*got) - want).abs() <= 2, "{got} vs {want}");
        }
    }

    #[test]
    fn bc6h_clamps_out_of_range() {
        let image = LinearImage {
            width: 4,
            height: 4,
            channels: 3,
            data: [-1.0f32, f32::NAN, 1.0e9].repeat(16),
        };
        let decoded = decode_bc6h(&encode(&image, Format::Bc6hUfloat), 4, 4);
        for p in decoded.as_chunks::<3>().0 {
            assert!(p[0].abs() < 1e-3);
            assert!(p[1].abs() < 1e-3);
            assert!((p[2] - F16_MAX).abs() / F16_MAX < 0.02, "{}", p[2]);
        }
    }

    #[test]
    fn tiny_and_odd_levels_are_padded_to_whole_blocks() {
        for (w, h) in [(1, 1), (2, 1), (5, 3), (17, 9)] {
            let image = gradient(w, h, 1.0);
            for format in [Format::Bc7Srgb, Format::Bc6hUfloat] {
                let blocks = encode(&image, format);
                assert_eq!(blocks.len(), format.level_bytes(w, h), "{format:?} {w}x{h}");
            }
            // A 1×1 constant decodes to that colour in every texel.
            if (w, h) == (1, 1) {
                let decoded = decode_bc7(&encode(&image, Format::Bc7Srgb), 1, 1);
                let p = image.pixel_clamped(0, 0);
                for c in 0..3 {
                    let expected = i32::from(color::linear_to_srgb_u8(p[c]));
                    assert!((expected - i32::from(decoded[c])).abs() <= 1);
                }
            }
        }
    }
}
