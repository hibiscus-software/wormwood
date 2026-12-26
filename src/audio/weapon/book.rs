/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the weapons have asked to be played, and what of it is: no
//! bevy_seedling in here, so that it can be counted without a sound card.
//!
//! A sound is asked for with the seconds it is late by (its distance
//! over the speed of sound). When its moment comes the book gives the
//! order to play it: with a take other than the last one of that sound,
//! its pitch and gain varied, and only if there is room for it.
//!
//! - There are never more than `max_voices` alive. A sound that would
//!   be one too many takes the place of the least of those playing (a
//!   case before a tail, a tail before a strike, and so on up to the
//!   shot itself), or is not played if all of them matter more.
//! - A weapon has one tail: a new one takes over from the one before
//!   over `tail_takeover_s`.
//! - Strikes are at most `impact.most`, the nearest kept; cases at most
//!   `cases.most`; hot metal one a weapon and `hot.most` in all.
//! - A weapon's wash under a long burst is held while it is asked for
//!   each frame, and fades when it is not. One that had to give its
//!   voice up stays away for the rest of that burst.

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;

use crate::{
    audio::engine::{
        Sound, Variation,
        vary::{pick, varied},
    },
    inventory::instance::ItemId,
};

use super::data::MixTuning;

/// What a sound is, for what gives way to what. In rising order: the
/// first is the first to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Hot metal ticking.
    Tick,
    /// The wash under a long burst.
    Overlay,
    Case,
    /// What a hand does to a weapon or to its ammunition.
    Hand,
    Tail,
    Impact,
    /// The bolt's own sound in a shot.
    Action,
    Crack,
    /// The shot, close or far.
    Shot,
}

/// A sound asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ask {
    pub sound: Sound,
    pub group: Group,
    /// The weapon it is of, where it is of one.
    pub weapon: Option<ItemId>,
    /// Where it comes from; at the listener with none (a sound of the
    /// Gear screen).
    pub at: Option<Vec3>,
    /// Metres at which it is at its own level; it falls by the inverse
    /// of the distance beyond.
    pub reference: f32,
    /// Its amplitude, before the sound's own playback gain and before
    /// what its distance takes off.
    pub gain: f32,
    pub cutoff_hz: f32,
    /// Seconds from now that it is heard.
    pub delay: f32,
    /// Metres to the listener.
    pub distance: f32,
    pub variation: Variation,
}

/// A sound to be played now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    /// The voice's name in the book.
    pub key: u32,
    pub ask: Ask,
    pub take: usize,
    /// The take's speed, and the ask's amplitude as varied.
    pub pitch: f32,
    pub gain: f32,
    /// Seconds from now that it starts: under [`LOOKAHEAD`].
    pub lead: f32,
    /// Seconds it takes to come up (a tail taking over, the wash).
    pub fade_in: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Play(Play),
    /// A voice goes, over these seconds.
    Fade {
        key: u32,
        seconds: f32,
    },
}

/// A voice that is playing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alive {
    pub key: u32,
    pub sound: Sound,
    pub group: Group,
    pub weapon: Option<ItemId>,
    pub distance: f32,
    pub start: f32,
    pub end: f32,
    /// It has been told to go.
    fading: bool,
}

/// One line of what was played, for the Weapon tab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Logged {
    pub id: &'static str,
    pub take: usize,
    /// The amplitude asked, as varied, before the playback gain.
    pub gain: f32,
    pub delay: f32,
    pub distance: f32,
}

/// How many lines are kept.
pub const LOGGED: usize = 20;
/// A sound is ordered this long before its moment at the most, and
/// started at the moment itself by the audio thread's clock: a frame is
/// too coarse for eleven shots a second.
pub const LOOKAHEAD: f32 = 0.04;
/// Seconds a voice that gives its place up takes to go.
const STOLEN_FADE: f32 = 0.03;

/// What a sound has to play: how many takes, and its seconds.
pub type Library<'a> = &'a dyn Fn(Sound) -> (usize, f32);

