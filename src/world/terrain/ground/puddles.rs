/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The puddle map: where water stands, and in what order the ground goes
//! under as the water rises.
//!
//! One value per texel, the **bed**: 0 at the bottom of the deepest basins
//! and 1 on ground that never floods. The water level
//! (`SurfaceWater::puddles`, 0 to 1) floods every place whose bed lies
//! below it, to a depth of their difference. So puddles start in the
//! lowest spots, spread as it keeps raining and shrink back the same way.
//!
//! Basins are of three kinds:
//!
//! - the terrain's hollows (the ground map's wetness: ground lying below
//!   its surroundings), which hold the large, lasting pools;
//! - small dips a metre or three across on level ground, deepest on worn
//!   paths and bare soil, where the ground is packed and uneven.
//!
//! - on a road, the broken edges of the asphalt and the ruts of a track.
//!
//! Nothing stands on a slope. The ground shader adds the relief of the
//! surface itself to the bed, so a waterline follows the clods.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use super::{
    super::heightmap::Heightmap,
    map::{GroundMap, fill_rows},
};

/// Puddle map texels per metre.
const TEXELS_PER_METRE: f32 = 2.0;
/// Ground steeper than this holds no water (1 − the normal's Y; about 4°
/// and 12°).
const LEVEL_GROUND: (f32, f32) = (0.0025, 0.022);
/// Seed offset of the dips' noise.
const DIPS: u32 = 201;

