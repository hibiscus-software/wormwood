/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The shot (`ShotFired`): which of its sounds are heard from where,
//! how loud, and how late.
//!
//! Near, a shot is its close sound, the bolt's and a tail; the tail is
//! the open field's or the forest's by the trees round the shooter. Far
//! off those give way, with equal power, to the far shot and then to the
//! very far one. A suppressor has its own of each. Everything is late by
//! its distance over the speed of sound, but for one's own shot.
//!
//! A run of automatic fire is told apart from single shots by the time
//! between them. Its shots are spaced as the weapon fires, not as the
//! frames happen to fall, and from its fourth shot a wash lies under it.

use std::{collections::HashMap, f32::consts::FRAC_PI_2};

use bevy::prelude::*;

use crate::{
    audio::{
        engine::{Ear, amp},
        vehicle::{
            cabin::{Cabs, OPEN_HZ, Through},
            carried,
            engine::smoothstep,
        },
        weather::foliage::Trees,
    },
    inventory::{Definitions, Items, instance::ItemId},
    weapon::{
        action::Malfunction,
        effects::{
            EffectsTuning,
            muzzle::{Flash, flash_of},
        },
        faults::WeaponStopped,
        fire::ShotFired,
    },
};

use super::{
    WeaponAudio,
    book::{Ask, Book, Group},
    data::{MixTuning, Use, WeaponSounds},
};

/// A layer quieter than this share is not asked for.
const LEAST: f32 = 0.02;
/// Seconds a count of the trees round a shooter is good for.
const COUNT_FOR: f32 = 1.0;
/// Seconds after its last shot that a weapon is forgotten: longer than
/// any rest a first round waits for.
const FORGET_AFTER: f32 = 300.0;

/// One of a shot's sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Close,
    /// The bolt.
    Action,
    OpenTail,
    WoodedTail,
    Mid,
    Far,
}

impl Part {
    fn group(self) -> Group {
        match self {
            Part::Close | Part::Mid | Part::Far => Group::Shot,
            Part::Action => Group::Action,
            Part::OpenTail | Part::WoodedTail => Group::Tail,
        }
    }
}

/// The shares of the close set, the far shot and the very far one at a
/// distance: equal power between two neighbours, and all of it gone by
/// the end of the shot's reach.
pub fn bands(mix: &MixTuning, suppressed: bool, distance: f32) -> [f32; 3] {
    let across = |from: f32, to: f32| {
        let t = ((distance - from) / (to - from).max(1e-3)).clamp(0.0, 1.0) * FRAC_PI_2;
        (t.cos(), t.sin())
    };
    let (reach, shares) = if suppressed {
        let (close, far) = across(mix.close_m, mix.mid_m);
        (mix.suppressed_far_m, [close, far, 0.0])
    } else if distance < mix.mid_m {
        let (close, mid) = across(mix.close_m, mix.mid_m);
        (mix.far_m, [close, mid, 0.0])
    } else {
        let (mid, far) = across(mix.mid_m, mix.far_layer_m);
        (mix.far_m, [0.0, mid, far])
    };
    shares.map(|share| share * carried(reach, distance))
}

/// How wooded a place is, 0 (open) to 1, by the trees counted round it.
pub fn wooded(mix: &MixTuning, trees: usize) -> f32 {
    smoothstep(mix.trunks.0, mix.trunks.1, trees as f32)
}

/// What a sound's distance takes off it: nothing out to its reference,
/// the inverse of the distance beyond. (The voice's spatial node does
/// this; here it is for the figures.)
#[cfg(test)]
pub fn inverse(reference: f32, distance: f32) -> f32 {
    reference / distance.max(reference).max(1e-3)
}

/// The sounds of one shot and the share of each: `first` is a
/// suppressor's first round after its rest, `wooded` 0 to 1.
pub fn layers<'a>(
    sounds: &'a WeaponSounds,
    mix: &MixTuning,
    (suppressed, first): (bool, bool),
    wooded: f32,
    distance: f32,
) -> Vec<(Part, &'a Use, f32)> {
    let [close, mid, far] = bands(mix, suppressed, distance);
    let all = if suppressed {
        let quiet = &sounds.suppressed;
        let shot = if first { &quiet.first } else { &quiet.close };
        vec![
            (Part::Close, shot, close),
            (Part::Action, &quiet.action, close),
            (Part::OpenTail, &quiet.tail, close),
            (Part::Mid, &quiet.far, mid),
        ]
    } else {
        let open = &sounds.shot;
        let among = wooded.clamp(0.0, 1.0) * FRAC_PI_2;
        vec![
            (Part::Close, &open.close, close),
            (Part::Action, &open.action, close),
            (Part::OpenTail, &open.open_tail, close * among.cos()),
            (Part::WoodedTail, &open.wooded_tail, close * among.sin()),
            (Part::Mid, &open.mid, mid),
            (Part::Far, &open.far, far),
        ]
    };
    all.into_iter()
        .filter(|(_, _, share)| *share >= LEAST)
        .collect()
}

