/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rasters of a map that stay on the CPU: land use and forest depth.
//!
//! The generator writes both from its height grid less the last row and
//! column, so texel (col, row) holds the value **at** the height sample
//! (col, row), not over the square to its south-east. Lookups here read
//! them that way: the nearest sample for a class, bilinear between samples
//! for a depth.

#![allow(
    dead_code,
    reason = "the ground map and the plants read these from handoff M1's next steps on"
)]

use std::sync::Arc;

use bevy::prelude::*;

/// What the land is used for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LandClass {
    /// Abandoned pasture, tall weeds.
    #[default]
    Meadow = 0,
    PineForest,
    MixedForest,
    /// Fallow and stubble.
    Field,
    Town,
    Village,
    /// Sedge ground, mud in its lowest parts.
    WetMeadow,
    /// The banks: reed, willow, alder.
    Riparian,
    River,
    Sandbar,
    Brook,
    /// Worn hard ground round a building.
    Yard,
}

impl LandClass {
    pub const ALL: [Self; 12] = [
        Self::Meadow,
        Self::PineForest,
        Self::MixedForest,
        Self::Field,
        Self::Town,
        Self::Village,
        Self::WetMeadow,
        Self::Riparian,
        Self::River,
        Self::Sandbar,
        Self::Brook,
        Self::Yard,
    ];

    fn from_value(value: u8) -> Option<Self> {
        Self::ALL.get(usize::from(value)).copied()
    }

    /// The river or the brook: under water from M3 on.
    pub fn is_water(self) -> bool {
        matches!(self, Self::River | Self::Brook)
    }

    /// Pine or mixed forest.
    pub fn is_forest(self) -> bool {
        matches!(self, Self::PineForest | Self::MixedForest)
    }
}

/// The grid both rasters lie on.
#[derive(Clone, Copy, Debug)]
struct Grid {
    side: usize,
    origin: Vec2,
    texel: f32,
}

impl Grid {
    /// A point in texels, clamped to the raster.
    fn texels(&self, p: Vec2) -> Vec2 {
        ((p - self.origin) / self.texel).clamp(Vec2::ZERO, Vec2::splat((self.side - 1) as f32))
    }
}

/// Land use, one class per metre.
#[derive(Clone, Debug)]
pub struct LandUse {
    grid: Grid,
    classes: Arc<[LandClass]>,
}

impl LandUse {
    pub fn new(values: Vec<u8>, side: usize, origin: Vec2, texel: f32) -> Result<Self, String> {
        let classes = values
            .into_iter()
            .map(|value| {
                LandClass::from_value(value).ok_or(format!("land use {value} is not a class"))
            })
            .collect::<Result<Arc<[_]>, _>>()?;
        Ok(Self {
            grid: Grid {
                side,
                origin,
                texel,
            },
            classes,
        })
    }

    /// The class at world XZ (the nearest sample; clamped to the map).
    pub fn class_at(&self, p: Vec2) -> LandClass {
        let at = self.grid.texels(p).round();
        self.classes[at.y as usize * self.grid.side + at.x as usize]
    }

    /// Every sample's class, row by row from the north-west, for hashing.
    pub fn classes(&self) -> &[LandClass] {
        &self.classes
    }
}

/// How far into the forest each place lies.
#[derive(Clone, Debug)]
pub struct ForestDepth {
    grid: Grid,
    values: Arc<[u8]>,
}

impl ForestDepth {
    /// The stored value at the forest's edge.
    const EDGE: f32 = 128.0;

    pub fn new(values: Vec<u8>, side: usize, origin: Vec2, texel: f32) -> Self {
        Self {
            grid: Grid {
                side,
                origin,
                texel,
            },
            values: values.into(),
        }
    }

    /// Metres into the forest at world XZ, negative outside it, between
    /// the samples bilinearly. The raster holds -128 to 127 m; beyond that
    /// it says no more than "far".
    pub fn at(&self, p: Vec2) -> f32 {
        let at = self.grid.texels(p);
        let last = self.grid.side - 1;
        let (c0, r0) = (at.x as usize, at.y as usize);
        let (c1, r1) = ((c0 + 1).min(last), (r0 + 1).min(last));
        let (fx, fz) = (at.x - c0 as f32, at.y - r0 as f32);
        let value = |c: usize, r: usize| f32::from(self.values[r * self.grid.side + c]);
        let north = value(c0, r0) + fx * (value(c1, r0) - value(c0, r0));
        let south = value(c0, r1) + fx * (value(c1, r1) - value(c0, r1));
        north + fz * (south - north) - Self::EDGE
    }

    /// The stored values, for hashing.
    pub fn values(&self) -> &[u8] {
        &self.values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups_read_the_nearest_sample_and_between_samples() {
        // A 3 x 3 raster from (10, 20), 2 m a texel.
        let origin = Vec2::new(10.0, 20.0);
        let land = LandUse::new(vec![0, 1, 2, 3, 4, 5, 6, 7, 8], 3, origin, 2.0).unwrap();
        assert_eq!(land.class_at(origin), LandClass::Meadow);
        assert_eq!(land.class_at(Vec2::new(12.9, 20.0)), LandClass::PineForest);
        assert_eq!(land.class_at(Vec2::new(13.1, 23.1)), LandClass::River);
        // Off the map it is the edge's class.
        assert_eq!(land.class_at(Vec2::new(-50.0, 99.0)), LandClass::WetMeadow);
        assert!(LandUse::new(vec![12], 1, origin, 1.0).is_err());

        let depth = ForestDepth::new(
            vec![128, 138, 148, 128, 138, 148, 0, 0, 255],
            3,
            origin,
            2.0,
        );
        assert_eq!(depth.at(origin), 0.0);
        assert_eq!(depth.at(Vec2::new(11.0, 20.0)), 5.0);
        assert_eq!(depth.at(Vec2::new(12.0, 22.0)), 10.0);
        assert_eq!(depth.at(Vec2::new(10.0, 24.0)), -128.0);
        assert_eq!(depth.at(Vec2::new(99.0, 99.0)), 127.0);
    }
}
