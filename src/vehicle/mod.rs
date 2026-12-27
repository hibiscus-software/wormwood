/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Vehicles: what each is (`definition`, one data file a vehicle), its
//! scenes and detail levels (`lod`), the pose of its moving parts (`pose`)
//! and its clips, how it stands and moves on its wheels (`dynamics`), the
//! engine and gears that turn them (`powertrain`), the dashboard that
//! shows it (`dash`), how it is got into (`access`) and how it is driven
//! by hand (`controls`). See `docs/decisions/0026-vehicle-import.md`,
//! `0027-suspension-tyres.md`, `0028-engine-gears.md`,
//! `0029-interaction-seats.md` and `0030-driving-controls.md`; what of it
//! is fitted by hand and poured in (`parts`), `0031-carry-parts.md`; what
//! it carries (`cargo`), `0059-cargo.md`.

pub mod access;
pub mod body;
pub mod cargo;
pub mod clips;
pub mod controls;
pub mod dash;
pub mod debug;
pub mod definition;
pub mod dynamics;
pub mod effects;
pub mod lod;
pub mod parts;
pub mod pose;
pub mod powertrain;
mod spawn;
pub mod wear;

#[cfg(test)]
pub(crate) mod tests;

use bevy::prelude::*;

pub use access::{Occupants, Panels};
pub use controls::{AtTheWheel, Cab};
pub use definition::{DefId, Definitions, VehicleDef};
pub use dynamics::{RunningGear, VehicleControls};
pub use lod::{LevelRig, VehicleLod};
pub use parts::{Fitout, Parts, PartsState, Preset};
pub use pose::VehiclePose;
pub use powertrain::{AutoClutch, Drivetrain, EngineState};
pub use spawn::{Omitted, Vehicle, spawn_vehicle, vehicle};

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
        parts::build(app);
        cargo::build(app);
        wear::build(app);
        controls::build(app);
        dash::build(app);
        effects::build(app);
        debug::build(app);
    }
}
