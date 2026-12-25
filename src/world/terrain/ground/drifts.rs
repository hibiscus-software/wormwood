/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The drifts of tall seeding grass in the open ground: where they lie.
//! The grass's tufts stand thick in them (`world::grass::tufts`) and the
//! ground map's dead share leans to straw under them, so the canopy's
//! tint and the blades are pale and tawny where the tall grass is.

use bevy::prelude::*;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

/// The drifts' noise: metres to a period, and where a drift begins and is
/// full.
const DRIFT_PERIOD: f64 = 55.0;
const DRIFT_EDGE: (f32, f32) = (0.08, 0.22);
const DRIFT_SEED: u32 = 0x0d21_f700;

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
