/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The tuft field: one RGBA texture over the whole terrain that says how
//! thick each class of tuft stands at a place, as a share of the class's
//! densest stand. R the tall seeding grass, G the flowers, B the leafy
//! tufts; A is the drift (for the ground's colour and the debug views).
//!
//! The land use decides (the table in [`shares`]), the ground map's cover
//! thins, and the tall grass stands in drifts: broad patches drawn by
//! noise, with next to none of it between them. Nothing stands within
//! two metres of water or tarmac. The shader reads the texel a slot is
//! in, and so does the Rust mirror (`super::recipe`).

use std::sync::Arc;

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use crate::world::{
    map::{LandClass, MapDef},
    terrain::{Heightmap, Surface, ground::GroundMap},
};

/// Metres to a texel of the field.
pub const FIELD_TEXEL: f32 = 2.0;
/// The drifts' noise: metres to a period, and where a drift begins and is
/// full.
const DRIFT_PERIOD: f64 = 55.0;
const DRIFT_EDGE: (f32, f32) = (0.08, 0.22);
const DRIFT_SEED: u32 = 0x0d21_f700;
/// Nothing stands this many metres from water or tarmac.
const CLEAR: usize = 2;

/// How much of the tall seeding grass a place has, 0 between the drifts
/// to 1 inside one.
pub struct Drifts(Fbm<Perlin>);

impl Default for Drifts {
    fn default() -> Self {
        Self(Fbm::<Perlin>::new(DRIFT_SEED).set_octaves(3))
    }
}