#[derive(Resource, Debug)]
pub struct Book {
    /// The moment of each sound that waits, and the sound.
    waiting: Vec<(f32, Ask)>,
    alive: Vec<Alive>,
    /// The wash each weapon is asked for this frame.
    held: Vec<(ItemId, Ask)>,
    /// The weapons whose wash had to give its voice up: it does not
    /// come back until it has stopped being asked for.
    gave_up: Vec<ItemId>,
    last: HashMap<Sound, usize>,
    next_key: u32,
    rng: u64,
    pub log: VecDeque<Logged>,
    /// Sounds that found no room, since the start.
    pub dropped: u32,
}

impl Default for Book {
    fn default() -> Self {
        Self {
            waiting: Vec::new(),
            alive: Vec::new(),
            held: Vec::new(),
            gave_up: Vec::new(),
            last: HashMap::new(),
            next_key: 0,
            rng: 0x9e37_79b9_7f4a_7c15,
            log: VecDeque::new(),
            dropped: 0,
        }
    }
}

impl Book {
    /// Asks for a sound, `ask.delay` seconds from `now`.
    pub fn ask(&mut self, now: f32, ask: Ask) {
        if ask.gain > 0.0 {
            self.waiting.push((now + ask.delay.max(0.0), ask));
        }
    }

    /// Asks for a weapon's wash for this frame.
    pub fn hold(&mut self, weapon: ItemId, ask: Ask) {
        self.held.push((weapon, ask));
    }

    /// The voices alive now.
    pub fn alive(&self) -> &[Alive] {
        &self.alive
    }

    /// Sounds asked for whose moment has not come.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Forgets the voices that have ended, and gives the orders of this
    /// frame.
    pub fn step(&mut self, now: f32, mix: &MixTuning, library: Library) -> Vec<Order> {
        let mut orders = Vec::new();
        self.alive.retain(|voice| voice.end > now);

        // The washes: one a weapon, while it is asked for.
        let held = std::mem::take(&mut self.held);
        for voice in &mut self.alive {
            let asked = held.iter().any(|(weapon, _)| Some(*weapon) == voice.weapon);
            if voice.group == Group::Overlay && !voice.fading && !asked {
                voice.fading = true;
                voice.end = voice.end.min(now + mix.overlay_fade_s.1);
                orders.push(Order::Fade {
                    key: voice.key,
                    seconds: mix.overlay_fade_s.1,
                });
            }
        }
        self.gave_up
            .retain(|weapon| held.iter().any(|(asked, _)| asked == weapon));
        for (weapon, ask) in held {
            let playing = self.alive.iter().any(|voice| {
                voice.group == Group::Overlay && voice.weapon == Some(weapon) && !voice.fading
            });
            if playing || self.gave_up.contains(&weapon) {
                continue;
            }
            let before = self.dropped;
            self.start(now, now, ask, mix, library, &mut orders);
            if self.dropped != before {
                // No room for it: it is not tried again every frame.
                self.gave_up.push(weapon);
            }
        }

        // What is due, in the order it is due.
        let mut due: Vec<(f32, Ask)> = Vec::new();
        self.waiting.retain(|(at, ask)| {
            let is_due = *at - now <= LOOKAHEAD;
            if is_due {
                due.push((*at, *ask));
            }
            !is_due
        });
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (at, ask) in due {
            self.start(now, at.max(now), ask, mix, library, &mut orders);
        }
        orders
    }

    /// Fades a voice out and counts it gone when it has.
    fn fade(&mut self, index: usize, now: f32, seconds: f32, orders: &mut Vec<Order>) {
        let voice = &mut self.alive[index];
        if !voice.fading {
            voice.fading = true;
            voice.end = voice.end.min(now + seconds);
            orders.push(Order::Fade {
                key: voice.key,
                seconds,
            });
        }
    }

    /// The voices of a group that are not on their way out.
    fn of(&self, group: Group) -> impl Iterator<Item = (usize, &Alive)> {
        self.alive
            .iter()
            .enumerate()
            .filter(move |(_, voice)| voice.group == group && !voice.fading)
    }

