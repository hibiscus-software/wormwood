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
pub struct Movement {
    /// Radius of the controller's capsule, the same for every body.
    pub capsule_radius: f32,
    /// The highest step taken without a jump, the same for every body.
    pub step_height: f32,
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
    }

    /// The capsule of a body: the shared radius and the length of the
    /// straight part that makes it as tall as the body.
    pub fn capsule(&self, measurements: &BodyMeasurements) -> (f32, f32) {
        let radius = self.capsule_radius;
        assert!(
            measurements.capsule_height() > 2.0 * radius,
            "{MOVEMENT_FILE}: a capsule of radius {radius} m does not fit a body {} m tall",
            measurements.capsule_height()
        );
        (radius, measurements.capsule_height() - 2.0 * radius)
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
            let (radius, segment) = movement.capsule(&body);
            assert_eq!(radius, 0.35);
            assert!((segment + 2.0 * radius - body.height).abs() < 1e-6);
        }
    }
}
