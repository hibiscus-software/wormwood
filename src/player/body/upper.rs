/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tells the body's procedural layers what the player is doing with its
//! upper body: the one place where the player's lean and view become an
//! [`UpperBody`](crate::character::procedural::UpperBody). The view is
//! the mouse's alone ([`PlayerLook`]); nothing here reads a key.

use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;

use super::PlayerBody;
use crate::{
    character::{
        animation::ClipSet, ik::FootPlacement, procedural::UpperBody, skeleton::BodyMeasurements,
    },
    player::{
        CameraMode, CharacterState, Facing, Lean, Lie, Movement, Player, PlayerLook, Posture,
        Puppet, Stance, body_rotation, camera::steady_eye, controller::query_filter, in_control,
        lean::limit_now, seat::Seated,
    },
};

type Holding<'a> = (
    Entity,
    &'a LinearVelocity,
    &'a CharacterState,
    &'a BodyMeasurements,
    &'a Lean,
    &'a Stance,
    &'a Posture,
    &'a Facing,
    &'a Lie,
    Option<&'a Seated>,
);

/// Where a view looks from the way a body faces, in the body's own space
/// (facing +Z, its left along +X): radians up, and radians to its left.
pub(in crate::player) fn look_from(body: Quat, look: PlayerLook) -> (f32, f32) {
    let ahead = body.inverse() * (look.rotation() * Vec3::NEG_Z);
    (ahead.y.clamp(-1.0, 1.0).asin(), ahead.x.atan2(ahead.z))
}

pub(super) fn drive(
    (movement, set, time): (Res<Movement>, Res<ClipSet>, Res<Time>),
    look: Res<PlayerLook>,
    (mode, puppet): (Res<CameraMode>, Res<Puppet>),
    player: Single<Holding, With<Player>>,
    body: Single<(Entity, &mut UpperBody, Option<&mut FootPlacement>), With<PlayerBody>>,
    mut commands: Commands,
    mut worked: Local<f32>,
) {
    let (player, velocity, state, measurements, lean, stance, posture, facing, lie, seated) =
        *player;
    let (body, mut upper, feet) = body.into_inner();
    let sitting = seated.is_some_and(Seated::sitting);

    // The feet are put on the ground while the body stands on it: not in
    // the air, lying down or in a seat.
    let standing = if state.grounded && !sitting {
        1.0 - posture.lying()
    } else {
        0.0
    };
    match feet {
        Some(mut feet) => {
            if feet.weight != standing {
                feet.weight = standing;
            }
        }
        None => {
            commands.entity(body).insert(FootPlacement {
                weight: standing,
                filter: query_filter(player),
            });
        }
    }

    let mut next = *upper;
    // Moving fast for a while, the body breathes faster and deeper.
    *worked = movement
        .breath
        .worked(*worked, velocity.0.xz().length(), time.delta_secs());
    (next.breath_rate, next.breath_depth) = movement.breath.breath(*worked);
    if sitting {
        // In a seat the body is the seat's.
        next.lean = 0.0;
        next.lean_reach = 0.0;
        next.hips = 0.0;
        next.pitch = 0.0;
        next.yaw = 0.0;
        next.eye = None;
    } else {
        // The eye is where the stance has it, and the body is posed
        // under it.
        next.crouch = stance.height.clamp(0.0, 1.0);
        next.lying = posture.lying();
        next.eye = Some(steady_eye(&set, measurements, stance.height, *posture));
        let limit = limit_now(&movement.lean, stance, *posture);
        next.lean = lean.amount * limit.angle.to_radians();
        next.lean_reach = lean.amount.abs() * limit.head_offset;
        // Lying down a lean is a roll of the upper body and no more.
        next.hips = 1.0 - posture.lying();
        // While the camera flies free the view is the camera's, not the
        // body's: the body goes on looking where it looked.
        if in_control(*mode, *puppet) {
            let (pitch, yaw) = look_from(body_rotation(*facing, *posture, *lie), *look);
            let (lowest, highest) = movement.look.pitch(posture.lying());
            let reach = movement.look.turn.to_radians();
            next.pitch = pitch.clamp(lowest, highest);
            next.yaw = yaw.clamp(-reach, reach);
        }
    }
    if *upper != next {
        *upper = next;
    }
}
