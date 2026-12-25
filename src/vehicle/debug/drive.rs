/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The debug drive: driving an empty vehicle without getting in.
//!
//! While the Vehicle tab's "Debug drive" box is ticked (`panel::Panel`,
//! which keeps it with the debug window open or shut) and the camera is
//! not in free-fly, the vehicle nearest the camera is driven by the same
//! keys,
//! through the same code, as from its driving seat
//! (`vehicle::controls`): this only says which vehicle
//! ([`AtTheWheel::debug`]). The player stands still for as long. It
//! works from any seat but the driving one: **a vehicle with someone in
//! its driving seat is that driver's, and the debug drive leaves it
//! alone.**

use bevy::prelude::*;

use crate::{player::CameraMode, render::MainCamera};

use super::{
    super::{AtTheWheel, Definitions, Occupants, Vehicle, VehicleControls},
    checks::CheckRun,
    panel::Panel,
};

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        debug_drive.before(super::super::controls::DriveSystems),
    );
}

type Drivable<'a> = (Entity, &'a GlobalTransform, &'a Vehicle, &'a Occupants);

fn debug_drive(
    panel: Res<Panel>,
    mode: Option<Res<CameraMode>>,
    defs: Res<Definitions>,
    mut at: ResMut<AtTheWheel>,
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    vehicles: Query<Drivable, (With<VehicleControls>, Without<CheckRun>)>,
) {
    let free_fly = mode.is_some_and(|mode| *mode == CameraMode::FreeFly);
    let active = panel.drive && !free_fly && at.seated.is_none();
    let eye = cameras.iter().next().map(GlobalTransform::translation);
    let nearest = eye.filter(|_| active).and_then(|eye| {
        vehicles
            .iter()
            .map(|(entity, at, vehicle, occupants)| {
                let taken = defs
                    .get(vehicle.def)
                    .driving_seat()
                    .is_some_and(|seat| !occupants.is_free(seat));
                (entity, at.translation().distance_squared(eye), taken)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|&(.., taken)| !taken)
            .map(|(entity, ..)| entity)
    });
    if at.debug != nearest {
        at.debug = nearest;
    }
}
