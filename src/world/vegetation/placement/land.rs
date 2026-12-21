/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The lay of the land as the plants see it: where the forest stands,
//! where the copses and the shelterbelts are, how wet the ground is. All of
//! it follows from the seed and the ground map.
//!
//! The picture is northern Polesia after the farms were left: mixed pine
//! and birch forest closing the north and west of the map, its edge
//! creeping out over the old fields in saplings; planted shelterbelts
//! (лісосмуги) in straight double rows; a few copses and lone trees in the
//! open; alder, willow and reed in the wet hollows.

use bevy::prelude::*;
use noise::{NoiseFn, Perlin};

use crate::world::{
    grass::generation::hash::{pcg3d, unit},
    terrain::ground::GroundMap,
};

/// No plant stands closer than this to the edge of the map, metres.
const BORDER: f32 = 3.0;
/// Copses are tried on a grid of this many metres.
const COPSE_GRID: f32 = 128.0;

/// Seed offsets of the noise layers.
mod layer {
    pub const EDGE: u32 = 201;
    pub const STANDS: u32 = 202;
    pub const ASPEN: u32 = 203;
    pub const CARR: u32 = 204;
    pub const WEEDS: u32 = 205;
    pub const RIM: u32 = 206;
    pub const COPSES: u32 = 0x00c0_95e5;
}

/// What a copse is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopseKind {
    /// Birch with aspen: what seeds itself on a left field.
    Birch,
    /// A few old oaks over hazel.
    Oak,
    /// A clump of pine on a sandy rise.
    Pine,
}

/// A small wood standing alone in the fields.
#[derive(Clone, Copy, Debug)]
pub struct Copse {
    pub centre: Vec2,
    pub radius: f32,
    pub kind: CopseKind,
}

/// A planted shelterbelt: a straight double row from `from` to `to`.
#[derive(Clone, Copy, Debug)]
pub struct Belt {
    pub from: Vec2,
    pub to: Vec2,
}

/// The shelterbelts: one across the fields south of the spawn point, one
/// down the east side. They do not meet.
pub const BELTS: [Belt; 2] = [
    Belt {
        from: Vec2::new(-172.0, 78.0),
        to: Vec2::new(96.0, 112.0),
    },
    Belt {
        from: Vec2::new(138.0, -118.0),
        to: Vec2::new(150.0, 66.0),
    },
];

impl Belt {
    pub fn length(&self) -> f32 {
        self.from.distance(self.to)
    }

    /// Unit vectors along the belt and across it.
    pub fn axes(&self) -> (Vec2, Vec2) {
        let along = (self.to - self.from).normalize();
        (along, Vec2::new(-along.y, along.x))
    }

    /// Distance from a point to the belt's centre line, metres.
    pub fn distance(&self, p: Vec2) -> f32 {
        let (along, _) = self.axes();
        let t = (p - self.from).dot(along).clamp(0.0, self.length());
        p.distance(self.from + along * t)
    }
}

