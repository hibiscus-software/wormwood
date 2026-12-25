/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The lay of the land as the plants see it: where the forest stands,
//! where the copses and the shelterbelts are, how wet the ground is, and
//! what may grow on each kind of land.
//!
//! On a map made from data all of it is read from the data: the forest's
//! depth from its raster, the kind of wood and of ground from the land
//! use, the shelterbelts from the map's definition. On the generated map
//! (`test512`) it follows from the seed and the ground map, as it always
//! did: mixed pine and birch forest closing the north and west, its edge
//! creeping out over the old fields in saplings; planted shelterbelts
//! (лісосмуги) in straight double rows; a few copses and lone trees in
//! the open; alder, willow and reed in the wet hollows.
//!
//! A `Land` owns what it reads (all of it shared, so a copy is cheap) and
//! can be handed to another thread to plan a cell there.

use std::sync::Arc;

use bevy::prelude::*;
use noise::{NoiseFn, Perlin};

use crate::world::{
    grass::generation::hash::{pcg3d, unit},
    map::{LandClass, MapDef, Road},
    terrain::{Heightmap, ground::GroundMap},
};

/// No plant stands closer than this to the edge of the map, metres.
const BORDER: f32 = 3.0;
/// Copses are tried on a grid of this many metres.
const COPSE_GRID: f32 = 128.0;
/// Reed stands in water no deeper than this, metres, and only within
/// this far of a bank's riparian ground.
const REED_DEPTH: f32 = 0.4;
const REED_FROM_BANK: f32 = 3.0;
/// Hazel and saplings under a shelterbelt may stand on a field's edge:
/// this near the belt's centre line, metres.
const BELT_STRIP: f32 = 3.0;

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

