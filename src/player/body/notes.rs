/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the character panel (F5) says about how the player's body is
//! moving: the panel knows nothing of the player, so the player writes
//! its lines for it ([`OwnerNotes`]).

use avian3d::prelude::*;
use bevy::prelude::*;

use super::PlayerBody;
use crate::{
    character::debug::OwnerNotes,
    input::OpenPanel,
    player::{
        BodyShape, CharacterState, Form, Lean, Locomotion, Movement, Player, Posture, Stance,
        stance::Clearance,
    },
};

type Moving<'a> = (
    &'a LinearVelocity,
    &'a CharacterState,
    &'a Stance,
    &'a Posture,
    &'a BodyShape,
    &'a Locomotion,
    &'a Lean,
);

pub(super) fn write_notes(
    open: Res<OpenPanel>,
    movement: Res<Movement>,
    player: Single<Moving, With<Player>>,
    mut notes: Single<&mut OwnerNotes, With<PlayerBody>>,
) {
    if *open != OpenPanel::Character {
        return;
    }
    let (velocity, state, stance, posture, shape, locomotion, lean) = *player;
    let steps = movement.stance.steps as f32;
    let posture = match *posture {
        Posture::Upright => "upright".to_owned(),
        Posture::Airborne => "in the air".to_owned(),
        Posture::Prone => "prone".to_owned(),
        Posture::ToProne { progress, .. } => format!("going prone {:.0}%", progress * 100.0),
        Posture::FromProne { progress, to, .. } => {
            format!("getting up {:.0}% to stance {to:.2}", progress * 100.0)
        }
    };
    let capsule = match shape.form {
        Form::Upright { height } => {
            format!("upright {height:.3} m tall, radius {:.3} m", shape.radius)
        }
        Form::Prone { .. } => format!(
            "lying {:.3} m long, radius {:.3} m",
            shape.length, shape.radius
        ),
    };
    let clearance = match stance.clearance {
        Clearance::Clear => "clear".to_owned(),
        Clearance::Low(fits) => format!("stopped: {fits:.3} m fits"),
        Clearance::NoRoomToLie => "no room to lie down".to_owned(),
        Clearance::NoRoomToTurn => "no room to turn".to_owned(),
    };
    let lines = vec![
        (
            "stance",
            format!(
                "{:.3} (step {:.1} of {steps:.0}), asked {:.3}, crouch {:.3}",
                stance.height,
                stance.height * steps,
                stance.wanted,
                stance.crouch
            ),
        ),
        ("posture", posture),
        ("capsule", capsule),
        ("clearance", clearance),
        (
            "lean",
            format!(
                "{:+.2} (asked {:+.2}), room left {:.2} right {:.2}{}",
                lean.amount,
                lean.wanted,
                lean.room[0],
                lean.room[1],
                if lean.stopped() {
                    ", stopped by something"
                } else {
                    ""
                }
            ),
        ),
        (
            "speed",
            format!(
                "{:.2} m/s{}{}",
                velocity.0.with_y(0.0).length(),
                if locomotion.walk { ", slow walk" } else { "" },
                if state.grounded {
                    ""
                } else {
                    ", off the ground"
                }
            ),
        ),
    ];
    if notes.lines != lines {
        notes.lines = lines;
    }
}
