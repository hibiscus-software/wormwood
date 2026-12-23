/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! **The debug drive of handoff V3. Handoff V5 (the player's controls)
//! replaces it.**
//!
//! While the panel's "Debug drive" row is on and the camera is not in
//! free-fly, the keys drive the vehicle nearest the camera, through its
//! engine and gears:
//!
//! - W the throttle, S or jump (Space) the brake, A and D steer;
//! - Left Shift the clutch pedal (it does nothing while the automatic
//!   clutch is on), E and Q the gear lever up and down
//!   (R, N, 1, 2, 3, 4);
//! - I the key: it turns the ignition on and, held, the starter; with the
//!   engine running it turns it off;
//! - H the handbrake, G the front axle, L the range, T the fuel tank,
//!   U the automatic clutch, B the lights (off, dipped, high beam).
//!
//! The keys are taken from the player for as long (`input::DebugDrive`).

use bevy::prelude::*;

use crate::{
    input::{Actions, DebugDrive},
    player::CameraMode,
    render::MainCamera,
};

use super::{
    super::{AutoClutch, EngineState, VehicleControls},
    checks::CheckRun,
    panel::Panel,
};

pub(super) fn build(app: &mut App) {
    app.add_systems(Update, debug_drive);
}

type Driven<'a> = (
    Entity,
    &'a GlobalTransform,
    &'a mut VehicleControls,
    &'a mut AutoClutch,
    &'a EngineState,
);

fn debug_drive(
    panel: Res<Panel>,
    mode: Option<Res<CameraMode>>,
    actions: Res<Actions>,
    mut routed: ResMut<DebugDrive>,
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    mut vehicles: Query<Driven, Without<CheckRun>>,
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
            .map(|(entity, at, ..)| (entity, at.translation().distance_squared(eye)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, _)| entity)
    });
    // Let go of the one that is no longer driven: the pedals come up and
    // the starter is let go; its levers, key and switches stay as they
    // were left.
    if *driven != nearest {
        if let Some((_, _, mut controls, ..)) =
            driven.and_then(|entity| vehicles.get_mut(entity).ok())
        {
            controls.throttle = 0.0;
            controls.steer = 0.0;
            controls.brake = 0.0;
            controls.clutch = 0.0;
            controls.starter = false;
        }
        *driven = nearest;
    }
    let Some((_, _, mut controls, mut auto, state)) =
        nearest.and_then(|entity| vehicles.get_mut(entity).ok())
    else {
        return;
    };
    if actions.drive_auto_clutch {
        auto.0 = !auto.0;
    }
    // The key: off with the engine running, on (and the starter with it
    // for as long as it is held) otherwise.
    let mut ignition = controls.ignition;
    if actions.drive_key {
        ignition = !state.running;
    }
    let starter = ignition && actions.drive_key_held && !state.running;
    let (lights, high_beam) = if actions.drive_lights {
        match (controls.lights, controls.high_beam) {
            (false, _) => (true, false),
            (true, false) => (true, true),
            (true, true) => (false, false),
        }
    } else {
        (controls.lights, controls.high_beam)
    };
    let next = VehicleControls {
        throttle: actions.drive.y.max(0.0),
        // A is left, and left is positive.
        steer: -actions.drive.x,
        brake: f32::from(actions.drive_brake).max(-actions.drive.y),
        clutch: f32::from(actions.drive_clutch),
        handbrake: controls.handbrake ^ actions.drive_handbrake,
        gear: controls.gear.stepped(actions.drive_gear),
        low_range: controls.low_range ^ actions.drive_range,
        front_drive: controls.front_drive ^ actions.drive_front_axle,
        ignition,
        starter,
        tank: if actions.drive_tank {
            1 - controls.tank.min(1)
        } else {
            controls.tank
        },
        lights,
        high_beam,
        ..*controls
    };
    if *controls != next {
        *controls = next;
    }
}