/// The generated map, kept on the CPU for the sound of rain on water.
#[derive(Resource, Clone, Debug)]
pub struct PuddleMap {
    side: usize,
    origin: Vec2,
    texel: f32,
    beds: Vec<u8>,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl PuddleMap {
    pub fn generate(heightmap: &Heightmap, ground: &GroundMap, seed: u32) -> Self {
        let size = heightmap.size();
        let side = (size * TEXELS_PER_METRE) as usize;
        let texel = size / side as f32;
        let origin = heightmap.origin();
        let dips = Fbm::<Perlin>::new(seed + DIPS)
            .set_octaves(3)
            .set_frequency(1.0 / 2.6)
            .set_persistence(0.5);

        let mut beds = vec![0u8; side * side];
        fill_rows(&mut beds, side, |row, out| {
            let z = origin.y + (row as f32 + 0.5) * texel;
            for (col, out) in out.iter_mut().enumerate() {
                let x = origin.x + (col as f32 + 0.5) * texel;
                let cell = ground.cell_at(x, z);
                let slope = 1.0 - heightmap.normal_at(x, z).y;
                let level = 1.0 - smoothstep(LEVEL_GROUND.0, LEVEL_GROUND.1, slope);

                // Hollows: the wetter the ground map, the deeper.
                let hollow = smoothstep(0.5, 0.95, cell.wetness);
                // Dips: blobs of the noise, deep where the ground is worn
                // and bare, shallow under thick turf.
                let wide = dips.get([f64::from(x), f64::from(z)]) as f32;
                let dip = smoothstep(0.05, 0.55, wide);
                let worn = (0.3 + 0.7 * cell.trampled) * (1.0 - 0.55 * cell.coverage);
                // Roads: asphalt is crowned and breaks up along its
                // edges, so its water stands there; a track's wheel
                // strips are ruts, which fill first of all.
                let road = ground.road_at(x, z);
                let gutter = if road.sealed() {
                    0.75 * dip * (1.0 - smoothstep(0.3, 1.6, road.inside))
                } else {
                    0.0
                };
                let rut = 0.9 * road.strip() * smoothstep(-0.25, 0.3, wide);
                let basin = hollow.max(0.85 * dip * worn).max(gutter).max(rut) * level;
                *out = ((1.0 - basin).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        });
        Self {
            side,
            origin,
            texel,
            beds,
        }
    }

    /// A map from its stored beds (`super::cache`).
    pub(super) fn from_beds(heightmap: &Heightmap, beds: Vec<u8>) -> Option<Self> {
        let size = heightmap.size();
        let side = (size * TEXELS_PER_METRE) as usize;
        (beds.len() == side * side).then(|| Self {
            side,
            origin: heightmap.origin(),
            texel: size / side as f32,
            beds,
        })
    }

    /// The beds, row by row, for storing.
    pub(super) fn beds(&self) -> &[u8] {
        &self.beds
    }

    /// The bed at world XZ, 0 (deepest) to 1 (never floods).
    pub fn bed_at(&self, x: f32, z: f32) -> f32 {
        let last = self.side as f32 - 1.0;
        let col = ((x - self.origin.x) / self.texel).clamp(0.0, last) as usize;
        let row = ((z - self.origin.y) / self.texel).clamp(0.0, last) as usize;
        f32::from(self.beds[row * self.side + col]) / 255.0
    }

    /// The share of the ground within `radius` metres of a point that is
    /// under water at a level (0 to 1).
    pub fn water_share(&self, x: f32, z: f32, radius: f32, level: f32) -> f32 {
        if level <= 0.0 {
            return 0.0;
        }
        const STEPS: i32 = 8;
        let (mut wet, mut count) = (0u32, 0u32);
        for j in -STEPS..=STEPS {
            for i in -STEPS..=STEPS {
                let offset = Vec2::new(i as f32, j as f32) * (radius / STEPS as f32);
                if offset.length() > radius {
                    continue;
                }
                count += 1;
                wet += u32::from(self.bed_at(x + offset.x, z + offset.y) < level);
            }
        }
        wet as f32 / count.max(1) as f32
    }

    /// The map as an R8 texture with a box-filtered mip chain, sampled
    /// bilinearly and clamped at the edges.
    pub fn to_image(&self) -> Image {
        let mut data = self.beds.clone();
        let mut level = self.beds.clone();
        let mut side = self.side;
        let mut levels = 1;
        while side > 1 {
            let half = (side / 2).max(1);
            let mut next = Vec::with_capacity(half * half);
            for row in 0..half {
                for col in 0..half {
                    let sum: u32 = [(0, 0), (0, 1), (1, 0), (1, 1)]
                        .iter()
                        .map(|(dr, dc)| {
                            let r = (row * 2 + dr).min(side - 1);
                            let c = (col * 2 + dc).min(side - 1);
                            u32::from(level[r * side + c])
                        })
                        .sum();
                    next.push(((sum + 2) / 4) as u8);
                }
            }
            level = next;
            side = half;
            data.extend(&level);
            levels += 1;
        }
        let mut image = Image::new_uninit(
            Extent3d {
                width: self.side as u32,
                height: self.side as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            TextureFormat::R8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.data = Some(data);
        image.texture_descriptor.mip_level_count = levels;
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::ClampToEdge,
            address_mode_v: ImageAddressMode::ClampToEdge,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            ..default()
        });
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::terrain::{HillParams, ground::GROUND_SEED};

    /// Water spreads as the level rises, starts in few places, and never
    /// covers the land.
    #[test]
    fn puddles_grow_with_the_level() {
        let heightmap = Heightmap::generate(128, 1.0, HillParams::default());
        let ground = GroundMap::generate(&heightmap, GROUND_SEED, None);
        let map = PuddleMap::generate(&heightmap, &ground, GROUND_SEED);
        let covered = |level: f32| {
            map.beds
                .iter()
                .filter(|&&bed| f32::from(bed) / 255.0 < level)
                .count() as f32
                / map.beds.len() as f32
        };
        assert_eq!(covered(0.0), 0.0);
        let mut previous = 0.0;
        for step in 1..=10 {
            let share = covered(step as f32 / 10.0);
            assert!(share >= previous);
            previous = share;
        }
        assert!(
            covered(0.3) > 0.0 && covered(0.3) < 0.08,
            "{}",
            covered(0.3)
        );
        assert!(
            covered(1.0) > covered(0.3) && covered(1.0) < 0.5,
            "{}",
            covered(1.0)
        );
        assert_eq!(map.water_share(0.0, 0.0, 6.0, 0.0), 0.0);
        let around = map.water_share(0.0, 0.0, 60.0, 1.0);
        assert!((around - covered(1.0)).abs() < 0.25, "{around}");
    }
}
