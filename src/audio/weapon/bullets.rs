/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Bullets on their way and where they end: the crack of one going by
//! (`BulletPassed`), the sound of what one strikes (`BulletImpact`), and
//! a spent case coming down on the ground.
//!
//! A crack is heard where the bullet was nearest the listener, as it is
//! there. The shot that sent it is late by its own distance
//! ([`super::shot`]), so a bullet that outran its sound is heard first.

use bevy::{platform::collections::HashMap, prelude::*};

use avian3d::prelude::LinearVelocity;

use crate::{
    audio::{
        engine::{Ear, amp},
        vehicle::{cabin::Cabs, carried},
    },
    player::Player,
    weapon::{
        ballistics::{
            cases::SpentCase,
            world::{BulletImpact, BulletPassed},
        },
        effects::impact::went_in,
        fire::CaseEjected,
    },
    world::{
        terrain::{Surface, ground::GroundMap},
        water::Water,
    },
};

use super::{
    WeaponAudio, Whereabouts,
    book::{Ask, Book, Group},
    data::{MixTuning, Use},
    shot::through_hz,
};

/// A case falling at least this fast, metres a second, can land.
const FALLING: f32 = 0.4;

/// The sound of a bullet that passed `near` metres from the ear at
/// `speed`: the crack of one faster than sound, close or further off,
/// or the passing of a slow one.
pub fn pass(tuning: &WeaponAudio, speed: f32, near: f32) -> &Use {
    let common = &tuning.common;
    if speed <= tuning.mix.sound_ms {
        &common.subsonic
    } else if near < tuning.mix.crack.close_m {
        &common.crack_close
    } else {
        &common.crack_far
    }
}

/// How loud a strike of this energy is, as an amplitude.
pub fn strike_gain(mix: &MixTuning, energy: f32) -> f32 {
    let (low, high) = mix.impact.energy_j;
    let t = ((energy.max(1.0).ln() - low.ln()) / (high.ln() - low.ln()).max(1e-3)).clamp(0.0, 1.0);
    let (quiet, loud) = mix.impact.gain_db;
    amp(quiet + (loud - quiet) * t)
}

/// Whether a case that fell at `before` (its speed upward, m/s) a frame
/// ago and now moves at `now` has met the ground: gravity only speeds a
/// fall up, so a fall that has lost half its speed was stopped.
pub fn landed(before: f32, now: f32) -> bool {
    before < -FALLING && now > 0.5 * before
}

/// The sound of a case on this ground; none in water.
pub fn case_on(tuning: &WeaponAudio, surface: Surface) -> Option<&Use> {
    match surface {
        Surface::Tarmac | Surface::Gravel => Some(&tuning.common.case_hard),
        Surface::Grass | Surface::Mud | Surface::Sand | Surface::Snow => {
            Some(&tuning.common.case_soft)
        }
        Surface::Water => None,
    }
}

/// A sound of a place in the world, as the listener has it: late by its
/// distance, through the cabs, and not at all beyond `reach`.
pub(super) fn placed(
    tuning: &WeaponAudio,
    cabs: &Cabs,
    ear: Vec3,
    (used, group): (&Use, Group),
    at: Vec3,
    (reference, reach): (f32, f32),
) -> Option<Ask> {
    let distance = at.distance(ear);
    let carried = carried(reach, distance);
    if carried <= 0.0 {
        return None;
    }
    let through = cabs.heard(at);
    let variation = match group {
        Group::Hand | Group::Case | Group::Tick => tuning.mix.hand_variation,
        _ => tuning.mix.variation,
    };
    Some(Ask {
        sound: tuning.sound(&used.sound)?,
        group,
        weapon: None,
        at: Some(at),
        reference,
        gain: carried * through.heard.gain * amp(used.gain_db),
        cutoff_hz: through_hz(&tuning.mix, &through),
        delay: distance / tuning.mix.sound_ms,
        distance,
        variation,
    })
}

/// The cracks of the bullets that went by the player.
pub(super) fn passes(
    time: Res<Time>,
    tuning: Res<WeaponAudio>,
    ear: Res<Ear>,
    cabs: Cabs,
    mut passed: MessageReader<BulletPassed>,
    players: Query<(), With<Player>>,
    mut book: ResMut<Book>,
) {
    let now = time.elapsed_secs();
    for pass_by in passed.read() {
        let Some(ear) = ear.0.filter(|_| players.contains(pass_by.near)) else {
            continue;
        };
        let used = pass(&tuning, pass_by.speed, pass_by.distance);
        let crack = &tuning.mix.crack;
        // A crack is told only of bullets a few metres off: it has no
        // reach of its own to end at.
        let reach = (crack.reference_m, f32::MAX);
        if let Some(ask) = placed(
            &tuning,
            &cabs,
            ear,
            (used, Group::Crack),
            pass_by.point,
            reach,
        ) {
            book.ask(now, ask);
        }
    }
}

