/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Vehicles: what each is (`definition`, one data file a vehicle), its
//! scenes and detail levels (`lod`), the pose of its moving parts (`pose`)
//! and its clips, and how it stands and moves on its wheels (`dynamics`).
//! See `docs/decisions/0026-vehicle-import.md` and
//! `docs/decisions/0027-suspension-tyres.md`.

pub mod body;
pub mod clips;
pub mod debug;
pub mod definition;
pub mod dynamics;
pub mod lod;
pub mod pose;
mod spawn;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

pub use definition::{DefId, Definitions, VehicleDef};
pub use dynamics::{RunningGear, VehicleControls};
pub use lod::{LevelRig, VehicleLod};
pub use pose::VehiclePose;
pub use spawn::{Vehicle, spawn_vehicle, vehicle};

pub struct VehiclePlugin;

impl Plugin for VehiclePlugin {
    fn build(&self, app: &mut App) {
        definition::build(app);
        clips::build(app);
        lod::build(app);
        pose::build(app);
        body::build(app);
        dynamics::build(app);
        debug::build(app);
    }
}
