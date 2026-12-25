/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The small waves of the water's surface, as a tiling texture of slopes
//! made here when the game starts: no file, and nothing downloaded.
//!
//! The surface is a sum of plane waves whose wave vectors are whole
//! numbers of cycles across the tile, so the texture repeats without a
//! seam. Short waves are lower than long ones, as on real water. What is
//! stored is the slope, not the height: the shader adds the slopes of the
//! copies it lays over each other and turns the sum into a normal, and a
//! box-filtered mip of slopes is still a slope.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// Texels a side.
pub const SIDE: usize = 256;
/// Plane waves in the sum.
const WAVES: u32 = 56;
/// Their cycles across the tile: from the longest to the shortest.
const CYCLES: (f32, f32) = (2.0, 22.0);
/// The stored slopes span this many root mean squares either way.
const RANGE: f32 = 3.5;

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn unit(x: u32) -> f32 {
    (hash(x) >> 8) as f32 / (1 << 24) as f32
}

/// The slopes of the tile, row by row: along U and along V, scaled so that
/// their root mean square is one.
pub fn slopes(seed: u32) -> Vec<Vec2> {
    use std::f32::consts::TAU;
    // Each wave: its whole cycles along U and V, its phase and its height.
    let waves: Vec<(Vec2, f32, f32)> = (0..WAVES)
        .map(|i| {
            let key = seed.wrapping_mul(0x9e37_79b9).wrapping_add(i * 4);
            let cycles = CYCLES.0 * (CYCLES.1 / CYCLES.0).powf(unit(key));
            let angle = TAU * unit(key + 1);
            let k = (Vec2::from_angle(angle) * cycles).round();
            // Height falls with the wave's length: the slope spectrum is
            // nearly level, a little stronger in the short waves.
            let height = 1.0 / k.length().max(1.0).powf(0.8);
            (k, TAU * unit(key + 2), height)
        })
        .collect();
    let mut out = vec![Vec2::ZERO; SIDE * SIDE];
    for (i, slope) in out.iter_mut().enumerate() {
        let uv = Vec2::new((i % SIDE) as f32, (i / SIDE) as f32) / SIDE as f32;
        for (k, phase, height) in &waves {
            // h = a sin(2 pi k.uv + phase); its gradient per tile.
            *slope += *k * (TAU * height * (TAU * k.dot(uv) + phase).cos());
        }
    }
    let rms = (out.iter().map(|s| s.length_squared()).sum::<f32>() / (2 * out.len()) as f32).sqrt();
    for slope in &mut out {
        *slope /= rms;
    }
    out
}

/// The slope texture: R and G the slopes along U and V, 0.5 level and
/// [`RANGE`] root mean squares to either end; repeating, with mips.
pub fn image(seed: u32) -> Image {
    let encode = |v: f32| ((v / RANGE * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut level: Vec<[u8; 4]> = slopes(seed)
        .iter()
        .map(|slope| [encode(slope.x), encode(slope.y), 0, 255])
        .collect();
    let mut data: Vec<u8> = level.iter().flatten().copied().collect();
    let (mut side, mut levels) = (SIDE, 1);
    while side > 1 {
        let half = side / 2;
        level = (0..half * half)
            .map(|i| {
                let (col, row) = (i % half * 2, i / half * 2);
                let mut sum = [0u32; 4];
                for (dc, dr) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    for (s, v) in sum.iter_mut().zip(level[(row + dr) * side + col + dc]) {
                        *s += u32::from(v);
                    }
                }
                sum.map(|s| ((s + 2) / 4) as u8)
            })
            .collect();
        data.extend(level.iter().flatten());
        side = half;
        levels += 1;
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slopes are those of a surface that repeats: they add up to
    /// nothing round the tile, they have the scale the shader expects, and
    /// few of them are cut off by the texture's range.
    #[test]
    fn the_ripples_tile_and_fit_their_range() {
        let slopes = slopes(7);
        let mean = slopes.iter().copied().sum::<Vec2>() / slopes.len() as f32;
        assert!(mean.length() < 1e-3, "mean slope {mean}");
        let rms = (slopes.iter().map(|s| s.length_squared()).sum::<f32>()
            / (2 * slopes.len()) as f32)
            .sqrt();
        assert!((rms - 1.0).abs() < 1e-3);
        let clipped = slopes
            .iter()
            .filter(|s| s.abs().max_element() > RANGE)
            .count();
        assert!(clipped * 200 < slopes.len(), "{clipped} slopes clipped");
        // Along any row the slope along U integrates to nothing: the
        // height comes back to where it started.
        for row in [0, 77, 255] {
            let sum: f32 = slopes[row * SIDE..(row + 1) * SIDE]
                .iter()
                .map(|s| s.x)
                .sum();
            assert!(sum.abs() / (SIDE as f32) < 1e-3, "row {row}: {sum}");
        }
        assert_ne!(slopes, super::slopes(8));

        let image = image(7);
        assert_eq!(image.texture_descriptor.mip_level_count, 9);
        // 256² and its mips down to one texel, four bytes each.
        assert_eq!(image.data.as_ref().unwrap().len(), 87_381 * 4);
    }
}
