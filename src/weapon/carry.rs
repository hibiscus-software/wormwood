/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How a weapon is carried when it is not in the hands, and how long it
//! takes to come up and to go back (`assets/data/weapon_carry.ron`).

use bevy::prelude::*;
use serde::Deserialize;

use crate::core::tiered_textures::on_disk;

const CARRY_FILE: &str = "data/weapon_carry.ron";

#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarryTuning {
    /// Seconds from the slot to the hands.
    pub bring_up_s: f32,
    /// Seconds from the hands to the slot.
    pub put_away_s: f32,
}

impl CarryTuning {
    pub fn load() -> Self {
        let path = on_disk(CARRY_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.bring_up_s > 0.0 && tuning.put_away_s > 0.0,
            "{CARRY_FILE}: bringing a weapon up and putting it away take time"
        );
        tuning
    }
}

#[cfg(test)]
impl CarryTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../assets/data/weapon_carry.ron"),
            CARRY_FILE,
        )
    }
}
