/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Loading and unloading magazines by hand (handoff W4). The rules and
//! the job are the inventory's (`inventory::ammo`); here the player's
//! job is begun, carried on with the clock and stopped: by walking off,
//! by another job, by whoever asked (the Gear screen, as it closes).
//! What went in stays in.

use bevy::prelude::*;

use super::{Locomotion, LocomotionState, Player, vitals::using::UseSaid};
use crate::{
    inventory::{
        Definitions, Items,
        ammo::{Job, Moved, Work},
        instance::Holder,
        storage::{Ground, View},
        world::Rules,
    },
    weapon::{RoundLoaded, RoundUnloaded},
};

/// Asks for rounds to be loaded or unloaded, or (with nothing) for the
/// job under way to stop.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandleRounds(pub Option<Work>);

/// The job the player's hands are at, if any.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Handling(pub Option<Job>);

/// Faster than this over the ground, metres a second, the hands are not
/// at a magazine any more.
const STILL: f32 = 0.6;

type Handler<'a> = (
    &'a Holder,
    &'a Ground,
    &'a Locomotion,
    &'a LocomotionState,
    &'a mut Handling,
);

/// Begins, carries on and stops the loading and unloading of rounds.
#[allow(clippy::too_many_arguments)]
pub(super) fn handle(
    time: Res<Time>,
    rules: Res<Rules>,
    defs: Res<Definitions>,
    mut items: ResMut<Items>,
    mut asked: MessageReader<HandleRounds>,
    mut said: MessageWriter<UseSaid>,
    mut told: (MessageWriter<RoundLoaded>, MessageWriter<RoundUnloaded>),
    mut player: Single<Handler, With<Player>>,
) {
    let (holder, ground, locomotion, state, handling) = &mut *player;
    let holder = **holder;
    let moving = locomotion.sprinting || state.speed > STILL;
    for HandleRounds(work) in asked.read().copied() {
        let Some(work) = work else {
            if handling.0.take().is_some() {
                said.write(UseSaid {
                    text: "Stopped".to_owned(),
                    refused: false,
                });
            }
            continue;
        };
        let view = View {
            items: &items,
            defs: &defs,
            ground,
            holder,
        };
        // Another job takes the place of the one under way.
        let begun = if moving {
            Err("Not while moving")
        } else {
            Job::start(&view, work).map_err(|reject| reject.text())
        };
        match begun {
            Ok(job) => handling.0 = Some(job),
            Err(why) => {
                said.write(UseSaid {
                    text: why.to_owned(),
                    refused: true,
                });
            }
        }
    }
    let Some(mut job) = handling.0 else {
        return;
    };
    if moving {
        handling.0 = None;
        said.write(UseSaid {
            text: format!("Stopped at {} of {}", job.moved, job.total),
            refused: false,
        });
        return;
    }
    // Nothing is marked changed in the frames no round moves.
    let (moved, going) = job.step(
        time.delta_secs(),
        items.bypass_change_detection(),
        &defs,
        ground,
        holder,
        rules.timing(),
    );
    if !moved.is_empty() {
        items.set_changed();
    }
    for round in moved {
        match round {
            Moved::Loaded { magazine, load } => {
                told.0.write(RoundLoaded { magazine, load });
            }
            Moved::Unloaded { magazine, load } => {
                told.1.write(RoundUnloaded { magazine, load });
            }
        }
    }
    handling.0 = going.then_some(job);
    if !going {
        let what = match job.work {
            Work::Load { .. } => "loaded",
            Work::Unload { .. } => "unloaded",
        };
        said.write(UseSaid {
            text: format!("{} {what}", job.moved),
            refused: false,
        });
    }
}