impl Drifts {
    pub fn at(&self, p: Vec2) -> f32 {
        let n = self
            .0
            .get([f64::from(p.x) / DRIFT_PERIOD, f64::from(p.y) / DRIFT_PERIOD])
            as f32;
        let t = ((n - DRIFT_EDGE.0) / (DRIFT_EDGE.1 - DRIFT_EDGE.0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// The share of each class's densest stand on a land use: the tall grass
/// in a drift and between drifts, the flowers, the leafy tufts.
pub fn shares(class: LandClass) -> ([f32; 2], f32, f32) {
    match class {
        LandClass::Meadow => ([1.0, 0.05], 1.0, 1.0),
        LandClass::WetMeadow => ([0.5, 0.03], 0.3, 0.8),
        LandClass::Field => ([0.25, 0.02], 0.4, 0.35),
        LandClass::Riparian => ([0.6, 0.05], 0.2, 0.6),
        LandClass::Village => ([0.15, 0.0], 0.5, 0.5),
        LandClass::Town => ([0.05, 0.0], 0.1, 0.2),
        LandClass::MixedForest => ([0.0, 0.0], 0.1, 0.25),
        LandClass::PineForest => ([0.0, 0.0], 0.0, 0.1),
        LandClass::Yard => ([0.0, 0.0], 0.0, 0.05),
        LandClass::River | LandClass::Brook | LandClass::Sandbar => ([0.0, 0.0], 0.0, 0.0),
    }
}

/// The field, kept on the CPU for the mirror and the tests. Cheap to
/// clone: the texels are shared.
#[derive(Resource, Clone, Debug)]
pub struct TuftField {
    side: usize,
    origin: Vec2,
    texels: Arc<[[u8; 4]]>,
}

/// Reed stands in water no deeper than this, metres, and only within
/// `REED_FROM_BANK` of a bank; on land, where the ground is as wet as
/// `REED` (the plants' scale of wetness, `vegetation::placement::Land`).
const REED_DEPTH: f32 = 0.4;
const REED_FROM_BANK: f32 = 3.0;
const REED: (f32, f32) = (0.36, 0.48);

/// How much of a reed bed a place is, 0 to 1: where the plan of the
/// plants used to stand its own reed.
fn reed_bed(heightmap: &Heightmap, ground: &GroundMap, map: Option<&MapDef>, p: Vec2) -> f32 {
    let Some(map) = map else {
        return 0.0;
    };
    if map.road_surface.at(p).surface(0.0) == Some(Surface::Tarmac) {
        return 0.0;
    }
    let wet = ground.cell_at(p.x, p.y).wetness;
    let over = |from: (f32, f32), to: (f32, f32)| {
        to.0 + ((wet - from.0) / (from.1 - from.0)).clamp(0.0, 1.0) * (to.1 - to.0)
    };
    let wetness = match map.land_use.class_at(p) {
        LandClass::River | LandClass::Brook => {
            let banked = (0..8).any(|i| {
                let turn = std::f32::consts::FRAC_PI_4 * i as f32;
                let bank = p + Vec2::from_angle(turn) * REED_FROM_BANK;
                map.land_use.class_at(bank) == LandClass::Riparian
            });
            let shallow = -heightmap.height_at(p.x, p.y) < REED_DEPTH;
            return if banked && shallow { 1.0 } else { 0.0 };
        }
        LandClass::Sandbar | LandClass::Yard | LandClass::Town | LandClass::Village => return 0.0,
        LandClass::WetMeadow => over((0.5, 0.85), (0.28, 0.44)),
        LandClass::Riparian => over((0.6, 0.9), (0.4, 0.52)),
        _ => wet,
    };
    let t = ((wetness - REED.0) / (REED.1 - REED.0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl TuftField {
    pub fn generate(heightmap: &Heightmap, ground: &GroundMap, map: Option<&MapDef>) -> Self {
        let _span = crate::core::profile::span("world::grass::tufts::field");
        let origin = heightmap.origin();
        let side = (heightmap.size() / FIELD_TEXEL).round() as usize;
        let drifts = Drifts::default();

        // Water and tarmac, a sample to the metre, then spread by `CLEAR`.
        let metres = side * FIELD_TEXEL as usize;
        let mut closed = vec![false; metres * metres];
        if let Some(map) = map {
            for z in 0..metres {
                for x in 0..metres {
                    let p = origin + Vec2::new(x as f32 + 0.5, z as f32 + 0.5);
                    let class = map.land_use.class_at(p);
                    closed[z * metres + x] = class.is_water()
                        || class == LandClass::Sandbar
                        || map.road_surface.at(p).surface(0.0) == Some(Surface::Tarmac);
                }
            }
            closed = spread(&closed, metres, CLEAR);
        }

        let texel = FIELD_TEXEL as usize;
        let mut texels = Vec::with_capacity(side * side);
        for row in 0..side {
            for col in 0..side {
                let p = origin + (Vec2::new(col as f32, row as f32) + 0.5) * FIELD_TEXEL;
                let shut = (0..texel).any(|dz| {
                    (0..texel).any(|dx| closed[(row * texel + dz) * metres + col * texel + dx])
                });
                let drift = drifts.at(p);
                let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                let reed = reed_bed(heightmap, ground, map, p);
                if shut {
                    texels.push([byte(reed), 0, 0, byte(reed)]);
                    continue;
                }
                let class = map.map_or(LandClass::Meadow, |map| map.land_use.class_at(p));
                let ([in_drift, between], flowers, leafy) = shares(class);
                let cover = ground.cell_at(p.x, p.y).coverage;
                let t = ((cover - 0.3) / 0.3).clamp(0.0, 1.0);
                let cover = t * t * (3.0 - 2.0 * t);
                let tall = between + (in_drift - between) * drift;
                // Flowers and leafy tufts give way where the tall grass
                // stands thick.
                let under = 1.0 - 0.5 * drift;
                texels.push([
                    byte((tall * cover).max(reed)),
                    byte(flowers * cover * under),
                    byte(leafy * cover * under),
                    byte(reed),
                ]);
            }
        }
        Self {
            side,
            origin,
            texels: texels.into(),
        }
    }

    /// The texel holding world XZ (clamped to the field).
    fn texel(&self, p: Vec2) -> [u8; 4] {
        let last = self.side as f32 - 1.0;
        let at = ((p - self.origin) / FIELD_TEXEL).clamp(Vec2::ZERO, Vec2::splat(last));
        self.texels[at.y as usize * self.side + at.x as usize]
    }

    /// The share of each class's densest stand at world XZ: tall,
    /// flowers, leafy.
    pub fn shares_at(&self, p: Vec2) -> [f32; 3] {
        let [r, g, b, _] = self.texel(p);
        [r, g, b].map(|v| f32::from(v) / 255.0)
    }

    /// Whether world XZ is a reed bed: there the tall grass is reed, half
    /// as large again and more, and stands on bare mud and in the
    /// shallows.
    pub fn reed_at(&self, p: Vec2) -> bool {
        self.texel(p)[3] >= 128
    }

    /// The largest share of each class in a world rectangle.
    pub fn most_in(&self, min: Vec2, max: Vec2) -> [f32; 3] {
        let last = self.side as f32 - 1.0;
        let lo = ((min - self.origin) / FIELD_TEXEL).clamp(Vec2::ZERO, Vec2::splat(last));
        let hi = ((max - self.origin) / FIELD_TEXEL).clamp(Vec2::ZERO, Vec2::splat(last));
        let mut most = [0u8; 3];
        for row in lo.y as usize..=hi.y as usize {
            for col in lo.x as usize..=hi.x as usize {
                let [r, g, b, _] = self.texels[row * self.side + col];
                most = [most[0].max(r), most[1].max(g), most[2].max(b)];
            }
        }
        most.map(|v| f32::from(v) / 255.0)
    }

    pub fn side(&self) -> usize {
        self.side
    }

    /// The field as a texture the shader reads texel by texel.
    pub fn to_image(&self) -> Image {
        let mut image = Image::new(
            Extent3d {
                width: self.side as u32,
                height: self.side as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            self.texels.iter().flatten().copied().collect(),
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::nearest();
        image
    }
}

/// `closed`, with every closed sample spread `reach` samples each way.
fn spread(closed: &[bool], side: usize, reach: usize) -> Vec<bool> {
    let pass = |from: &[bool], along_x: bool| {
        let mut to = vec![false; from.len()];
        for a in 0..side {
            for b in 0..side {
                let lo = b.saturating_sub(reach);
                let hi = (b + reach).min(side - 1);
                to[if along_x { a * side + b } else { b * side + a }] =
                    (lo..=hi).any(|c| from[if along_x { a * side + c } else { c * side + a }]);
            }
        }
        to
    };
    pass(&pass(closed, true), false)
}