    /// Whether a sound has a place among its own kind.
    fn admitted(&self, ask: &Ask, mix: &MixTuning) -> bool {
        match ask.group {
            // The nearest are kept: one further than all of them is not
            // played.
            Group::Impact if self.of(Group::Impact).count() >= mix.impact.most => self
                .of(Group::Impact)
                .any(|(_, voice)| voice.distance > ask.distance),
            Group::Case => self.of(Group::Case).count() < mix.cases.most,
            Group::Tick => {
                self.of(Group::Tick).count() < mix.hot.most
                    && !self
                        .of(Group::Tick)
                        .any(|(_, voice)| voice.weapon == ask.weapon)
            }
            _ => true,
        }
    }

    /// What of its own kind gives way to a sound that is played.
    fn give_way(&mut self, now: f32, ask: &Ask, mix: &MixTuning, orders: &mut Vec<Order>) {
        match ask.group {
            Group::Impact if self.of(Group::Impact).count() >= mix.impact.most => {
                let furthest = self
                    .of(Group::Impact)
                    .max_by(|a, b| a.1.distance.total_cmp(&b.1.distance))
                    .map(|(index, _)| index);
                if let Some(index) = furthest {
                    self.fade(index, now, STOLEN_FADE, orders);
                }
            }
            Group::Tail => {
                // The weapon's last tail gives way to this one.
                let before: Vec<usize> = self
                    .of(Group::Tail)
                    .filter(|(_, voice)| voice.weapon == ask.weapon)
                    .map(|(index, _)| index)
                    .collect();
                for index in before {
                    self.fade(index, now, mix.tail_takeover_s, orders);
                }
            }
            _ => {}
        }
    }

    /// Makes room among all the voices; false if everything playing
    /// matters more than this.
    fn room(&mut self, now: f32, ask: &Ask, mix: &MixTuning, orders: &mut Vec<Order>) -> bool {
        // A voice on its way out still sounds, and still counts.
        while self.alive.len() >= mix.max_voices.max(1) {
            let least = self
                .alive
                .iter()
                .enumerate()
                .filter(|(_, voice)| !voice.fading)
                .min_by(|a, b| {
                    a.1.group
                        .cmp(&b.1.group)
                        .then(a.1.start.total_cmp(&b.1.start))
                })
                .map(|(index, voice)| (index, voice.group));
            match least {
                Some((index, group)) if group <= ask.group => {
                    // It goes at once: its place is needed now.
                    self.fade(index, now, STOLEN_FADE, orders);
                    let gone = self.alive.remove(index);
                    if let (Group::Overlay, Some(weapon)) = (gone.group, gone.weapon) {
                        self.gave_up.push(weapon);
                    }
                }
                _ => return false,
            }
        }
        true
    }

    fn start(
        &mut self,
        now: f32,
        at: f32,
        ask: Ask,
        mix: &MixTuning,
        library: Library,
        orders: &mut Vec<Order>,
    ) {
        let (takes, seconds) = library(ask.sound);
        if takes == 0 {
            return;
        }
        if !self.admitted(&ask, mix) || !self.room(now, &ask, mix, orders) {
            self.dropped += 1;
            return;
        }
        self.give_way(now, &ask, mix, orders);
        let take = pick(takes, self.last.get(&ask.sound).copied(), &mut self.rng);
        self.last.insert(ask.sound, take);
        let (pitch, gain) = varied(ask.variation, &mut self.rng);
        let key = self.next_key;
        self.next_key = self.next_key.wrapping_add(1);
        self.alive.push(Alive {
            key,
            sound: ask.sound,
            group: ask.group,
            weapon: ask.weapon,
            distance: ask.distance,
            start: at,
            end: at + seconds / pitch.max(0.1),
            fading: false,
        });
        let fade_in = match ask.group {
            Group::Tail => mix.tail_takeover_s,
            Group::Overlay => mix.overlay_fade_s.0,
            _ => 0.0,
        };
        self.log.push_back(Logged {
            id: ask.sound.id,
            take,
            gain: ask.gain * gain,
            delay: ask.delay,
            distance: ask.distance,
        });
        while self.log.len() > LOGGED {
            self.log.pop_front();
        }
        orders.push(Order::Play(Play {
            key,
            ask,
            take,
            pitch,
            gain: ask.gain * gain,
            lead: (at - now).max(0.0),
            fade_in,
        }));
    }
}
