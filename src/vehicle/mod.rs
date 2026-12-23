/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Vehicles: what each is (`definition`, one data file a vehicle), its
//! scenes and detail levels (`lod`), the pose of its moving parts (`pose`)
//! and its clips. Nothing drives yet. See
//! `docs/decisions/0026-vehicle-import.md`.

// The debug panel of step 6 is what reads the rest of these.
#[allow(dead_code)]
pub mod body;
#[allow(dead_code)]
pub mod clips;
pub mod debug;
#[allow(dead_code, unused_imports)]
pub mod definition;
#[allow(dead_code)]
pub mod lod;
#[allow(dead_code)]
pub mod pose;
#[allow(dead_code)]
mod spawn;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

#[allow(unused_imports)]
pub use definition::{DefId, Definitions, VehicleDef};
#[allow(unused_imports)]
pub use lod::{LevelRig, VehicleLevel, VehicleLod};
#[allow(unused_imports)]
pub use pose::VehiclePose;
#[allow(unused_imports)]
pub use spawn::{Vehicle, spawn_vehicle, vehicle};

pub struct VehiclePlugin;

impl Plugin for VehiclePlugin {
    fn build(&self, app: &mut App) {
        definition::build(app);
        clips::build(app);
        lod::build(app);
        pose::build(app);
        body::build(app);
        debug::build(app);
    }
}
