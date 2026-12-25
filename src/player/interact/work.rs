/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Work on a vehicle's parts, as the player does it (handoff V6): the
//! interact key starts a job (`begin`), and it goes on here a frame at a
//! time until it is done or given up. What the job is and what it does
//! is the vehicle's (`vehicle::parts::work`); here is who does it: the
//! player stands still for it, takes no hurt, and presses the key again
//! to stop. Pouring goes on only while the key is held.

use bevy::prelude::*;

use super::{Interact, refuse};
use crate::{
    character::health::Health,
    input::Actions,
    player::Player,
    vehicle::{
        Definitions, Vehicle,
        parts::{
            Job, PartWorkEnded, PartWorkStarted, PourStarted, PourStopped, SiphonStarted,
            SiphonStopped, Step,
            work::{Pace, work},
        },
        wear::{RepairEnded, RepairStarted},
    },
};

/// A job the player is doing.
#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub vehicle: Entity,
    pub job: Job,
    /// When it began, on the game's clock.
    started: f32,
    /// Where the player stood and how whole they were then.
    at: Vec3,
    health: f32,
    pace: Pace,
    /// The most the player may move, metres.
    slack: f32,
    /// How far it has got.
    pub step: Step,
}

fn told_start(world: &mut World, vehicle: Entity, job: Job) {
    match job {
        Job::Pour(_) | Job::Drain => {
            world.write_message(PourStarted { vehicle, job });
        }
        Job::Siphon(tank) => {
            world.write_message(SiphonStarted { vehicle, tank });
        }
        Job::RepairEngine | Job::PatchTyre(_) => {
            world.write_message(RepairStarted { vehicle, job });
        }
        _ => {
            world.write_message(PartWorkStarted { vehicle, job });
        }
    }
}

fn told_end(world: &mut World, vehicle: Entity, job: Job, done: bool) {
    match job {
        Job::Pour(_) | Job::Drain => {
            world.write_message(PourStopped { vehicle, job });
        }
        Job::Siphon(tank) => {
            world.write_message(SiphonStopped { vehicle, tank });
        }
        Job::RepairEngine | Job::PatchTyre(_) => {
            world.write_message(RepairEnded { vehicle, job, done });
        }
        _ => {
            world.write_message(PartWorkEnded { vehicle, job, done });
        }
    }
}

/// Starts a job on a vehicle.
pub fn begin(world: &mut World, who: Entity, vehicle: Entity, job: Job) -> Result<(), String> {
    let none = String::new;
    let now = world.resource::<Time>().elapsed_secs();
    let def = world.get::<Vehicle>(vehicle).ok_or_else(none)?.def;
    let def = world.resource::<Definitions>().get(def);
    let fittings = def.fittings.as_ref().ok_or_else(none)?;
    let (pace, slack) = (job.pace(def), fittings.work_slack);
    let at = world.get::<Transform>(who).ok_or_else(none)?.translation;
    let health = world.get::<Health>(who).map_or(0.0, Health::total);
    let mut interact = world.get_mut::<Interact>(who).ok_or_else(none)?;
    interact.work = Some(Work {
        vehicle,
        job,
        started: now,
        at,
        health,
        pace,
        slack,
        step: Step::default(),
    });
    interact.refused = None;
    told_start(world, vehicle, job);
    Ok(())
}

/// Carries the player's job on: a step of it, or its end.
pub(in crate::player) fn carry_on(world: &mut World) {
    let mut players = world.query_filtered::<(Entity, &Interact, &Transform), With<Player>>();
    let Some((who, job, at)) = players
        .iter(world)
        .find_map(|(who, interact, at)| Some((who, interact.work.clone()?, at.translation)))
    else {
        return;
    };
    let now = world.resource::<Time>().elapsed_secs();
    let dt = world.resource::<Time>().delta_secs();
    let actions = world.resource::<Actions>();
    let (pressed, held) = (actions.interact, actions.interact_held);
    let health = world.get::<Health>(who).map_or(0.0, Health::total);
    // Given up: moved off, hurt, the key pressed again, or let go.
    let again = pressed && now > job.started;
    let stopped = at.distance(job.at) > job.slack
        || health < job.health
        || match job.pace {
            Pace::Held => !held,
            Pace::Timed(_) | Pace::Runs => again,
        };
    let done = if stopped {
        Some(false)
    } else {
        match work(world, job.vehicle, who, job.job, now - job.started, dt) {
            Ok(step) => {
                let done = step.done;
                if let Some(mut interact) = world.get_mut::<Interact>(who)
                    && let Some(work) = interact.work.as_mut()
                {
                    work.step = step;
                }
                done.then_some(true)
            }
            Err(why) => {
                refuse(world, who, why);
                Some(false)
            }
        }
    };
    if let Some(done) = done {
        if let Some(mut interact) = world.get_mut::<Interact>(who) {
            interact.work = None;
        }
        told_end(world, job.vehicle, job.job, done);
    }
}
