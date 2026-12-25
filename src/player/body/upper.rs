/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tells the body's procedural layers what the player is doing with its
//! upper body: the one place where the player's lean becomes a
//! [`UpperBody`](crate::character::procedural::UpperBody).

use bevy::prelude::*;

use super::PlayerBody;
use crate::{
    character::procedural::UpperBody,
    player::{Lean, Movement, Player, Posture, Stance, lean::limit_now, seat::Seated},
};

type Holding<'a> = (&'a Lean, &'a Stance, &'a Posture, Option<&'a Seated>);

pub(super) fn drive(
    movement: Res<Movement>,
    player: Single<Holding, With<Player>>,
    mut upper: Single<&mut UpperBody, With<PlayerBody>>,
) {
    let (lean, stance, posture, seated) = *player;
    let mut next = **upper;
    if seated.is_some_and(Seated::sitting) {
        // In a seat the body is the seat's.
        next.lean = 0.0;
        next.lean_reach = 0.0;
        next.hips = 0.0;
    } else {
        let limit = limit_now(&movement.lean, stance, *posture);
        next.lean = lean.amount * limit.angle.to_radians();
        next.lean_reach = lean.amount.abs() * limit.head_offset;
        // Lying down a lean is a roll of the upper body and no more.
        next.hips = 1.0 - posture.lying();
    }
    if **upper != next {
        **upper = next;
    }
}
