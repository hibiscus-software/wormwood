/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the carried weight does.
//!
//! Up to the free weight, nothing. From there to the soft limit the
//! sprint, the jump and the recovery of stamina fall off in a straight
//! line and a sprint costs more. Past the soft limit there is no sprint
//! and no jump and walking itself tires. At the hard limit the body does
//! not move. Something taken may lift both limits for a while.

use bevy::prelude::*;
use serde::Deserialize;

/// The weights and what they cost (`vitals.ron`, `load`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadRules {
    /// Up to this, kg, the load costs nothing.
    pub free: f32,
    /// The soft and the hard limit, kg.
    pub soft: f32,
    pub hard: f32,
    /// At the soft limit: the sprint's speed, the jump's height and the
    /// recovery of stamina as shares of themselves, and how many times
    /// faster a sprint spends stamina.
    pub sprint: f32,
    pub jump: f32,
    pub recovery: f32,
    pub sprint_drain: f32,
    /// Past the soft limit, the stamina a second of walking costs.
    pub walk_drain: f32,
}

/// Weight the player carries that is no item: for trying the bands
/// while nothing in the game is heavy (the vitals panel sets it).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Ballast(pub f32);

/// Which stretch of the scale the load is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Band {
    #[default]
    Free,
    Heavy,
    Over,
    Rooted,
}

impl Band {
    pub fn label(self) -> &'static str {
        match self {
            Band::Free => "free",
            Band::Heavy => "heavy",
            Band::Over => "overloaded",
            Band::Rooted => "cannot move",
        }
    }
}

/// What the player carries and what that does to it now.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Burden {
    /// Carried, kg.
    pub weight: f32,
    /// The soft and hard limits as they stand, kg.
    pub soft: f32,
    pub hard: f32,
    pub band: Band,
    /// Multipliers on the sprint's speed, the jump's height, the recovery
    /// of stamina and what a sprint spends.
    pub sprint: f32,
    pub jump: f32,
    pub recovery: f32,
    pub sprint_drain: f32,
    /// The stamina a second of walking costs.
    pub walk_drain: f32,
}

impl Burden {
    /// The burden of `weight` with both limits lifted by `lift`.
    pub fn of(rules: &LoadRules, weight: f32, lift: f32) -> Self {
        let soft = rules.soft + lift;
        let hard = rules.hard + lift;
        let band = if weight >= hard {
            Band::Rooted
        } else if weight > soft {
            Band::Over
        } else if weight > rules.free {
            Band::Heavy
        } else {
            Band::Free
        };
        // How far from the free weight to the soft limit.
        let along = ((weight - rules.free) / (soft - rules.free).max(f32::EPSILON)).clamp(0.0, 1.0);
        let toward = |end: f32| 1.0 + (end - 1.0) * along;
        Self {
            weight,
            soft,
            hard,
            band,
            sprint: toward(rules.sprint),
            jump: toward(rules.jump),
            recovery: toward(rules.recovery),
            sprint_drain: toward(rules.sprint_drain),
            walk_drain: if matches!(band, Band::Over | Band::Rooted) {
                rules.walk_drain
            } else {
                0.0
            },
        }
    }

    /// Nothing carried.
    pub fn none(rules: &LoadRules) -> Self {
        Self::of(rules, 0.0, 0.0)
    }

    pub fn can_sprint(&self) -> bool {
        matches!(self.band, Band::Free | Band::Heavy)
    }

    pub fn can_jump(&self) -> bool {
        self.can_sprint()
    }

    pub fn can_move(&self) -> bool {
        self.band != Band::Rooted
    }
}

#[cfg(test)]
mod tests {
    use super::super::VitalsRules;
    use super::*;

    fn rules() -> LoadRules {
        VitalsRules::from_repository().load
    }

    #[test]
    fn a_light_load_costs_nothing() {
        let rules = rules();
        for weight in [0.0, 12.0, rules.free] {
            let burden = Burden::of(&rules, weight, 0.0);
            assert_eq!(burden.band, Band::Free);
            assert_eq!(
                (
                    burden.sprint,
                    burden.jump,
                    burden.recovery,
                    burden.sprint_drain
                ),
                (1.0, 1.0, 1.0, 1.0)
            );
            assert_eq!(burden.walk_drain, 0.0);
        }
    }

    #[test]
    fn a_heavy_load_falls_off_in_a_straight_line() {
        let rules = rules();
        let half = Burden::of(&rules, (rules.free + rules.soft) / 2.0, 0.0);
        assert_eq!(half.band, Band::Heavy);
        assert!((half.sprint - (1.0 + rules.sprint) / 2.0).abs() < 1e-5);
        assert!((half.jump - (1.0 + rules.jump) / 2.0).abs() < 1e-5);
        assert!((half.recovery - (1.0 + rules.recovery) / 2.0).abs() < 1e-5);
        assert!((half.sprint_drain - (1.0 + rules.sprint_drain) / 2.0).abs() < 1e-5);
        let full = Burden::of(&rules, rules.soft, 0.0);
        assert_eq!(full.band, Band::Heavy);
        assert_eq!(
            (full.sprint, full.jump, full.recovery, full.sprint_drain),
            (rules.sprint, rules.jump, rules.recovery, rules.sprint_drain)
        );
        assert!(full.can_sprint() && full.can_jump());
    }

    #[test]
    fn past_the_soft_limit_there_is_no_sprint_or_jump() {
        let rules = rules();
        let over = Burden::of(&rules, rules.soft + 5.0, 0.0);
        assert_eq!(over.band, Band::Over);
        assert!(!over.can_sprint() && !over.can_jump() && over.can_move());
        assert_eq!(over.walk_drain, rules.walk_drain);
        let rooted = Burden::of(&rules, rules.hard, 0.0);
        assert_eq!(rooted.band, Band::Rooted);
        assert!(!rooted.can_move());
    }

    #[test]
    fn a_lift_moves_both_limits() {
        let rules = rules();
        let lifted = Burden::of(&rules, rules.soft + 5.0, 10.0);
        assert_eq!(lifted.band, Band::Heavy);
        assert!(lifted.can_sprint());
        assert_eq!(
            (lifted.soft, lifted.hard),
            (rules.soft + 10.0, rules.hard + 10.0)
        );
        assert!(Burden::of(&rules, rules.hard + 5.0, 10.0).can_move());
    }
}
