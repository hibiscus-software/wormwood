/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Putting a vehicle in the world: [`vehicle`] is the bundle, and
//! everything else (its level scenes, its body) follows from it.

use bevy::prelude::*;

use super::{
    definition::{DefId, Definitions},
    lod::VehicleLod,
    pose::VehiclePose,
};

/// A vehicle: the root of its level scenes and, from the body on, its
/// rigid body. Its transform is the model's frame: the origin on the
/// ground midway between the axles, -Z forward.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(Transform, Visibility)]
pub struct Vehicle {
    pub def: DefId,
    /// Index into the definition's finishes.
    pub finish: usize,
}

/// The options a vehicle was spawned without: a bit for each of its
/// definition's `options` (handoff VT1). It comes with the vehicle, as
/// the fit-out does; one without the component has them all.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Omitted(pub u32);

/// A vehicle of this definition and finish, placed at `at`.
pub fn vehicle(defs: &Definitions, def: DefId, finish: usize, at: Transform) -> impl Bundle {
    let definition = defs.get(def);
    assert!(
        finish < definition.finishes.len(),
        "vehicle {} has no finish {finish}",
        definition.id
    );
    (
        Name::new(format!(
            "Vehicle {} ({})",
            definition.id, definition.finishes[finish].id
        )),
        Vehicle { def, finish },
        VehicleLod::new(definition.levels()),
        VehiclePose::rest(definition),
        at,
    )
}

/// Spawns a vehicle. This is the call other code makes.
pub fn spawn_vehicle(
    commands: &mut Commands,
    defs: &Definitions,
    def: DefId,
    finish: usize,
    at: Transform,
) -> Entity {
    commands.spawn(vehicle(defs, def, finish, at)).id()
}
