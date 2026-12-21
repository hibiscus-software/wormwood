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
//! - B: convective cells of about [`CELL_METRES`]: high in a cell's middle,
//!   low along its rim (Worley F1), bent by a domain warp so cells are
//!   irregular.
//! - A: a smooth thickness field over about 5 km.
//!
//! B and A set how thick each column of the deck is (`medium.wesl`), so a
//! closed deck has thick cells and thin lanes instead of an even sheet.
//!
//! R, G and A are fBm sampled on a 4D torus and B is a periodic cell
//! pattern, so the map wraps without a seam. All four are
//! histogram-equalised: their values are spread uniformly over [0, 1]. A
//! threshold of `1 − c` therefore covers exactly a fraction `c` of the map,
//! and the presets can state cover the way a weather observer does
//! (oktas / 8).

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
/// Size of the convective cells in the B channel, metres (stratocumulus
/// cells are 0.5 to 2 km across).
pub const CELL_METRES: f32 = 1_024.0;
/// How far the cell pattern is bent, in cells (domain warp).
const CELL_WARP: f32 = 0.45;
/// Sharpness of the smooth minimum in the cell distance, per cell (higher
/// is closer to the true nearest distance).
const CELL_SMOOTHING: f32 = 6.0;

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
    let thickness = Fbm::<Perlin>::new(seed + 2)
        .set_octaves(2)
        .set_persistence(0.5);
    let cells = Cells::new((MAP_TILE_METRES / CELL_METRES).round() as u32, seed);
    // Two fields that bend the cell pattern, so cells are not convex ovals.
    let warp = [seed + 3, seed + 4]
        .map(|seed| Fbm::<Perlin>::new(seed).set_octaves(3).set_persistence(0.5));
    let warp_amount = f64::from(CELL_WARP * CELL_METRES / MAP_TILE_METRES);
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
    let mut fields: [Vec<f32>; 4] = std::array::from_fn(|_| Vec::with_capacity(count));
    for y in 0..size {
        for x in 0..size {
            let (u, v) = (
                f64::from(x) / f64::from(size),
                f64::from(y) / f64::from(size),
            );
            fields[0].push(coverage.get(torus(u, v, 2.6)) as f32);
            fields[1].push(kind.get(torus(u, v, 0.9)) as f32);
            let bend = warp
                .each_ref()
                .map(|field| field.get(torus(u, v, 4.0)) * warp_amount);
            fields[2].push(cells.middle((u + bend[0]) as f32, (v + bend[1]) as f32));
            fields[3].push(thickness.get(torus(u, v, 1.3)) as f32);
        }
    }
    let [coverage, kind, cells, thickness] = fields.map(|field| equalise(&field));
    let mut data = Vec::with_capacity(count * 4);
    for i in 0..count {
        data.extend_from_slice(&[
            unorm8(coverage[i]),
            unorm8(kind[i]),
            unorm8(cells[i]),
            unorm8(thickness[i]),
        ]);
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

/// A periodic cell pattern: one jittered point per cell of an `n` × `n`
/// grid over the unit square, wrapping at its edges.
struct Cells {
    n: u32,
    points: Vec<Vec2>,
}

impl Cells {
    fn new(n: u32, seed: u32) -> Self {
        let n = n.max(1);
        let points = (0..n * n)
            .map(|i| {
                let h = hash(i ^ seed.wrapping_mul(0x9e37_79b9));
                let jitter = Vec2::new((h & 0xffff) as f32, (h >> 16) as f32) / 65_535.0;
                // Keep points off the cell rims so cells stay even in size.
                Vec2::new((i % n) as f32, (i / n) as f32) + 0.15 + 0.7 * jitter
            })
            .collect();
        Self { n, points }
    }

    /// How near (u, v) lies to its cell's point: 1 at the point, falling
    /// towards the rim shared with the next cell (1 − F1, F1 in cells).
    /// F1 is a smooth minimum ([`CELL_SMOOTHING`]), so the rims are rounded
    /// valleys instead of creases.
    fn middle(&self, u: f32, v: f32) -> f32 {
        let n = self.n as i32;
        let p = Vec2::new(u, v) * self.n as f32;
        let (cx, cy) = (p.x.floor() as i32, p.y.floor() as i32);
        let mut sum = 0.0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (x, y) = (cx + dx, cy + dy);
                let index = (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize;
                // The point's copy next to this cell (the grid wraps).
                let offset = Vec2::new((x - x.rem_euclid(n)) as f32, (y - y.rem_euclid(n)) as f32);
                let distance = p.distance(self.points[index] + offset);
                sum += (-CELL_SMOOTHING * distance).exp();
            }
        }
        1.0 + sum.ln() / CELL_SMOOTHING
    }
}

/// A 32-bit integer hash (Wellons' lowbias32).
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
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
            for c in 0..4 {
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
