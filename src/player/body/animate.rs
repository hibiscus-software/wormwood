/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tells the body's animation what the player is doing: the one place
//! where the controller's state becomes an
//! [`AnimationDrive`](crate::character::animation::AnimationDrive).

use avian3d::prelude::*;
use bevy::prelude::*;

use super::PlayerBody;
use crate::{
    character::animation::{
        AnimationDrive, ClipSet, DrivePosture, Landing, LegPose, SitPose, Turning,
    },
    player::{CharacterState, Facing, Locomotion, Movement, Player, Posture, Stance, seat::Seated},
    vehicle::{Definitions, Vehicle, definition::access::LegDef},
};

/// Below this speed, m/s, a standing body that turns shuffles its feet
/// round.
const TURN_ON_THE_SPOT_BELOW: f32 = 0.3;
/// A turn of the view smaller than this in a frame is no turn, radians.
const STILL: f32 = 1e-4;
/// How long a turn left half done takes to finish, seconds for the whole
/// clip.
const TURN_FINISH_S: f32 = 0.7;

/// How long the legs take to settle into a seat's own pose, seconds.
const SIT_FIT_S: f32 = 0.3;

fn leg(def: &LegDef) -> LegPose {
    LegPose {
        lift: def.lift.to_radians(),
        out: def.out.to_radians(),
        bend: def.bend.to_radians(),
        foot: def.foot.to_radians(),
    }
}

/// Fits the sitting body's legs to the seat it is in (the seat's `pose`
/// in the vehicle's data).
pub(super) fn fit_seat(
    time: Res<Time>,
    defs: Res<Definitions>,
    vehicles: Query<&Vehicle>,
    player: Single<Option<&Seated>, With<Player>>,
    mut pose: Single<&mut SitPose, With<PlayerBody>>,
) {
    let seat = player.filter(|seated| seated.sitting()).and_then(|seated| {
        let def = defs.get(vehicles.get(seated.vehicle).ok()?.def);
        def.seats.get(seated.seat).map(|seat| seat.pose)
    });
    let step = time.delta_secs() / SIT_FIT_S;
    let mut next = **pose;
    match seat {
        Some(seat) => {
            // Changing seat, the legs go to the new one's as they are.
            (next.left, next.right) = (leg(&seat.left), leg(&seat.right));
            next.amount = (next.amount + step).min(1.0);
        }
        None => next.amount = (next.amount - step).max(0.0),
    }
    if **pose != next {
        **pose = next;
    }
}

/// What is carried from frame to frame.
#[derive(Default)]
pub(super) struct Seen {
    yaw: Option<f32>,
    jumped_at: f32,
    landed_at: f32,
    turning: Option<Turning>,
}

type Moving<'a> = (
    &'a LinearVelocity,
    &'a CharacterState,
    &'a Stance,
    &'a Posture,
    &'a Facing,
    &'a Locomotion,
    Option<&'a Seated>,
);

pub(super) fn animate(
    time: Res<Time>,
    set: Res<ClipSet>,
    movement: Res<Movement>,
    player: Single<Moving, With<Player>>,
    mut drive: Single<&mut AnimationDrive, With<PlayerBody>>,
    mut seen: Local<Seen>,
) {
    let (velocity, state, stance, posture, facing, locomotion, seated) = *player;
    if seated.is_some_and(Seated::sitting) {
        // Carried by a vehicle: the body sits, whatever it was doing.
        drive.velocity = Vec2::ZERO;
        drive.grounded = true;
        drive.posture = DrivePosture::Seated;
        drive.turning = None;
        *seen = Seen {
            jumped_at: seen.jumped_at,
            landed_at: seen.landed_at,
            ..default()
        };
        return;
    }
    // Into the body's own space: it faces +Z with its left along +X.
    let own = facing.rotation().inverse() * velocity.0;
    drive.velocity = Vec2::new(own.x, own.z);
    drive.stance = stance.height;
    drive.grounded = state.grounded;
    drive.posture = match *posture {
        Posture::Upright => DrivePosture::Upright,
        Posture::ToProne {
            progress,
            from_crouch,
        } => DrivePosture::ToProne {
            progress,
            from_crouch,
        },
        Posture::Prone => DrivePosture::Prone,
        Posture::FromProne {
            progress,
            to_crouch,
            ..
        } => DrivePosture::FromProne {
            progress,
            to_crouch,
        },
        Posture::Airborne => DrivePosture::Airborne,
    };

    if state.jumped_at > seen.jumped_at {
        seen.jumped_at = state.jumped_at;
        drive.jumped = true;
    }
    if let Some(landed) = locomotion
        .landed
        .filter(|landed| landed.at > seen.landed_at)
    {
        seen.landed_at = landed.at;
        drive.landing = Some(Landing {
            heavy: landed.heavy,
            strength: landed.strength(&movement.air),
        });
    }

    // Standing still and turning with the view, the feet step round: the
    // turn clip is played as far as the body has turned.
    let turned = seen.yaw.map_or(0.0, |yaw| shortest(yaw, facing.yaw));
    seen.yaw = Some(facing.yaw);
    let on_the_spot =
        *posture == Posture::Upright && drive.velocity.length() < TURN_ON_THE_SPOT_BELOW;
    seen.turning = if !on_the_spot {
        None
    } else {
        let whole = set.info(set.turn_left).turn.abs();
        let finishing = time.delta_secs() / TURN_FINISH_S;
        match seen.turning {
            None if turned.abs() > STILL => Some(Turning {
                left: turned > 0.0,
                progress: turned.abs() / whole,
            }),
            None => None,
            Some(turning) => {
                // Turning back the other way undoes the step being taken.
                let with = if turning.left { turned } else { -turned };
                let progress = turning.progress
                    + if with.abs() > STILL {
                        with / whole
                    } else {
                        finishing
                    };
                if progress >= 1.0 {
                    (with > STILL).then_some(Turning {
                        progress: progress - 1.0,
                        ..turning
                    })
                } else if progress <= 0.0 {
                    None
                } else {
                    Some(Turning {
                        progress,
                        ..turning
                    })
                }
            }
        }
    };
    drive.turning = seen.turning;
}

/// The shortest way round from one yaw to another, radians.
fn shortest(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}
