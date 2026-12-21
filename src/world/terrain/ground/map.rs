/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground map: one RGBA texture over the whole terrain that decides what
//! grows where. The ground material and the grass both read it, so bare
//! patches in the grass line up with soil and mud underneath.
//!
//! Channels, all in [0, 1]:
//! - R, **coverage**: grass density, from full cover to bare ground.
//! - G, **wetness**: standing damp in hollows; mud where high.
//! - B, **trampled**: worn paths and flattened spots; blades lie down there.
//! - A, **dead**: share of dead blades, varying over tens of metres.
//!
//! Everything is deterministic from the seed and the heightmap.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use super::super::heightmap::Heightmap;

/// Ground map texels per metre.
pub const TEXELS_PER_METRE: f32 = 2.0;

/// What the ground map says about one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundCell {
    pub coverage: f32,
    pub wetness: f32,
    pub trampled: f32,
    pub dead: f32,
}

/// The generated map, kept on the CPU for placement and tests.
#[derive(Resource, Clone, Debug)]
pub struct GroundMap {
    /// Texels per side.
    side: usize,
    /// World XZ of the map's (0, 0) corner.
    origin: Vec2,
    /// Metres per texel.
    texel: f32,
    texels: Vec<[u8; 4]>,
}

/// Seed offsets of the noise layers, so each layer is independent.
mod layer {
    pub const PATCHES: u32 = 101;
    pub const FINE: u32 = 102;
    pub const PATHS: u32 = 103;
    pub const SPOTS: u32 = 104;
    pub const DEAD: u32 = 105;
    pub const DAMP: u32 = 106;
}

impl GroundMap {
    /// Generates the map over the heightmap's square.
    pub fn generate(heightmap: &Heightmap, seed: u32) -> Self {
        let size = heightmap.size();
        let side = (size * TEXELS_PER_METRE) as usize;
        let texel = size / side as f32;
        let origin = heightmap.origin();

        let patches = Fbm::<Perlin>::new(seed + layer::PATCHES)
            .set_octaves(4)
            .set_frequency(1.0 / 28.0)
            .set_persistence(0.5);
        let fine = Fbm::<Perlin>::new(seed + layer::FINE)
            .set_octaves(3)
            .set_frequency(1.0 / 5.0)
            .set_persistence(0.55);
        let paths = Perlin::new(seed + layer::PATHS);
        let spots = Fbm::<Perlin>::new(seed + layer::SPOTS)
            .set_octaves(3)
            .set_frequency(1.0 / 9.0);
        let dead = Fbm::<Perlin>::new(seed + layer::DEAD)
            .set_octaves(3)
            .set_frequency(1.0 / 45.0);
        let damp = Fbm::<Perlin>::new(seed + layer::DAMP)
            .set_octaves(3)
            .set_frequency(1.0 / 12.0);
        let hollows = Hollows::new(heightmap);

        let mut texels = Vec::with_capacity(side * side);
        for row in 0..side {
            for col in 0..side {
                let x = origin.x + (col as f32 + 0.5) * texel;
                let z = origin.y + (row as f32 + 0.5) * texel;
                let p = [f64::from(x), f64::from(z)];

                // Damp ground collects in hollows deeper than ~15 cm below
                // the surrounding 25 m; noise breaks up the edges.
                let depth = hollows.depth_at(heightmap, x, z);
                let wetness = (smoothstep(0.15, 0.9, depth) + 0.35 * damp.get(p) as f32 + 0.1)
                    .clamp(0.0, 1.0);

                // Winding desire paths along a noise contour, 0.5 to 2 m wide
                // with soft, uneven edges, plus scattered trampled spots.
                let contour = paths.get([p[0] / 70.0, p[1] / 70.0]).abs() as f32;
                let width = 0.008 + 0.012 * (0.5 + 0.5 * fine.get([p[0] * 0.3, p[1] * 0.3]) as f32);
                let path = 1.0 - smoothstep(width, width + 0.03, contour);
                let spot = smoothstep(0.45, 0.7, spots.get(p) as f32);
                let trampled = path.max(0.6 * spot);

                let slope = 1.0 - heightmap.normal_at(x, z).y;
                let cover = 0.85 + 1.5 * patches.get(p) as f32 + 0.25 * fine.get(p) as f32
                    - 1.3 * smoothstep(0.45, 0.95, wetness)
                    - 0.4 * path
                    - 4.0 * slope;
                let coverage = cover.clamp(0.0, 1.0);

                let dead = (0.5 + 0.55 * dead.get(p) as f32 + 0.2 * trampled).clamp(0.12, 0.92);
                texels.push([
                    unorm8(coverage),
                    unorm8(wetness),
                    unorm8(trampled),
                    unorm8(dead),
                ]);
            }
        }
        Self {
            side,
            origin,
            texel,
            texels,
        }
    }