pub struct Land<'a> {
    pub ground: &'a GroundMap,
    pub copses: Vec<Copse>,
    half: f32,
    edge: Perlin,
    stands: Perlin,
    aspen: Perlin,
    carr: Perlin,
    weeds: Perlin,
    rim: Perlin,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl<'a> Land<'a> {
    pub fn new(ground: &'a GroundMap, seed: u32) -> Self {
        let mut land = Self {
            ground,
            copses: Vec::new(),
            half: ground.size() * 0.5,
            edge: Perlin::new(seed.wrapping_add(layer::EDGE)),
            stands: Perlin::new(seed.wrapping_add(layer::STANDS)),
            aspen: Perlin::new(seed.wrapping_add(layer::ASPEN)),
            carr: Perlin::new(seed.wrapping_add(layer::CARR)),
            weeds: Perlin::new(seed.wrapping_add(layer::WEEDS)),
            rim: Perlin::new(seed.wrapping_add(layer::RIM)),
        };
        land.copses = land.find_copses(seed);
        land
    }

    fn noise(source: &Perlin, p: Vec2, wavelength: f32) -> f32 {
        source.get([
            f64::from(p.x / wavelength),
            f64::from(p.y / wavelength) + 0.37,
        ]) as f32
    }

    /// Half the edge length of the map, metres.
    pub fn half(&self) -> f32 {
        self.half
    }

    /// Whether a plant may stand here at all.
    pub fn inside(&self, p: Vec2) -> bool {
        p.abs().max_element() < self.half - BORDER
    }

    /// How far into the forest a point lies, metres: negative outside,
    /// by the distance to the forest's edge.
    ///
    /// The forest closes the north (-Z) and the west (-X) of the map; its
    /// edge wanders by a few tens of metres.
    pub fn forest_depth(&self, p: Vec2) -> f32 {
        let wander = |along: f32, offset: f32| {
            let q = Vec2::new(along, offset);
            26.0 * Self::noise(&self.edge, q, 110.0) + 9.0 * Self::noise(&self.edge, q, 27.0)
        };
        let north = (-150.0 + wander(p.x, 0.0)) - p.y;
        let west = (-186.0 + wander(p.y, 400.0)) - p.x;
        north.max(west)
    }

    /// Share of pine in the forest here, 0 to 1: stands some 70 m across
    /// lean to pine or to broadleaves.
    pub fn pine_share(&self, p: Vec2) -> f32 {
        smoothstep(-0.3, 0.3, Self::noise(&self.stands, p, 70.0))
    }

    /// Aspen comes in groups (it spreads by its roots), 0 to 1.
    pub fn aspen_share(&self, p: Vec2) -> f32 {
        smoothstep(0.25, 0.55, Self::noise(&self.aspen, p, 45.0))
    }

    /// Wetness of the ground, 0 to 1, from the ground map.
    pub fn wetness(&self, p: Vec2) -> f32 {
        self.ground.cell_at(p.x, p.y).wetness
    }

    /// How worn the ground is, 0 to 1: paths and trodden spots.
    pub fn trampled(&self, p: Vec2) -> f32 {
        self.ground.cell_at(p.x, p.y).trampled
    }

    /// Whether the wet ground here has grown over with alder (a carr), 0
    /// to 1. The rest stays open: sedge, reed, a willow or two.
    pub fn carr(&self, p: Vec2) -> f32 {
        smoothstep(-0.15, 0.15, Self::noise(&self.carr, p, 120.0))
    }

    /// Where tall weeds have taken a patch of the field, 0 to 1.
    pub fn weed_patch(&self, p: Vec2) -> f32 {
        smoothstep(0.28, 0.5, Self::noise(&self.weeds, p, 38.0))
    }

    /// The copse a point belongs to, with how far inside it lies (0 at the
    /// rim, 1 at the centre). The rim wanders.
    pub fn copse(&self, p: Vec2) -> Option<(&Copse, f32)> {
        let wobble = 0.22 * Self::noise(&self.rim, p, 14.0);
        self.copses
            .iter()
            .map(|c| (c, 1.0 - p.distance(c.centre) / (c.radius * (1.0 + wobble))))
            .filter(|(_, inside)| *inside > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Distance to the nearest shelterbelt's centre line, metres.
    pub fn belt_distance(&self, p: Vec2) -> f32 {
        BELTS.iter().map(|b| b.distance(p)).fold(f32::MAX, f32::min)
    }

    /// The copses: tried cell by cell on a coarse grid, kept where they
    /// stand clear of the forest, the spawn point, the shelterbelts and
    /// the wettest ground.
    fn find_copses(&self, seed: u32) -> Vec<Copse> {
        let cells = (2.0 * self.half / COPSE_GRID).ceil() as u32;
        let mut copses = Vec::new();
        for cz in 0..cells {
            for cx in 0..cells {
                let h = pcg3d([cx, cz, seed ^ layer::COPSES]);
                let k = pcg3d(h);
                if unit(k[0]) > 0.6 {
                    continue;
                }
                let centre = Vec2::new(
                    (cx as f32 + 0.2 + 0.6 * unit(h[0])) * COPSE_GRID - self.half,
                    (cz as f32 + 0.2 + 0.6 * unit(h[1])) * COPSE_GRID - self.half,
                );
                let radius = 11.0 + 13.0 * unit(h[2]);
                let clear = self.inside(centre)
                    && centre.abs().max_element() < self.half - radius - 10.0
                    && self.forest_depth(centre) < -(radius + 35.0)
                    && centre.length() > radius + 35.0
                    && self.belt_distance(centre) > radius + 25.0
                    && self.wetness(centre) < 0.3;
                if !clear {
                    continue;
                }
                let kind = match unit(k[1]) {
                    u if u < 0.5 => CopseKind::Birch,
                    u if u < 0.8 => CopseKind::Oak,
                    _ => CopseKind::Pine,
                };
                copses.push(Copse {
                    centre,
                    radius,
                    kind,
                });
            }
        }
        copses
    }
}