/// The strikes of this frame, each by what was struck.
pub(super) fn strikes(
    time: Res<Time>,
    tuning: Res<WeaponAudio>,
    ear: Res<Ear>,
    cabs: Cabs,
    water: Option<Res<Water>>,
    mut impacts: MessageReader<BulletImpact>,
    mut book: ResMut<Book>,
) {
    let now = time.elapsed_secs();
    let Some(ear) = ear.0 else {
        impacts.clear();
        return;
    };
    let mix = &tuning.mix;
    let reach = (mix.impact.reference_m, mix.impact.reach_m);
    for impact in impacts.read() {
        // Under water the bed is not heard: the surface is, where the
        // bullet went in.
        let wet = water
            .as_ref()
            .and_then(|water| water.at(impact.point.xz()))
            .and_then(|at| {
                went_in(
                    impact.point,
                    impact.way.normalize_or(Vec3::NEG_Y),
                    at.surface,
                )
            });
        let (used, at) = match wet {
            Some(at) => (Some(&tuning.common.water), at),
            None => (tuning.common.impacts.get(&impact.surface), impact.point),
        };
        let gain = strike_gain(mix, impact.energy);
        if let Some(used) = used
            && let Some(mut ask) = placed(&tuning, &cabs, ear, (used, Group::Impact), at, reach)
        {
            ask.gain *= gain;
            book.ask(now, ask);
        }
        if impact.ricochet
            && wet.is_none()
            && let Some(mut ask) = placed(
                &tuning,
                &cabs,
                ear,
                (&tuning.common.ricochet, Group::Impact),
                at,
                reach,
            )
        {
            ask.gain *= gain;
            book.ask(now, ask);
        }
    }
}

/// What is remembered of a case in the air: which throw of it, how fast
/// it was falling a frame ago, and whether it has been heard to land.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Falling {
    thrown: u32,
    rising: f32,
    heard: bool,
}

type Case<'a> = (
    Entity,
    &'a SpentCase,
    &'a LinearVelocity,
    &'a GlobalTransform,
);

/// A spent case is heard once, when it first meets the ground, by what
/// the ground is there. A round thrown out live is not a body: it is
/// heard under the port a moment after it leaves.
#[allow(clippy::too_many_arguments)]
pub(super) fn cases(
    time: Res<Time>,
    tuning: Res<WeaponAudio>,
    ear: Res<Ear>,
    cabs: Cabs,
    map: Option<Res<GroundMap>>,
    whereabouts: Whereabouts,
    mut ejected: MessageReader<CaseEjected>,
    spent: Query<Case>,
    mut book: ResMut<Book>,
    mut falling: Local<HashMap<Entity, Falling>>,
) {
    let now = time.elapsed_secs();
    let mix = &tuning.mix;
    let reach = (mix.cases.reference_m, mix.cases.reach_m);
    let on = |at: Vec3| {
        let surface = map
            .as_ref()
            .map_or(Surface::Grass, |map| map.surface_at(at.x, at.z));
        case_on(&tuning, surface)
    };
    for case in ejected.read().filter(|case| case.live) {
        let at = case.port.or_else(|| whereabouts.of(case.weapon));
        if let Some(((ear, at), used)) = ear.0.zip(at).zip(at.and_then(on))
            && let Some(mut ask) = placed(&tuning, &cabs, ear, (used, Group::Case), at, reach)
        {
            ask.delay += mix.cases.fall_s;
            book.ask(now, ask);
        }
    }
    if falling.len() > spent.iter().len() {
        falling.retain(|entity, _| spent.contains(*entity));
    }
    for (entity, case, velocity, place) in &spent {
        let known = falling.entry(entity).or_default();
        if known.thrown != case.thrown() {
            *known = Falling {
                thrown: case.thrown(),
                rising: velocity.0.y,
                heard: false,
            };
            continue;
        }
        let before = std::mem::replace(&mut known.rising, velocity.0.y);
        if known.heard || !landed(before, velocity.0.y) {
            continue;
        }
        known.heard = true;
        let at = place.translation();
        if let Some((ear, used)) = ear.0.zip(on(at))
            && let Some(ask) = placed(&tuning, &cabs, ear, (used, Group::Case), at, reach)
        {
            book.ask(now, ask);
        }
    }
}
