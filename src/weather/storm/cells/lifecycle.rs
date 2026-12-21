/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A storm cell's life, as functions of its phase (0 at birth, 1 when it
//! is gone).
//!
//! A single cell lives through three stages (Byers and Braham, 1949):
//!
//! - **building**: an updraught only. The tower climbs; no rain reaches
//!   the ground yet.
//! - **mature**: updraught and downdraught side by side. The top reaches
//!   its height and spreads into an anvil; the rain, the lightning and
//!   the cold outflow at the ground are at their strongest.
//! - **decaying**: the downdraught has cut the updraught off. The rain
//!   thins, the tower dissolves from below, and the anvil is the last
//!   thing left.
//!
//! Every curve is smooth and starts and ends at zero, so a cell appears
//! and disappears without a step in anything it drives.

use std::fmt;

/// Phase at which the building stage ends and the mature one begins, and
/// at which the mature one ends.
pub const MATURE_FROM: f32 = 0.3;
pub const MATURE_TO: f32 = 0.7;

/// The stage of a cell's life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Building,
    Mature,
    Decaying,
}

impl Stage {
    pub fn of(phase: f32) -> Self {
        if phase < MATURE_FROM {
            Self::Building
        } else if phase < MATURE_TO {
            Self::Mature
        } else {
            Self::Decaying
        }
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Building => "building",
            Self::Mature => "mature",
            Self::Decaying => "decaying",
        })
    }
}

pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far the tower has climbed, 0 (no higher than the cloud around it)
/// to 1 (its full height). It keeps its height while it decays.
pub fn development(phase: f32) -> f32 {
    smoothstep(0.0, MATURE_FROM + 0.04, phase)
}

/// How much of the tower's cloud there is, 0 to 1: it condenses in the
/// first minutes and dissolves at the end.
pub fn presence(phase: f32) -> f32 {
    smoothstep(0.0, 0.06, phase) * (1.0 - smoothstep(0.8, 0.98, phase))
}

/// How much of the anvil's cloud there is, 0 to 1. It forms as the top
/// reaches its height and outlasts the tower.
pub fn anvil_presence(phase: f32) -> f32 {
    smoothstep(MATURE_FROM - 0.06, MATURE_FROM + 0.06, phase) * (1.0 - smoothstep(0.9, 1.0, phase))
}

/// How far the anvil has spread, 0 to 1.
pub fn anvil_spread(phase: f32) -> f32 {
    smoothstep(MATURE_FROM - 0.06, MATURE_TO - 0.04, phase)
}

/// The cell's activity, 0 to 1: its rain and its lightning.
pub fn activity(phase: f32) -> f32 {
    smoothstep(0.22, 0.42, phase) * (1.0 - smoothstep(0.62, 0.92, phase))
}

/// How far the cold outflow has spread ahead of the rain, 0 to 1.
pub fn outflow_spread(phase: f32) -> f32 {
    smoothstep(0.2, 0.6, phase)
}

/// The strength of the outflow wind behind its front, 0 to 1.
pub fn outflow(phase: f32) -> f32 {
    smoothstep(0.2, 0.36, phase) * (1.0 - smoothstep(0.68, 0.98, phase))
}

/// How cold the pool of air under the cell is, 0 to 1. It lingers after
/// the rain.
pub fn cold_pool(phase: f32) -> f32 {
    smoothstep(0.24, 0.44, phase) * (1.0 - smoothstep(0.84, 1.0, phase))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURVES: [fn(f32) -> f32; 8] = [
        development,
        presence,
        anvil_presence,
        anvil_spread,
        activity,
        outflow_spread,
        outflow,
        cold_pool,
    ];

    #[test]
    fn nothing_at_birth_and_no_steps() {
        for curve in CURVES {
            assert_eq!(curve(0.0), 0.0);
            let mut previous = 0.0;
            for step in 1..=1000 {
                let value = curve(step as f32 / 1000.0);
                assert!((0.0..=1.0).contains(&value));
                assert!((value - previous).abs() < 0.03);
                previous = value;
            }
        }
        // All that a cell lays on the ground is gone when it is.
        for curve in [presence, anvil_presence, activity, outflow, cold_pool] {
            assert_eq!(curve(1.0), 0.0);
        }
    }

    #[test]
    fn the_stages_come_in_order() {
        // Building: a tower, no rain.
        assert_eq!(Stage::of(0.15), Stage::Building);
        assert!(development(0.15) > 0.3 && presence(0.15) == 1.0);
        assert_eq!(activity(0.15), 0.0);
        // Mature: everything at its strongest.
        assert_eq!(Stage::of(0.5), Stage::Mature);
        assert!(activity(0.5) == 1.0 && development(0.5) == 1.0 && outflow(0.5) == 1.0);
        // Decaying: the rain is going, the anvil is still there.
        assert_eq!(Stage::of(0.88), Stage::Decaying);
        assert!(activity(0.88) < 0.1 && anvil_presence(0.88) > 0.9);
        // The gust front spreads before the rain is at its heaviest.
        assert!(outflow(0.3) > activity(0.3));
    }
}
