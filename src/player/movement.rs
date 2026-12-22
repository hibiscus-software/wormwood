/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! `assets/data/movement.ron`: the numbers the player moves by. What is
//! the same for every body is here (the capsule's radius, the step); what
//! differs between bodies is measured from the skeleton
//! (`BodyMeasurements`).

use bevy::prelude::*;
use serde::Deserialize;

use crate::{character::skeleton::BodyMeasurements, core::tiered_textures::on_disk};

/// The data file, relative to the asset root.
const MOVEMENT_FILE: &str = "data/movement.ron";

/// Movement tuning, as the data file gives it. Lengths in metres.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Movement {
    /// Radius of the controller's capsule, the same for every body.
    pub capsule_radius: f32,
    /// The highest step taken without a jump, the same for every body.
    pub step_height: f32,
    pub stance: StanceTuning,
}

/// How the body crouches and lies down. Heights and lengths are shares of
/// the body's height (`BodyMeasurements::height`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StanceTuning {
    /// Notches of the wheel from standing to the full crouch.
    pub steps: u32,
    /// The capsule's height at the full crouch.
    pub crouch_height: f32,
    /// Seconds the capsule takes to follow a change of stance.
    pub change_time: f32,
    /// Radius of the prone collider, a capsule lying along the body.
    pub prone_radius: f32,
    /// Its whole length.
    pub prone_length: f32,
    /// How far its middle is ahead of the hips.
    pub prone_centre: f32,
    /// Degrees a second a prone body turns to follow the view.
    pub prone_turn_rate: f32,
    /// Seconds each change to and from prone takes.
    pub stand_to_prone: f32,
    pub crouch_to_prone: f32,
    pub prone_to_crouch: f32,
    pub prone_to_stand: f32,
}

impl Movement {
    /// Reads the data file. It is part of the game: a missing or broken
    /// file stops the start with the reason.
    pub fn load() -> Self {
        let path = on_disk(MOVEMENT_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let movement: Self =
            ron::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        movement.check();
        movement
    }

    fn check(&self) {
        assert!(
            self.capsule_radius > 0.0 && self.step_height > 0.0,
            "{MOVEMENT_FILE}: capsule_radius and step_height must be above zero"
        );
        let stance = &self.stance;
        assert!(
            stance.steps > 0 && stance.change_time > 0.0,
            "{MOVEMENT_FILE}: stance.steps and stance.change_time must be above zero"
        );
        assert!(
            stance.crouch_height > 0.0 && stance.crouch_height < 1.0,
            "{MOVEMENT_FILE}: stance.crouch_height is a share of the body's height"
        );
        assert!(
            stance.prone_radius > 0.0 && stance.prone_length > 2.0 * stance.prone_radius,
            "{MOVEMENT_FILE}: the prone collider must be longer than it is thick"
        );
        for time in [
            stance.stand_to_prone,
            stance.crouch_to_prone,
            stance.prone_to_crouch,
            stance.prone_to_stand,
        ] {
            assert!(
                time > 0.0,
                "{MOVEMENT_FILE}: the changes to and from prone take time"
            );
        }
    }

    /// The upright capsule's height at a stance (0 standing, 1 the full
    /// crouch), never less than a ball of its radius.
    pub fn capsule_height(&self, measurements: &BodyMeasurements, stance: f32) -> f32 {
        let share = 1.0 + (self.stance.crouch_height - 1.0) * stance.clamp(0.0, 1.0);
        (measurements.capsule_height() * share).max(2.0 * self.capsule_radius)
    }

    /// The stance at which the upright capsule is `height` tall.
    pub fn stance_of(&self, measurements: &BodyMeasurements, height: f32) -> f32 {
        let full = measurements.capsule_height();
        ((full - height) / (full * (1.0 - self.stance.crouch_height))).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
impl Movement {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        let movement: Self = ron::from_str(include_str!("../../assets/data/movement.ron")).unwrap();
        movement.check();
        movement
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both bodies get the stage 01 radius and step, and capsules as tall
    /// as themselves.
    #[test]
    fn one_radius_for_every_body() {
        let movement = Movement::from_repository();
        assert_eq!(movement.capsule_radius, 0.35);
        assert_eq!(movement.step_height, 0.45);
        for body in [BodyMeasurements::TEST_MALE, BodyMeasurements::TEST_FEMALE] {
            assert_eq!(movement.capsule_height(&body, 0.0), body.height);
            // The stance and the capsule's height are two ways of saying
            // the same thing.
            for stance in [0.0, 0.25, 0.5, 1.0] {
                let height = movement.capsule_height(&body, stance);
                assert!(height > 2.0 * movement.capsule_radius);
                assert!((movement.stance_of(&body, height) - stance).abs() < 1e-5);
            }
        }
    }
}
