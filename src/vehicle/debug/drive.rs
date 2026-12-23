/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! **The debug drive of handoff V2. Handoffs V3 to V5 (engine, gearbox,
//! player controls) replace it.**
//!
//! While the panel's "Debug drive" row is on and the camera is not in
//! free-fly, the movement keys drive the vehicle nearest the camera: W and
//! S are the throttle forward and back (a push at the rear wheels), A and
//! D steer, jump (Space) is the brake, H puts the handbrake on and off and
//! G the front axle's drive. The keys are taken from the player for as
//! long (`input::DebugDrive`).

use bevy::prelude::*;

use crate::{
    input::{Actions, DebugDrive},
    player::CameraMode,
    render::MainCamera,
};

use super::{super::VehicleControls, checks::CheckRun, panel::Panel};

pub(super) fn build(app: &mut App) {
    app.add_systems(Update, debug_drive);
}

fn debug_drive(
    panel: Res<Panel>,
    mode: Option<Res<CameraMode>>,
    actions: Res<Actions>,
    mut routed: ResMut<DebugDrive>,
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    mut vehicles: Query<(Entity, &GlobalTransform, &mut VehicleControls), Without<CheckRun>>,
    mut driven: Local<Option<Entity>>,
) {
    let free_fly = mode.is_some_and(|mode| *mode == CameraMode::FreeFly);
    let active = panel.drive && !free_fly;
    if routed.0 != active {
        routed.0 = active;
    }
    let eye = cameras.iter().next().map(GlobalTransform::translation);
    let nearest = eye.filter(|_| active).and_then(|eye| {
        vehicles
            .iter()
            .map(|(entity, at, _)| (entity, at.translation().distance_squared(eye)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, _)| entity)
    });
    // Let go of the one that is no longer driven; its handbrake and front
    // drive stay as they were left.
    if *driven != nearest {
        if let Some((.., mut controls)) = driven.and_then(|entity| vehicles.get_mut(entity).ok()) {
            controls.throttle = 0.0;
            controls.steer = 0.0;
            controls.brake = 0.0;
        }
        *driven = nearest;
    }
    let Some((.., mut controls)) = nearest.and_then(|entity| vehicles.get_mut(entity).ok()) else {
        return;
    };
    let next = VehicleControls {
        throttle: actions.drive.y,
        // A is left, and left is positive.
        steer: -actions.drive.x,
        brake: f32::from(actions.drive_brake),
        handbrake: controls.handbrake ^ actions.drive_handbrake,
        front_drive: controls.front_drive ^ actions.drive_front_axle,
    };
    if *controls != next {
        *controls = next;
    }
}