/// The generated map's shelterbelts: one across the fields south of the
/// spawn point, one down the east side. They do not meet.
const GENERATED_BELTS: [Belt; 2] = [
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

#[derive(Clone)]
pub struct Land {
    pub ground: GroundMap,
    heightmap: Heightmap,
    /// The map's data; none on the generated map.
    map: Option<MapDef>,
    pub copses: Arc<[Copse]>,
    pub belts: Arc<[Belt]>,
    /// The map's -X, -Z corner and its edge length, metres.
    min: Vec2,
    size: f32,
    /// Where the player starts: kept clear.
    spawn: Vec2,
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

impl Land {
    pub fn new(heightmap: &Heightmap, ground: &GroundMap, map: Option<&MapDef>, seed: u32) -> Self {
        let belts: Vec<Belt> = match map {
            Some(map) => map
                .shelterbelts
                .iter()
                .map(|belt| Belt {
                    from: belt.from,
                    to: belt.to,
                })
                .collect(),
            None => GENERATED_BELTS.to_vec(),
        };
        let mut land = Self {
            ground: ground.clone(),
            heightmap: heightmap.clone(),
            map: map.cloned(),
            copses: Arc::default(),
            belts: belts.into(),
            min: heightmap.origin(),
            size: heightmap.size(),
            spawn: map.map_or(Vec2::ZERO, |map| map.spawn.xz),
            edge: Perlin::new(seed.wrapping_add(layer::EDGE)),
            stands: Perlin::new(seed.wrapping_add(layer::STANDS)),
            aspen: Perlin::new(seed.wrapping_add(layer::ASPEN)),
            carr: Perlin::new(seed.wrapping_add(layer::CARR)),
            weeds: Perlin::new(seed.wrapping_add(layer::WEEDS)),
            rim: Perlin::new(seed.wrapping_add(layer::RIM)),
        };
        land.copses = land.find_copses(seed).into();
        land
    }

    fn noise(source: &Perlin, p: Vec2, wavelength: f32) -> f32 {
        source.get([
            f64::from(p.x / wavelength),
            f64::from(p.y / wavelength) + 0.37,
        ]) as f32
    }

    /// The map's -X, -Z corner, world XZ.
    pub fn min(&self) -> Vec2 {
        self.min
    }

    /// Edge length of the map, metres.
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Where the player starts, world XZ.
    pub fn spawn(&self) -> Vec2 {
        self.spawn
    }

    /// Height of the ground, metres.
    pub fn height(&self, p: Vec2) -> f32 {
        self.heightmap.height_at(p.x, p.y)
    }

    /// Whether a plant may stand here at all.
    pub fn inside(&self, p: Vec2) -> bool {
        let half = 0.5 * self.size;
        (p - self.min - half).abs().max_element() < half - BORDER
    }

    /// What the land is used for here; none on the generated map.
    pub fn class(&self, p: Vec2) -> Option<LandClass> {
        self.map.as_ref().map(|map| map.land_use.class_at(p))
    }

    /// How far into the forest a point lies, metres: negative outside,
    /// by the distance to the forest's edge.
    ///
    /// A map made from data says so itself (to 128 m either way). On the
    /// generated map the forest closes the north (-Z) and the west (-X);
    /// its edge wanders by a few tens of metres.
    pub fn forest_depth(&self, p: Vec2) -> f32 {
        if let Some(map) = &self.map {
            return map.forest_depth.at(p);
        }
        let wander = |along: f32, offset: f32| {
            let q = Vec2::new(along, offset);
            26.0 * Self::noise(&self.edge, q, 110.0) + 9.0 * Self::noise(&self.edge, q, 27.0)
        };
        let north = (-150.0 + wander(p.x, 0.0)) - p.y;
        let west = (-186.0 + wander(p.y, 400.0)) - p.x;
        north.max(west)
    }

    /// Share of pine in the forest here, 0 to 1: stands some 70 m across
    /// lean to pine or to broadleaves. On a map made from data the land
    /// use says which way a wood leans (pine forest against mixed), read
    /// over 20 m and varied by the same stands, so one does not turn into
    /// the other along a line.
    pub fn pine_share(&self, p: Vec2) -> f32 {
        let stand = smoothstep(-0.3, 0.3, Self::noise(&self.stands, p, 70.0));
        let Some(map) = &self.map else {
            return stand;
        };
        let lean = [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
            .iter()
            .map(|tap| match map.land_use.class_at(p + *tap * 10.0) {
                LandClass::PineForest => 1.0,
                LandClass::MixedForest => 0.0,
                _ => 0.5,
            })
            .sum::<f32>()
            / 5.0;
        (0.15 + 0.7 * lean + 0.3 * (stand - 0.5)).clamp(0.0, 1.0)
    }

    /// Aspen comes in groups (it spreads by its roots), 0 to 1.
    pub fn aspen_share(&self, p: Vec2) -> f32 {
        smoothstep(0.25, 0.55, Self::noise(&self.aspen, p, 45.0))
    }

    /// Wetness of the ground as the plants take it, 0 to 1: about 0.1 on
    /// open ground, over 0.26 damp enough for alder and willow, over 0.36
    /// wet enough for reed.
    ///
    /// On the generated map, and in a data map's meadows and woods, that
    /// is the ground map's wetness (its hollows). A wet meadow and a bank
    /// are wet all over in the ground map, which tells mud from turf, not
    /// alder from reed; there the ground map's range is laid over the
    /// plants' scale: a wet meadow is damp, with reed only in its lowest
    /// parts, and a bank is reed ground throughout.
    pub fn wetness(&self, p: Vec2) -> f32 {
        let ground = self.ground.cell_at(p.x, p.y).wetness;
        let over = |from: (f32, f32), to: (f32, f32)| {
            to.0 + ((ground - from.0) / (from.1 - from.0)).clamp(0.0, 1.0) * (to.1 - to.0)
        };
        match self.class(p) {
            Some(LandClass::WetMeadow) => over((0.5, 0.85), (0.28, 0.44)),
            Some(LandClass::Riparian) => over((0.6, 0.9), (0.4, 0.52)),
            _ => ground,
        }
    }

    /// How worn the ground is, 0 to 1: paths and trodden spots.
    pub fn trampled(&self, p: Vec2) -> f32 {
        self.ground.cell_at(p.x, p.y).trampled
    }

    /// Whether a plant may stand this near a road. A tree or a shrub keeps
    /// its class of road's clearance from the shoulder's outer edge
    /// (`RoadClass::tree_clearance`); a `low` plant (a sapling, a weed, a
    /// reed) may come up to that edge, as they do along any road nobody
    /// mows.
    pub fn clear_of_roads(&self, p: Vec2, low: bool) -> bool {
        let Some(map) = &self.map else {
            return true;
        };
        let margin = |road: &Road| {
            if low {
                0.0
            } else {
                road.class.tree_clearance()
            }
        };
        map.roads.clearance(p, margin) > 0.0
    }

    /// Whether a plant of a species and age may stand at a place, by what
    /// the land is used for. `planted` is a shelterbelt's own tree.
    ///
    /// Nothing grows in the river, the brook, a yard or on a sandbar, nor
    /// in the town and the village (B6 plants those). A field grows only
    /// weeds and the odd sapling, and the belts planted along it. Reed
    /// alone stands in water, in the shallows along a bank.
    pub fn allows(&self, p: Vec2, species: &str, age: &str, planted: bool) -> bool {
        let Some(map) = &self.map else {
            return true;
        };
        let low = age == "sapling" || species == "dead_weed" || species == "common_reed";
        if !self.clear_of_roads(p, low) {
            return false;
        }
        match map.land_use.class_at(p) {
            LandClass::River | LandClass::Brook => {
                species == "common_reed"
                    && -self.height(p) < REED_DEPTH
                    && [
                        Vec2::X,
                        Vec2::NEG_X,
                        Vec2::Y,
                        Vec2::NEG_Y,
                        Vec2::ONE,
                        Vec2::NEG_ONE,
                        Vec2::new(1.0, -1.0),
                        Vec2::new(-1.0, 1.0),
                    ]
                    .iter()
                    .any(|d| {
                        let bank = p + d.normalize() * REED_FROM_BANK;
                        map.land_use.class_at(bank) == LandClass::Riparian
                    })
            }
            LandClass::Yard | LandClass::Sandbar | LandClass::Town | LandClass::Village => false,
            _ if map.town.contains(p) || map.village.contains(p) => false,
            LandClass::Field => {
                planted
                    || species == "dead_weed"
                    || age == "sapling"
                    || self.belt_distance(p) < BELT_STRIP
            }
            _ => true,
        }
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
        self.belts
            .iter()
            .map(|b| b.distance(p))
            .fold(f32::MAX, f32::min)
    }

    /// The copses: tried cell by cell on a coarse grid over the whole
    /// map, kept where they stand clear of the forest, the spawn point,
    /// the shelterbelts and the wettest ground, and, on a map made from
    /// data, in open meadow. They are found once, from the map, so every
    /// cell that plans a part of one agrees with its neighbours.
    fn find_copses(&self, seed: u32) -> Vec<Copse> {
        let cells = (self.size / COPSE_GRID).ceil() as u32;
        let half = 0.5 * self.size;
        let mut copses = Vec::new();
        for cz in 0..cells {
            for cx in 0..cells {
                let h = pcg3d([cx, cz, seed ^ layer::COPSES]);
                let k = pcg3d(h);
                if unit(k[0]) > 0.6 {
                    continue;
                }
                let centre = Vec2::new(
                    (cx as f32 + 0.2 + 0.6 * unit(h[0])) * COPSE_GRID,
                    (cz as f32 + 0.2 + 0.6 * unit(h[1])) * COPSE_GRID,
                ) + self.min;
                let radius = 11.0 + 13.0 * unit(h[2]);
                let open = |p: Vec2| {
                    self.class(p).is_none_or(|class| class == LandClass::Meadow)
                        && self.allows(p, "silver_birch", "mature", false)
                };
                let clear = self.inside(centre)
                    && (centre - self.min - half).abs().max_element() < half - radius - 10.0
                    && self.forest_depth(centre) < -(radius + 35.0)
                    && centre.distance(self.spawn) > radius + 35.0
                    && self.belt_distance(centre) > radius + 25.0
                    && self.wetness(centre) < 0.3
                    && [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                        .iter()
                        .all(|d| open(centre + *d * radius));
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