/// How late a shot is heard at a distance; one's own is heard at once.
pub fn late(mix: &MixTuning, distance: f32) -> f32 {
    if distance < mix.own_m {
        0.0
    } else {
        distance / mix.sound_ms
    }
}

/// The low-pass of a sound heard through the cabs, duller still if it
/// was made in the shut cab the listener sits in.
pub fn through_hz(mix: &MixTuning, through: &Through) -> f32 {
    let shared = through.shared.clamp(0.0, 1.0);
    through
        .heard
        .cutoff_hz
        .min(OPEN_HZ * (mix.in_cab_hz / OPEN_HZ).powf(shared))
}

/// A shot as it is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub weapon: Option<ItemId>,
    pub muzzle: Vec3,
    pub ear: Vec3,
    pub suppressed: bool,
    /// A suppressor's first round after its rest.
    pub first: bool,
    pub wooded: f32,
    pub through: Through,
    /// Seconds it is put back by to keep a run's shots evenly spaced.
    pub held_back: f32,
    /// The bolt stopped short: it has no sound of its own in this shot.
    pub no_action: bool,
}

/// What a shot asks to be played.
pub fn asks(tuning: &WeaponAudio, sounds: &WeaponSounds, shot: &Heard) -> Vec<Ask> {
    let mix = &tuning.mix;
    let distance = shot.muzzle.distance(shot.ear);
    let delay = shot.held_back + late(mix, distance);
    layers(
        sounds,
        mix,
        (shot.suppressed, shot.first),
        shot.wooded,
        distance,
    )
    .into_iter()
    .filter(|(part, ..)| !(shot.no_action && *part == Part::Action))
    .filter_map(|(part, used, share)| {
        Some(Ask {
            sound: tuning.sound(&used.sound)?,
            group: part.group(),
            weapon: shot.weapon,
            at: Some(shot.muzzle),
            reference: mix.reference_m,
            gain: share * shot.through.heard.gain * amp(used.gain_db),
            cutoff_hz: through_hz(mix, &shot.through),
            delay,
            distance,
            variation: mix.variation,
        })
    })
    .collect()
}

/// What a weapon's shots have been, for the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    /// When its last shot was heard at the muzzle.
    pub last: f32,
    /// Shots in the run that one was of.
    pub count: u32,
    /// When the run became long enough for the wash.
    pub long_since: Option<f32>,
    pub muzzle: Vec3,
    pub suppressed: bool,
    /// The trees round the shooter as last counted, and when.
    wooded: Option<(f32, f32)>,
}

impl Run {
    /// Counts a shot that arrives at `now` from a weapon whose shots are
    /// `interval` apart: when it is heard at the muzzle, and its number
    /// in its run. The shots of a run are told a frame or a step late
    /// and unevenly; each is put where the weapon's own interval has it
    /// after the one before, and never before `now`.
    pub fn shot(
        run: Option<Run>,
        now: f32,
        interval: f32,
        mix: &MixTuning,
        muzzle: Vec3,
        suppressed: bool,
    ) -> Run {
        let within = mix.run_gap_s.max(1.6 * interval);
        let (last, count) = match run {
            Some(run) if now - run.last <= within => {
                ((run.last + interval).max(now), run.count + 1)
            }
            _ => (now, 1),
        };
        let long_since = match run {
            Some(run) if count > 1 => run.long_since,
            _ => None,
        }
        .or((count >= mix.overlay_after).then_some(last));
        Run {
            last,
            count,
            long_since,
            muzzle,
            suppressed,
            wooded: run.and_then(|run| run.wooded),
        }
    }

    /// Whether the wash lies under the run, for a listener who hears it
    /// `delay` late.
    pub fn washes(&self, now: f32, delay: f32, mix: &MixTuning) -> bool {
        let heard = now - delay;
        self.long_since.is_some_and(|since| heard >= since)
            && heard - self.last <= mix.overlay_hold_s
    }
}

/// The shots of every weapon that has fired of late.
#[derive(Resource, Default, Debug)]
pub struct Runs(pub HashMap<ItemId, Run>);

impl Runs {
    /// Seconds since a weapon's last shot; nothing if it has not fired.
    pub fn since(&self, weapon: ItemId, now: f32) -> Option<f32> {
        self.0.get(&weapon).map(|run| now - run.last)
    }
}

/// The stoppages that stop the bolt short: the shot before has no bolt
/// in it.
pub fn crunches(kind: Malfunction) -> bool {
    matches!(
        kind,
        Malfunction::Stovepipe | Malfunction::FailureToFeed | Malfunction::DoubleFeed
    )
}

