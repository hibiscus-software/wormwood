/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The view out of a seat: the camera at the seated body's eyes, turning
//! with the mouse inside the limits the vehicle's data gives, and
//! carried with the vehicle. The eye point is the point between the
//! posed eye joints, steadied as on foot (`camera::eye`): the view takes
//! the `head_motion` share of how the head moves in the seat and none of
//! it at 0.

use bevy::prelude::*;

use super::{Joints, Phase, Seated};
use crate::{
    character::skeleton::CharacterSkeleton,
    core::Settings,
    input::Actions,
    player::{
        CameraMode, Eye, Player, PlayerCamera, PlayerLook,
        body::PlayerBody,
        camera::{LOOK_RATE, posed_eyes},
    },
    vehicle::{Definitions, Vehicle, access::seat_frame},
};

/// How long the steady eye takes to follow the body into and about the
/// seat, seconds.
const EYE_SETTLE_S: f32 = 0.25;

/// Turns the seated view with the mouse, inside the seat's limits.
pub(in crate::player) fn look(
    actions: Res<Actions>,
    settings: Res<Settings>,
    mode: Res<CameraMode>,
    defs: Res<Definitions>,
    vehicles: Query<&Vehicle>,
    mut players: Query<&mut Seated, With<Player>>,
) {
    let Ok(mut seated) = players.single_mut() else {
        return;
    };
    if *mode != CameraMode::FirstPerson {
        return;
    }
    let Some(limits) = vehicles
        .get(seated.vehicle)
        .ok()
        .and_then(|vehicle| defs.get(vehicle.def).seating)
        .map(|seating| seating.first_person)
    else {
        return;
    };
    let controls = &settings.controls;
    let mut delta = actions.look * (LOOK_RATE * controls.mouse_sensitivity);
    if controls.invert_y {
        delta.y = -delta.y;
    }
    let yaw = limits.yaw.to_radians();
    let turned = Vec2::new(
        (seated.look.x - delta.x).clamp(-yaw, yaw),
        (seated.look.y - delta.y).clamp(limits.pitch.0.to_radians(), limits.pitch.1.to_radians()),
    );
    if seated.look != turned {
        seated.look = turned;
    }
}

/// Finds the seated eye point and, in first person, puts the camera
/// there, looking where the seat's view looks.
#[allow(clippy::too_many_arguments)]
pub(in crate::player) fn view(
    time: Res<Time>,
    (mode, settings): (Res<CameraMode>, Res<Settings>),
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, &Transform), Joints>,
    mut players: Query<(&Transform, &mut Seated, &mut Eye), With<Player>>,
    body: Option<Single<(Entity, &CharacterSkeleton), With<PlayerBody>>>,
    parents: Query<&ChildOf>,
    joints: Query<&Transform, Joints>,
    mut look: ResMut<PlayerLook>,
    mut camera: Single<&mut Transform, (With<PlayerCamera>, Without<Player>)>,
) {
    let Ok((root, mut seated, mut eye)) = players.single_mut() else {
        return;
    };
    let Ok((vehicle, place)) = vehicles.get(seated.vehicle) else {
        return;
    };
    let posed = body
        .as_deref()
        .and_then(|&(body, skeleton)| posed_eyes(skeleton, body, &parents, &joints))
        .unwrap_or(eye.point);
    let follow = 1.0 - (-time.delta_secs() / EYE_SETTLE_S).exp();
    let steady = seated.eye.map_or(posed, |now| now.lerp(posed, follow));
    seated.eye = Some(steady);
    let share = settings.video.head_motion.clamp(0.0, 1.0);
    eye.point = steady + (posed - steady) * share;

    if *mode != CameraMode::FirstPerson {
        return;
    }
    // The view is the seat's, turned by the look; while the body is
    // carried in or out its root is not yet the seat's.
    let frame = seat_frame(defs.get(vehicle.def), seated.seat);
    let turned = Quat::from_euler(EulerRot::YXZ, seated.look.x, seated.look.y, 0.0);
    let world = place.rotation * frame.rotation * turned;
    camera.translation = eye.point;
    camera.rotation = root.rotation.inverse() * world;
    // What else asks where the player looks (the prompt's ray, the
    // compass) is told in the world's terms.
    let ahead = world * Vec3::NEG_Z;
    look.yaw = super::yaw_of(ahead).rem_euclid(std::f32::consts::TAU);
    look.pitch = ahead.y.clamp(-1.0, 1.0).asin();
    // Standing outside waiting for the door, the view is still the
    // body's own.
    if matches!(seated.phase, Phase::Opening { .. }) {
        seated.look.x = seated
            .look
            .x
            .clamp(-std::f32::consts::PI, std::f32::consts::PI);
    }
}