    /// Texels per side.
    #[expect(
        dead_code,
        reason = "CPU access for tests; the grass reads the map on the GPU"
    )]
    pub fn side(&self) -> usize {
        self.side
    }

    /// World XZ of the map's (0, 0) corner.
    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    /// Edge length of the covered square, metres.
    pub fn size(&self) -> f32 {
        self.side as f32 * self.texel
    }

    /// The texel containing world XZ (clamped to the map).
    pub fn cell_at(&self, x: f32, z: f32) -> GroundCell {
        let last = self.side as f32 - 1.0;
        let col = ((x - self.origin.x) / self.texel).clamp(0.0, last) as usize;
        let row = ((z - self.origin.y) / self.texel).clamp(0.0, last) as usize;
        let [r, g, b, a] = self.texels[row * self.side + col];
        GroundCell {
            coverage: f32::from(r) / 255.0,
            wetness: f32::from(g) / 255.0,
            trampled: f32::from(b) / 255.0,
            dead: f32::from(a) / 255.0,
        }
    }

    /// Thins the grass under crowns: each is a centre, a radius in metres
    /// and the share of the cover it takes at its middle. Where crowns
    /// overlap the darkest one counts.
    pub fn shade(&mut self, crowns: impl Iterator<Item = (Vec2, f32, f32)>) {
        let mut shade = vec![0.0f32; self.texels.len()];
        let last = self.side as f32 - 1.0;
        for (centre, radius, strength) in crowns {
            let texel = |v: f32, origin: f32| ((v - origin) / self.texel).clamp(0.0, last) as usize;
            let (c0, c1) = (
                texel(centre.x - radius, self.origin.x),
                texel(centre.x + radius, self.origin.x),
            );
            let (r0, r1) = (
                texel(centre.y - radius, self.origin.y),
                texel(centre.y + radius, self.origin.y),
            );
            for row in r0..=r1 {
                for col in c0..=c1 {
                    let at = self.origin + (Vec2::new(col as f32, row as f32) + 0.5) * self.texel;
                    let under = 1.0 - smoothstep(0.45 * radius, radius, at.distance(centre));
                    let cell = &mut shade[row * self.side + col];
                    *cell = cell.max(strength * under);
                }
            }
        }
        for (texel, shade) in self.texels.iter_mut().zip(shade) {
            texel[0] = unorm8(f32::from(texel[0]) / 255.0 * (1.0 - shade));
        }
    }

    /// All cells, row by row.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "CPU access for tests; the grass reads the map on the GPU"
        )
    )]
    pub fn cells(&self) -> impl Iterator<Item = GroundCell> + '_ {
        (0..self.texels.len()).map(|i| {
            let [r, g, b, a] = self.texels[i];
            GroundCell {
                coverage: f32::from(r) / 255.0,
                wetness: f32::from(g) / 255.0,
                trampled: f32::from(b) / 255.0,
                dead: f32::from(a) / 255.0,
            }
        })
    }

    /// The map as a linear RGBA8 texture with a box-filtered mip chain,
    /// sampled bilinearly and clamped at the edges.
    pub fn to_image(&self) -> Image {
        let mut data: Vec<u8> = self.texels.iter().flatten().copied().collect();
        let mut level = self.texels.clone();
        let mut side = self.side;
        let mut levels = 1;
        while side > 1 {
            level = downsample(&level, side);
            side /= 2;
            data.extend(level.iter().flatten());
            levels += 1;
        }
        // `Image::new` takes one level only; the chain follows level 0.
        let mut image = Image::new_uninit(
            Extent3d {
                width: self.side as u32,
                height: self.side as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            TextureFormat::Rgba8Unorm,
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

/// Depth of local depressions: how far the ground lies below the mean height
/// of the surrounding ~25 m, from a box-blurred copy of the heightmap.
struct Hollows {
    blurred: Vec<f32>,
    side: usize,
}

impl Hollows {
    /// Box radius in samples, applied twice (a tent of ~25 m).
    const RADIUS: usize = 6;

    fn new(heightmap: &Heightmap) -> Self {
        let side = heightmap.side();
        let mut heights: Vec<f32> = (0..side * side)
            .map(|i| heightmap.sample(i % side, i / side))
            .collect();
        for _ in 0..2 {
            heights = box_blur(&heights, side, Self::RADIUS);
        }
        Self {
            blurred: heights,
            side,
        }
    }

    fn depth_at(&self, heightmap: &Heightmap, x: f32, z: f32) -> f32 {
        let origin = heightmap.origin();
        let last = (self.side - 1) as f32;
        let gx = ((x - origin.x) / heightmap.spacing()).clamp(0.0, last);
        let gz = ((z - origin.y) / heightmap.spacing()).clamp(0.0, last);
        let (c0, r0) = (gx.floor() as usize, gz.floor() as usize);
        let (c1, r1) = ((c0 + 1).min(self.side - 1), (r0 + 1).min(self.side - 1));
        let (fx, fz) = (gx - c0 as f32, gz - r0 as f32);
        let at = |c: usize, r: usize| self.blurred[r * self.side + c];
        let mean = (at(c0, r0) * (1.0 - fx) + at(c1, r0) * fx) * (1.0 - fz)
            + (at(c0, r1) * (1.0 - fx) + at(c1, r1) * fx) * fz;
        (mean - heightmap.height_at(x, z)).max(0.0)
    }
}

/// Separable box blur with clamped edges.
fn box_blur(values: &[f32], side: usize, radius: usize) -> Vec<f32> {
    let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![0.0; src.len()];
        for line in 0..side {
            for i in 0..side {
                let lo = i.saturating_sub(radius);
                let hi = (i + radius).min(side - 1);
                let sum: f32 = (lo..=hi)
                    .map(|j| {
                        if horizontal {
                            src[line * side + j]
                        } else {
                            src[j * side + line]
                        }
                    })
                    .sum();
                let index = if horizontal {
                    line * side + i
                } else {
                    i * side + line
                };
                out[index] = sum / (hi - lo + 1) as f32;
            }
        }
        out
    };
    pass(&pass(values, true), false)
}

/// Halves a square RGBA8 level with a 2×2 box filter.
fn downsample(level: &[[u8; 4]], side: usize) -> Vec<[u8; 4]> {
    let half = (side / 2).max(1);
    let mut out = Vec::with_capacity(half * half);
    for row in 0..half {
        for col in 0..half {
            let mut sum = [0u32; 4];
            for (dr, dc) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let r = (row * 2 + dr).min(side - 1);
                let c = (col * 2 + dc).min(side - 1);
                for (s, v) in sum.iter_mut().zip(level[r * side + c]) {
                    *s += u32::from(v);
                }
            }
            out.push(sum.map(|s| ((s + 2) / 4) as u8));
        }
    }
    out
}

fn unorm8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::terrain::{CELLS, HillParams, SAMPLE_SPACING};

    fn map() -> GroundMap {
        let heightmap = Heightmap::generate(CELLS, SAMPLE_SPACING, HillParams::default());
        GroundMap::generate(&heightmap, 7)
    }

    #[test]
    fn mostly_covered_with_thin_and_bare_patches() {
        let map = map();
        let n = map.cells().count() as f32;
        let share =
            |f: &dyn Fn(&GroundCell) -> bool| map.cells().filter(|c| f(c)).count() as f32 / n;
        let dense = share(&|c| c.coverage > 0.7);
        let bare = share(&|c| c.coverage < 0.15);
        let thin = 1.0 - dense - bare;
        assert!((0.5..0.8).contains(&dense), "dense {dense}");
        assert!((0.12..0.4).contains(&thin), "thin {thin}");
        assert!((0.04..0.2).contains(&bare), "bare {bare}");
    }

    #[test]
    fn mud_is_bare() {
        let map = map();
        let wet: Vec<_> = map.cells().filter(|c| c.wetness > 0.9).collect();
        assert!(!wet.is_empty(), "no wet ground at all");
        let mean = wet.iter().map(|c| c.coverage).sum::<f32>() / wet.len() as f32;
        assert!(mean < 0.25, "grass in mud: mean coverage {mean}");
    }

    #[test]
    fn paths_exist_and_dead_share_varies() {
        let map = map();
        let n = map.cells().count() as f32;
        let paths = map.cells().filter(|c| c.trampled > 0.8).count() as f32 / n;
        assert!((0.01..0.12).contains(&paths), "paths {paths}");
        let (lo, hi) = map.cells().fold((1.0f32, 0.0f32), |(lo, hi), c| {
            (lo.min(c.dead), hi.max(c.dead))
        });
        assert!(lo < 0.3 && hi > 0.7, "dead share {lo}..{hi}");
    }

    #[test]
    fn deterministic_and_mipmapped() {
        let a = map();
        let b = map();
        assert_eq!(a.texels, b.texels);
        let image = a.to_image();
        assert_eq!(image.texture_descriptor.mip_level_count, 11);
        let expected: usize = (0..11).map(|l| (1024usize >> l).pow(2) * 4).sum();
        assert_eq!(image.data.as_ref().map(Vec::len), Some(expected));
    }
}
