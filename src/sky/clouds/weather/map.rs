/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The weather map: one tileable RGBA8 texture over [`MAP_TILE_METRES`],
//! made on the CPU at startup.
//!
//! - R: coverage field. Where it exceeds `1 − cover` there is cloud.
//! - G: cloud type variation around the preset's type.
//! - B, A: unused (precipitation is not modelled yet).
//!
//! Both fields are fBm sampled on a 4D torus, so the map wraps without a
//! seam, and both are histogram-equalised: their values are spread
//! uniformly over [0, 1]. A threshold of `1 − c` therefore covers exactly a
//! fraction `c` of the map, and the presets can state cover the way a
//! weather observer does (oktas / 8).

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

/// World metres covered by one repeat of the weather map.
pub const MAP_TILE_METRES: f32 = 40_960.0;
/// Weather map edge, texels (80 m each).
pub const MAP_SIZE: u32 = 512;

/// Builds the weather map. `size` is the edge in texels.
pub fn weather_map(size: u32, seed: u32) -> Image {
    // Torus radius sets the feature count per tile: coverage cells of about
    // 2.5 km (stratocumulus fields, cumulus clusters), type variations over
    // about 8 km. Three octaves only (finest about 600 m): the map is 2D, so
    // any finer detail would stand up through the layer as vertical columns
    // at the coverage edge. Smaller structure comes from the 3D noise.
    let coverage = Fbm::<Perlin>::new(seed).set_octaves(3).set_persistence(0.5);
    let kind = Fbm::<Perlin>::new(seed + 1)
        .set_octaves(3)
        .set_persistence(0.5);
    let torus = |u: f64, v: f64, radius: f64| {
        let (a, b) = (u * std::f64::consts::TAU, v * std::f64::consts::TAU);
        [
            a.cos() * radius,
            a.sin() * radius,
            b.cos() * radius,
            b.sin() * radius,
        ]
    };
    let count = (size * size) as usize;
    let mut fields = [Vec::with_capacity(count), Vec::with_capacity(count)];
    for y in 0..size {
        for x in 0..size {
            let (u, v) = (
                f64::from(x) / f64::from(size),
                f64::from(y) / f64::from(size),
            );
            fields[0].push(coverage.get(torus(u, v, 2.6)) as f32);
            fields[1].push(kind.get(torus(u, v, 0.9)) as f32);
        }
    }
    let [coverage, kind] = fields.map(|field| equalise(&field));
    let mut data = Vec::with_capacity(count * 4);
    for i in 0..count {
        data.extend_from_slice(&[unorm8(coverage[i]), unorm8(kind[i]), 0, 255]);
    }
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        label: Some("cloud_weather_map".into()),
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

/// Replaces each value by its rank, so the result is uniform on [0, 1].
fn equalise(values: &[f32]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&a, &b| values[a].total_cmp(&values[b]));
    let mut ranked = vec![0.0; values.len()];
    let scale = 1.0 / (values.len() - 1).max(1) as f32;
    for (rank, &index) in order.iter().enumerate() {
        ranked[index] = rank as f32 * scale;
    }
    ranked
}

fn unorm8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_and_is_uniform() {
        let size = 64;
        let image = weather_map(size, 5);
        let data = image.data.as_ref().unwrap();
        let s = size as usize;
        let at = |x: usize, y: usize, c: usize| f32::from(data[(y * s + x) * 4 + c]);
        let mut seam = 0.0f32;
        let mut inside = 0.0f32;
        for i in 0..s {
            for c in 0..2 {
                seam = seam.max((at(s - 1, i, c) - at(0, i, c)).abs());
                seam = seam.max((at(i, s - 1, c) - at(i, 0, c)).abs());
                inside = inside.max((at(31, i, c) - at(32, i, c)).abs());
            }
        }
        assert!(seam <= inside * 1.5 + 2.0, "seam {seam} vs inside {inside}");
        // A threshold of 1 - c covers a fraction c of the map.
        for cover in [0.1f32, 0.4, 0.75] {
            let threshold = (1.0 - cover) * 255.0;
            let covered = (0..s * s)
                .filter(|&i| f32::from(data[i * 4]) > threshold)
                .count();
            let fraction = covered as f32 / (s * s) as f32;
            assert!((fraction - cover).abs() < 0.02, "cover {cover}: {fraction}");
        }
    }
}