/// The sounds of a weapon, by the item it is.
pub fn sounds_of<'a>(
    tuning: &'a WeaponAudio,
    items: &Items,
    defs: &Definitions,
    weapon: ItemId,
) -> Option<&'a WeaponSounds> {
    let def = defs.get(items.get(weapon)?.def);
    tuning.weapons.get(def.id.as_str())
}

/// Asks for the sounds of the shots of this frame.
#[allow(clippy::too_many_arguments)]
pub(super) fn shots(
    time: Res<Time>,
    tuning: Res<WeaponAudio>,
    effects: Option<Res<EffectsTuning>>,
    ear: Res<Ear>,
    (items, defs): (Res<Items>, Res<Definitions>),
    (mut fired, mut stopped): (MessageReader<ShotFired>, MessageReader<WeaponStopped>),
    (trees, cabs): (Trees, Cabs),
    mut runs: ResMut<Runs>,
    mut book: ResMut<Book>,
) {
    let now = time.elapsed_secs();
    let short: Vec<ItemId> = stopped
        .read()
        .filter(|stopped| !stopped.again && crunches(stopped.kind))
        .map(|stopped| stopped.weapon)
        .collect();
    let fired: Vec<ShotFired> = fired.read().copied().collect();
    if fired.is_empty() {
        return;
    }
    let mix = &tuning.mix;
    let rest_s = effects.map_or(30.0, |effects| effects.flash.suppressed.rest_s);
    for (index, shot) in fired.iter().enumerate() {
        let Some(sounds) = sounds_of(&tuning, &items, &defs, shot.weapon) else {
            continue;
        };
        let interval = items
            .get(shot.weapon)
            .and_then(|item| defs.get(item.def).weapon.as_ref())
            .and_then(|weapon| weapon.action.as_ref())
            .map_or(0.0, |action| 60.0 / action.rate_rpm.max(1.0));
        let before = runs.0.get(&shot.weapon).copied();
        let since = before.map(|run| now - run.last);
        let first = flash_of(shot.suppressed, since, rest_s) == Flash::Faint;
        let mut run = Run::shot(before, now, interval, mix, shot.muzzle, shot.suppressed);
        let among = match run.wooded {
            Some((counted, among)) if now - counted < COUNT_FOR => among,
            _ => {
                let among = wooded(mix, trees.within(shot.muzzle.xz(), mix.trunks_m));
                run.wooded = Some((now, among));
                among
            }
        };
        runs.0.insert(shot.weapon, run);
        let Some(ear) = ear.0 else {
            continue;
        };
        // The bolt that stopped short was that of the weapon's last
        // shot of the frame.
        let last_of_weapon = !fired[index + 1..]
            .iter()
            .any(|later| later.weapon == shot.weapon);
        let heard = Heard {
            weapon: Some(shot.weapon),
            muzzle: shot.muzzle,
            ear,
            suppressed: shot.suppressed,
            first,
            wooded: among,
            through: cabs.heard(shot.muzzle),
            held_back: run.last - now,
            no_action: last_of_weapon && short.contains(&shot.weapon),
        };
        for ask in asks(&tuning, sounds, &heard) {
            book.ask(now, ask);
        }
    }
}

/// Holds the wash under every long run that is heard, and forgets the
/// weapons that have long been silent.
pub(super) fn washes(
    time: Res<Time>,
    tuning: Res<WeaponAudio>,
    ear: Res<Ear>,
    (items, defs): (Res<Items>, Res<Definitions>),
    cabs: Cabs,
    mut runs: ResMut<Runs>,
    mut book: ResMut<Book>,
) {
    if runs.0.is_empty() {
        return;
    }
    let now = time.elapsed_secs();
    if runs.0.values().any(|run| now - run.last > FORGET_AFTER) {
        runs.0.retain(|_, run| now - run.last <= FORGET_AFTER);
    }
    let (Some(ear), mix) = (ear.0, &tuning.mix) else {
        return;
    };
    for (weapon, run) in &runs.0 {
        // The wash is the open shot's: a suppressed run has none.
        if run.suppressed || run.long_since.is_none() {
            continue;
        }
        let distance = run.muzzle.distance(ear);
        let delay = late(mix, distance);
        if !run.washes(now, delay, mix) {
            continue;
        }
        let Some(sounds) = sounds_of(&tuning, &items, &defs, *weapon) else {
            continue;
        };
        let [close, ..] = bands(mix, false, distance);
        let used = &sounds.shot.overlay;
        let Some(sound) = tuning.sound(&used.sound).filter(|_| close >= LEAST) else {
            continue;
        };
        let through = cabs.heard(run.muzzle);
        book.hold(
            *weapon,
            Ask {
                sound,
                group: Group::Overlay,
                weapon: Some(*weapon),
                at: Some(run.muzzle),
                reference: mix.reference_m,
                gain: close * through.heard.gain * amp(used.gain_db),
                cutoff_hz: through_hz(mix, &through),
                delay: 0.0,
                distance,
                variation: mix.variation,
            },
        );
    }
}
