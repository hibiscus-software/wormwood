/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Vehicles: what each is (`definition`, one data file a vehicle), and from
//! handoff V1 on their scenes, detail levels and bodies. Nothing drives
//! yet. See `docs/decisions/0026-vehicle-import.md`.

// Until the spawning of step 4 reads the definitions.
#[allow(dead_code, unused_imports)]
pub mod definition;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

#[allow(unused_imports)]
pub use definition::{DefId, Definitions, VehicleDef};

pub struct VehiclePlugin;

impl Plugin for VehiclePlugin {
    fn build(&self, app: &mut App) {
        definition::build(app);
    }
}
