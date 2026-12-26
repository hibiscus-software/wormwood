/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Hot metal ticking as it cools. Nothing is told of a weapon's heat:
//! the barrel's temperature is read from what W6 keeps of each weapon
//! (`weapon::wear::Kept`). A weapon that is carried or lies in the world
//! ticks from where its handguard ends once its barrel is hot enough
//! and it has not been fired for a moment, more quietly as it cools,
//! and stops when it is cool. One in a pack is not heard.

use bevy::{platform::collections::HashMap, prelude::*};

use crate::{
    audio::engine::{Ear, amp, vary::chance},
    inventory::{Definitions, Items, instance::ItemId},
    weapon::wear::Kept,
};

use super::{
    WeaponAudio, Whereabouts,
    book::{Book, Group},
    bullets::placed,
    data::{Cue, HotTuning},
    shot::{Runs, sounds_of},
};

/// A weapon's ticking.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ticking {
    /// It has been hot enough and has not yet cooled.
    pub on: bool,
    /// When its next take may start.
    pub next: f32,
}

impl Ticking {
    /// Follows the barrel's temperature, and says how loud a take is to
    /// be played now, if one is: `since_shot` is the seconds since the
    /// weapon fired, `seconds` a take's length, `roll` 0 to 1 for the
    /// gap after it.
    pub fn step(
        &mut self,
        hot: &HotTuning,
        (barrel, since_shot): (f32, f32),
        now: f32,
        seconds: f32,
        roll: f32,
    ) -> Option<f32> {
        if barrel > hot.start_c {
            self.on = true;
        } else if barrel < hot.stop_c {
            self.on = false;
        }
        if !self.on || since_shot < hot.quiet_s || now < self.next {
            return None;
        }
        let gap = hot.gap_s.0 + (hot.gap_s.1 - hot.gap_s.0) * roll.clamp(0.0, 1.0);
        self.next = now + seconds + gap;
        let warmth = ((barrel - hot.stop_c) / (hot.full_c - hot.stop_c).max(1.0)).clamp(0.0, 1.0);
        Some(amp(hot.gain_db.0 + (hot.gain_db.1 - hot.gain_db.0) * warmth))
    }
}

/// What ticks, and the rolls of its gaps.
#[derive(Default)]
pub(super) struct Hot {
    weapons: HashMap<ItemId, Ticking>,
    rng: u64,
}

/// Plays the ticking of every hot weapon in earshot.
#[allow(clippy::too_many_arguments)]
pub(super) fn tick(
    time: Res<Time>,
    tuning: Res<WeaponAudio>,
    ear: Res<Ear>,
    (items, defs): (Res<Items>, Res<Definitions>),
    kept: Option<Res<Kept>>,
    runs: Res<Runs>,
    cabs: crate::audio::vehicle::cabin::Cabs,
    whereabouts: Whereabouts,
    mut book: ResMut<Book>,
    mut hot: Local<Hot>,
) {
    let Some(kept) = kept else {
        return;
    };
    let rules = &tuning.mix.hot;
    let warm = kept.hot(rules.stop_c);
    if warm.is_empty() {
        if !hot.weapons.is_empty() {
            hot.weapons.clear();
        }
        return;
    }
    let now = time.elapsed_secs();
    if hot.rng == 0 {
        hot.rng = 0x51ed_270b_a3c1_9f4d;
    }
    hot.weapons.retain(|weapon, _| warm.contains(weapon));
    for weapon in warm {
        let Some(barrel) = kept.get(weapon).map(|worn| worn.heat.barrel) else {
            continue;
        };
        let used = sounds_of(&tuning, &items, &defs, weapon)
            .and_then(|sounds| sounds.cues.get(&Cue::HotMetal));
        let Some(used) = used else {
            continue;
        };
        let since_shot = runs.since(weapon, now).unwrap_or(f32::MAX);
        let roll = chance(&mut hot.rng);
        let seconds = tuning.seconds(&used.sound);
        let ticking = hot.weapons.entry(weapon).or_default();
        let Some(gain) = ticking.step(rules, (barrel, since_shot), now, seconds, roll) else {
            continue;
        };
        // From where the handguard ends, for a weapon that is shown.
        let at = whereabouts
            .placed(weapon)
            .map(|(at, ahead)| at + ahead.unwrap_or(Vec3::ZERO) * rules.ahead_m);
        let (Some(at), Some(ear)) = (at, ear.0) else {
            continue;
        };
        let reach = (rules.reference_m, rules.reach_m);
        if let Some(mut ask) = placed(&tuning, &cabs, ear, (used, Group::Tick), at, reach) {
            ask.weapon = Some(weapon);
            ask.gain *= gain;
            // It is under the hand: not late.
            ask.delay = 0.0;
            book.ask(now, ask);
        }
    }
}
