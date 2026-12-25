/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the ground is made of under a point: the one lookup that footsteps
//! and tyres share.
//!
//! The terrain's answer comes from the ground map, the same texture the
//! ground material blends turf, soil and mud with, so what a wheel grips is
//! what is drawn under it. Anything that is not the terrain says what it is
//! with a [`SurfaceTag`] on its collider; untagged things are unknown.

use bevy::prelude::*;

use super::ground::{GroundCell, SurfaceWater};

/// A kind of ground, as far as grip and sound go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Surface {
    Tarmac,
    /// Gravel, and bare earth worn hard: a dirt road.
    Gravel,
    #[default]
    Grass,
    Mud,
    Sand,
    Snow,
    /// Standing or running water deeper than a few centimetres, whatever
    /// its bed: what a foot comes down in. Tyres are told the bed.
    Water,
}

impl Surface {
    pub const ALL: [Surface; 7] = [
        Surface::Tarmac,
        Surface::Gravel,
        Surface::Grass,
        Surface::Mud,
        Surface::Sand,
        Surface::Snow,
        Surface::Water,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Surface::Tarmac => "tarmac",
            Surface::Gravel => "gravel",
            Surface::Grass => "grass",
            Surface::Mud => "mud",
            Surface::Sand => "sand",
            Surface::Snow => "snow",
            Surface::Water => "water",
        }
    }

    /// Whether water stays on top of it instead of soaking in.
    pub fn sealed(self) -> bool {
        self == Surface::Tarmac
    }
}

/// Ground wetter than this in the ground map is drawn as mud.
const MUD_WETNESS: f32 = 0.7;
/// Ground with less grass than this, or trampled more than this, is bare
/// earth: it grips like a dirt road.
const BARE_COVERAGE: f32 = 0.3;
const WORN_TRAMPLED: f32 = 0.6;

/// What a place on the terrain is, from its ground map cell. The terrain
/// has no tarmac, sand or snow.
pub fn of_cell(cell: GroundCell) -> Surface {
    if cell.wetness >= MUD_WETNESS {
        Surface::Mud
    } else if cell.coverage < BARE_COVERAGE || cell.trampled >= WORN_TRAMPLED {
        Surface::Gravel
    } else {
        Surface::Grass
    }
}

/// On a collider that is not the terrain: what it is made of.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceTag(pub Surface);

/// How wet a surface is for grip, 0 (dry) to 1 (soaked). A sealed surface
/// is as wet as the film of water on it; loose ground also as wet as it is
/// soaked, above the damp it always holds in October.
pub fn wetness(surface: Surface, water: &SurfaceWater) -> f32 {
    /// The soak of ground that counts as dry (`SurfaceWater::default`).
    const DAMP: f32 = 0.3;
    let film = water.film.clamp(0.0, 1.0);
    if surface.sealed() {
        return film;
    }
    let soaked = ((water.soak - DAMP) / (1.0 - DAMP)).clamp(0.0, 1.0);
    film.max(soaked)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(coverage: f32, wetness: f32, trampled: f32) -> GroundCell {
        GroundCell {
            coverage,
            wetness,
            trampled,
            dead: 0.5,
        }
    }

    #[test]
    fn cells_are_grass_earth_or_mud() {
        assert_eq!(of_cell(cell(0.9, 0.2, 0.0)), Surface::Grass);
        assert_eq!(of_cell(cell(0.1, 0.2, 0.0)), Surface::Gravel);
        assert_eq!(of_cell(cell(0.9, 0.2, 0.9)), Surface::Gravel);
        // Mud wins: a wet hollow is mud whether or not it is trampled.
        assert_eq!(of_cell(cell(0.1, 0.8, 0.9)), Surface::Mud);
    }

    #[test]
    fn the_default_ground_is_dry_for_grip() {
        let water = SurfaceWater::default();
        for surface in Surface::ALL {
            assert_eq!(wetness(surface, &water), 0.0, "{surface:?}");
        }
        let rain = SurfaceWater {
            soak: 1.0,
            film: 0.4,
            ..water
        };
        assert_eq!(wetness(Surface::Tarmac, &rain), 0.4);
        assert_eq!(wetness(Surface::Mud, &rain), 1.0);
    }
}
