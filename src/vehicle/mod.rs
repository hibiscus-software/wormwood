/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Vehicles: what each is (`definition`, one data file a vehicle), its
//! scenes and detail levels (`lod`), the pose of its moving parts (`pose`)
//! and its clips, how it stands and moves on its wheels (`dynamics`), the
//! engine and gears that turn them (`powertrain`) and the dashboard that
//! shows it (`dash`). See `docs/decisions/0026-vehicle-import.md`,
//! `0027-suspension-tyres.md` and `0028-engine-gears.md`.

pub mod access;
pub mod body;
pub mod clips;
pub mod dash;
pub mod debug;
pub mod definition;
pub mod dynamics;
pub mod lod;
pub mod pose;
pub mod powertrain;
mod spawn;

#[cfg(test)]
pub(crate) mod tests;

use bevy::prelude::*;

pub use access::{Occupants, Panels};
pub use definition::{DefId, Definitions, VehicleDef};
pub use dynamics::{RunningGear, VehicleControls};
pub use lod::{LevelRig, VehicleLod};
pub use pose::VehiclePose;
pub use powertrain::{AutoClutch, Drivetrain, EngineState, EngineSupplies};
pub use spawn::{Vehicle, spawn_vehicle, vehicle};

pub struct VehiclePlugin;

impl Plugin for VehiclePlugin {
    fn build(&self, app: &mut App) {
        definition::build(app);
        clips::build(app);
        lod::build(app);
        pose::build(app);
        body::build(app);
        access::build(app);
        dynamics::build(app);
        powertrain::build(app);
        dash::build(app);
        debug::build(app);
    }
}
