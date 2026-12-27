/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Reloads, the two checks and clearing a double feed with the hands
//! (handoff W4b). A [`Job`] is a list of moments: the takes of the rifle
//! layer it plays one after another, and what happens to the weapon and
//! its magazines at each take's own events, read from
//! `player_motion.ron` and brought forward by the rate each take is
//! played at (`weapon_handling.ron`). No ECS, no input and no animation
//! in it: whoever owns a character plans a job ([`plan`]), steps it
//! with the clock ([`Job::step`]), has each thing done ([`Job::act`])
//! and passes on what is told of it ([`Told`]); the player does in
//! `player::weapon::reload`.
//!
//! Nothing is ever only in a hand. A magazine that leaves the weapon
//! has a place the moment it leaves (a pocket, the pack, the ground),
//! and the one that goes in stays where it is carried until it is
//! seated, so a job that is cut short at any moment leaves every round
//! and every magazine in the inventory, and the action in a state it
//! knows: [`Job::cancel`] lets go of a handle that was held back and of
//! a catch that was pressed.

use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;

use super::{
    action::{Bolt, Malfunction},
    fire::{self, Ask, Triggers},
};
use crate::{
    character::animation::rifle::{RifleMotion, Take, TakeId},
    core::tiered_textures::on_disk,
    inventory::{
        Definitions, Items, fitting,
        instance::{Holder, ItemId, Known},
        modding::{self, Edit},
        storage::{Grid, Ground, View},
    },
};

const HANDLING_FILE: &str = "data/weapon_handling.ron";

/// The takes, by name (`player_motion.ron`).
pub const MAG_OUT: &str = "MagOut";
pub const MAG_OUT_DROP: &str = "MagOutDrop";
pub const MAG_IN: &str = "MagIn";
pub const CYCLE: &str = "Cycle";
pub const BOLT_RELEASE: &str = "BoltRelease";
pub const MAG_CHECK: &str = "MagCheck";
pub const CHAMBER_CHECK: &str = "ChamberCheck";
/// The hold of a sprint with the rifle in the hands.
pub const SPRINT_HOLD: &str = "SprintHold";

/// Their events, as the importer names them (record 0058).
const RELEASE: &str = "release";
const DETACH: &str = "detach";
const RETAIN: &str = "retain";
const RECEIVE: &str = "receive";
const SEAT: &str = "seat";
const GRIP: &str = "grip";
pub const REAR: &str = "rear";
pub const FORWARD: &str = "bolt_forward";
const LOOK: &str = "look";
const PRESS: &str = "press";

/// What the left hand is on in the takes' contacts.
const ON_MAGAZINE: &str = "PMAG";

/// The state of a magazine that its catch and its seat are
/// (`items/weapons.ron`), and its two values.
const SEAT_STATE: &str = "seat";
const SEATED: u8 = 0;
const OUT: u8 = 1;

/// A magazine left a weapon in somebody's hands. Sounds hang on these
/// five (W7, `audio::weapon`).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagazineOut {
    pub holder: Holder,
    pub weapon: ItemId,
    pub magazine: ItemId,
}

/// A magazine was seated in a weapon.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagazineIn {
    pub holder: Holder,
    pub weapon: ItemId,
    pub magazine: ItemId,
}

/// A magazine was let fall from a weapon (a fast reload).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagazineDropped {
    pub holder: Holder,
    pub weapon: ItemId,
    pub magazine: ItemId,
}

/// The hand put a magazine away where it is carried.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PouchStowed {
    pub holder: Holder,
    pub magazine: ItemId,
}

/// The hand took a magazine from where it is carried.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PouchDrawn {
    pub holder: Holder,
    pub magazine: ItemId,
}

/// `weapon_handling.ron`: how fast each handling take is played.
#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandlingTuning {
    /// By take name; a take that is not named is played as it was made.
    pub rates: HashMap<String, f32>,
    /// A fast reload's own rate for a take, where it differs.
    pub fast: HashMap<String, f32>,
    /// Seconds over which one take of a job gives way to the next.
    pub blend_s: f32,
    /// A magazine that is in the hand already comes into `MagIn` this
    /// many seconds of the take before it is seated.
    pub before_seat_s: f32,
    /// Seconds over which a job that is cut short gives way to the
    /// hold the body goes to.
    pub cut_s: f32,
}

impl HandlingTuning {
    pub fn load() -> Self {
        let path = on_disk(HANDLING_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        let rates = tuning.rates.values().chain(tuning.fast.values());
        assert!(
            rates.into_iter().all(|rate| *rate > 0.0)
                && tuning.blend_s >= 0.0
                && tuning.before_seat_s >= 0.0
                && tuning.cut_s >= 0.0,
            "{HANDLING_FILE}: a rate is above zero and no time is under it"
        );
        tuning
    }

    /// Every take it names is one of the set.
    pub fn check(&self, motion: &RifleMotion) {
        for name in self.rates.keys().chain(self.fast.keys()) {
            assert!(
                motion.find(name).is_some(),
                "{HANDLING_FILE}: there is no take {name}"
            );
        }
    }

    /// How fast a take is played, in a fast reload or not.
    pub fn rate(&self, take: &str, fast: bool) -> f32 {
        fast.then(|| self.fast.get(take))
            .flatten()
            .or_else(|| self.rates.get(take))
            .copied()
            .unwrap_or(1.0)
    }
}

#[cfg(test)]
impl HandlingTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../assets/data/weapon_handling.ron"),
            HANDLING_FILE,
        )
    }
}

/// What a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    Reload,
    FastReload,
    CheckMagazine,
    CheckChamber,
}

/// What a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The magazine is changed for a fuller one; `fast`, and the old
    /// one is let fall.
    Reload {
        fast: bool,
    },
    CheckMagazine,
    CheckChamber,
    /// A double feed is cleared: magazine out, the handle twice,
    /// magazine in, the handle.
    Clear {
        fast: bool,
    },
}

/// Why a job is not begun, as the HUD's feed says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not a weapon with an action and a well.
    NotAWeapon,
    /// No magazine is fitted to look at.
    NoMagazine,
    /// None is carried that would go in with a round in it.
    NoSpare,
    /// None that is carried has more in it than the one fitted.
    NoFuller,
    /// The set lacks a take or one of its events.
    TakeMissing,
}

impl Refused {
    pub fn text(self) -> &'static str {
        match self {
            Self::NotAWeapon | Self::TakeMissing => "Cannot be done",
            Self::NoMagazine => "No magazine fitted",
            Self::NoSpare => "No loaded magazine",
            Self::NoFuller => "No fuller magazine",
        }
    }
}

/// Where a magazine goes when it leaves the weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// Put away where there is room, by the hand.
    Kept,
    /// Let fall to the ground.
    Dropped,
    /// Held while the stoppage is cleared: it goes in again. It has a
    /// place all the same, so that it cannot be lost.
    InHand,
}

/// One thing a job does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    /// A take of the rifle layer starts.
    Play {
        take: TakeId,
        rate: f32,
        from: f32,
        blend: f32,
    },
    /// The magazine catch is pressed.
    Catch,
    /// The magazine leaves the weapon.
    MagazineOff(Off),
    /// The old magazine is in its pouch.
    Stowed,
    /// The new one is in the hand.
    Drawn,
    /// A magazine is seated.
    MagazineOn,
    /// A check: the magazine is drawn far enough to see into, and
    /// seated again. It never leaves the weapon.
    Lifted,
    Reseated,
    Ask(Ask),
    /// The magazine's rounds are seen, or the chamber is.
    LookMagazine,
    LookChamber,
    /// The hand is back on the rifle: the trigger is free.
    Free,
}

/// A thing a job does and the second of the job at which it does it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub at: f32,
    pub what: Do,
    /// The take and the event it comes from, for what is printed.
    pub take: TakeId,
    pub event: Option<&'static str>,
}

/// What came of a thing a job did, for whoever tells the rest.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Play {
        take: TakeId,
        rate: f32,
        from: f32,
        blend: f32,
    },
    Out(ItemId),
    In(ItemId),
    Dropped(ItemId),
    Stowed(ItemId),
    Drawn(ItemId),
    Ask(Ask),
    /// The chamber was looked into (`faults::ChamberLooked`).
    Looked,
    /// It could not go on, and why: the job is over.
    Stopped(String),
}

/// The inventory as the hands of one holder work on it.
pub struct Hands<'a> {
    pub items: &'a mut Items,
    pub defs: &'a Definitions,
    pub ground: &'a mut Ground,
    pub holder: Holder,
}

/// A reload, a check or a clearing in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub kind: Kind,
    pub weapon: ItemId,
    /// The magazine that goes in, where it is another than the one that
    /// came out.
    pub new: Option<ItemId>,
    /// The magazine that came out.
    pub off: Option<ItemId>,
    pub moments: Vec<Moment>,
    /// Seconds since it began, how many of its moments are behind it
    /// and the second it ends.
    pub seconds: f32,
    pub next: usize,
    pub ends_at: f32,
    /// The catch is pressed and the magazine still in.
    caught: bool,
    /// The handle is held back.
    open: bool,
    /// The trigger is free again.
    pub free: bool,
    /// It could not go on.
    pub broken: bool,
}

/// What the left hand is doing with a weapon's magazine, chamber or
/// stoppage. On whoever has hands.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct ReloadHands(pub Option<Job>);

impl ReloadHands {
    /// The hand is off the rifle at a job: no trigger, no aim.
    pub fn busy(&self) -> bool {
        self.0.as_ref().is_some_and(|job| !job.free)
    }
}

/// The slot of a weapon that its magazine goes in.
pub fn well(items: &Items, defs: &Definitions, weapon: ItemId) -> Option<u8> {
    let base = defs.get(items.get(weapon)?.def);
    let action = base.weapon.as_ref()?.action.as_ref()?;
    base.slots
        .iter()
        .position(|slot| slot.id == action.magazine)
        .map(|slot| slot as u8)
}

/// The rounds in a magazine.
pub fn rounds(items: &Items, magazine: ItemId) -> usize {
    items.get(magazine).map_or(0, |item| item.rounds.len())
}

/// The magazine a holder would take for a weapon: of those they carry
/// loose that go in its well and have a round in them, the fullest;
/// between two as full, the one nearer to hand (the pockets, the
/// special slots, then the pack, each in the order of its cells).
pub fn fullest(view: &View, weapon: ItemId, but: Option<ItemId>) -> Option<ItemId> {
    let slot = well(view.items, view.defs, weapon)?;
    let accepts = &view
        .defs
        .get(view.items.get(weapon)?.def)
        .slots
        .get(usize::from(slot))?
        .accepts;
    view.items
        .iter()
        .filter(|item| Some(item.id) != but && !item.rounds.is_empty() && view.carried(item.id))
        .filter(|item| {
            let def = view.defs.get(item.def);
            def.magazine.is_some()
                && def
                    .part
                    .as_ref()
                    .is_some_and(|part| accepts.contains(&part.fits))
        })
        .filter_map(|item| {
            let (grid, x, y) = view.place_of(item.id)?;
            let near = match grid {
                Grid::Pocket(_, pocket) => (0, pocket),
                Grid::Special(_, slot) => (1, slot),
                Grid::Pack { compartment, .. } => (2, compartment),
                Grid::Ground | Grid::Store { .. } => return None,
            };
            Some((std::cmp::Reverse(item.rounds.len()), near, y, x, item.id))
        })
        .min()
        .map(|(.., id)| id)
}

/// Takes the magazine off a weapon and gives it a place: where there
/// is room for it on the holder, or else the ground; let fall, the
/// ground. Says which magazine it was.
pub fn take_off(hands: &mut Hands, weapon: ItemId, way: Off) -> Result<ItemId, String> {
    let (Some(slot), Some(magazine)) = (
        well(hands.items, hands.defs, weapon),
        fire::magazine(hands.items, hands.defs, weapon),
    ) else {
        return Err(Refused::NoMagazine.text().to_owned());
    };
    // Off the weapon its catch is nobody's.
    press_catch(hands, magazine, false);
    if way == Off::Dropped {
        fitting::remove(hands.items, magazine).map_err(|reject| reject.text().to_owned())?;
        hands.items.drops.push((magazine, hands.holder));
        return Ok(magazine);
    }
    let edit = Edit::Remove {
        owner: weapon,
        slot,
    };
    modding::commit(
        hands.items,
        hands.defs,
        hands.ground,
        hands.holder,
        weapon,
        edit,
    )
    .map(|_| magazine)
    .map_err(|refusal| refusal.text())
}

/// Seats a magazine the holder can get at in a weapon's empty well.
pub fn put_on(hands: &mut Hands, weapon: ItemId, magazine: ItemId) -> Result<(), String> {
    let Some(slot) = well(hands.items, hands.defs, weapon) else {
        return Err(Refused::NotAWeapon.text().to_owned());
    };
    let edit = Edit::Fit {
        owner: weapon,
        slot,
        part: magazine,
    };
    modding::commit(
        hands.items,
        hands.defs,
        hands.ground,
        hands.holder,
        weapon,
        edit,
    )
    .map(|_| ())
    .map_err(|refusal| refusal.text())
}

/// Presses the catch of a magazine, or lets it go: the magazine's own
/// state, which the receiver's button moves with.
fn press_catch(hands: &mut Hands, magazine: ItemId, pressed: bool) {
    let state = hands
        .items
        .get(magazine)
        .and_then(|item| hands.defs.get(item.def).state(SEAT_STATE));
    if let Some(state) = state {
        fitting::put_state(
            hands.items,
            magazine,
            state,
            if pressed { OUT } else { SEATED },
        );
    }
}

/// The second of a take at which its event of that name is.
fn event(take: &Take, name: &str) -> Option<f32> {
    take.events
        .iter()
        .find(|event| event.name == name)
        .map(|event| event.time)
}

/// The second of a take at which the left hand leaves what it rests on
/// as the take begins.
fn hand_leaves(take: &Take) -> f32 {
    take.contacts
        .left_hand
        .first()
        .map_or(0.0, |window| window.end)
}

/// The second of a take at which the left hand lets go of the
/// magazine for the last time.
fn magazine_let_go(take: &Take) -> Option<f32> {
    take.contacts
        .left_hand
        .iter()
        .filter(|window| window.target == ON_MAGAZINE)
        .map(|window| window.end)
        .reduce(f32::max)
}

/// A job's moments as they are laid end to end.
struct Line<'a> {
    motion: &'a RifleMotion,
    tuning: &'a HandlingTuning,
    fast: bool,
    /// The second of the job the next take starts at.
    at: f32,
    moments: Vec<Moment>,
    /// Whether a take has been laid: the next comes in over it.
    begun: bool,
}

/// The stretch of a take that a job plays.
#[derive(Clone, Copy)]
struct Span {
    /// Seconds of the take; to its end with none.
    from: f32,
    until: Option<f32>,
}

impl Span {
    const WHOLE: Self = Self {
        from: 0.0,
        until: None,
    };
}

impl Line<'_> {
    /// Lays a stretch of a take after what is there, with what is done
    /// at each of its events. Nothing if the take or an event is not in
    /// the set, or an event is outside the stretch.
    fn take(&mut self, name: &'static str, span: Span, on: &[(&'static str, Do)]) -> Option<()> {
        let id = self.motion.find(name)?;
        let take = self.motion.get(id);
        let rate = self.tuning.rate(name, self.fast);
        let until = span.until.unwrap_or(take.duration).min(take.duration);
        let from = span.from.clamp(0.0, until);
        let start = self.at;
        self.moments.push(Moment {
            at: start,
            what: Do::Play {
                take: id,
                rate,
                from,
                blend: if self.begun { self.tuning.blend_s } else { 0.0 },
            },
            take: id,
            event: None,
        });
        for (name, what) in on {
            let time = event(take, name)?;
            if time < from - 1e-4 || time > until + 1e-4 {
                return None;
            }
            self.moments.push(Moment {
                at: start + (time - from) / rate,
                what: *what,
                take: id,
                event: Some(name),
            });
        }
        self.at = start + (until - from) / rate;
        self.begun = true;
        Some(())
    }

    /// The second of a take at which its event is.
    fn event(&self, take: &str, name: &str) -> Option<f32> {
        event(self.motion.get(self.motion.find(take)?), name)
    }
}

/// A weapon as a job finds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// The magazine in the well.
    pub magazine: Option<ItemId>,
    pub bolt: Bolt,
    pub stopped: Option<Malfunction>,
    /// The rounds of a double feed still under the bolt.
    pub wedged: usize,
}

/// A weapon as it stands.
pub fn found(
    items: &Items,
    defs: &Definitions,
    triggers: &Triggers,
    weapon: ItemId,
) -> Option<Found> {
    well(items, defs, weapon)?;
    let action = fire::read(items, defs, triggers, weapon)?;
    Some(Found {
        magazine: fire::magazine(items, defs, weapon),
        bolt: action.bolt,
        stopped: action.stopped,
        wedged: action.jam.iter().flatten().count(),
    })
}

/// Plans what a key asks for on a weapon in the hands. `knows` is
/// whether the holder knows what has stopped it: a double feed that is
/// known is cleared by the reload keys, and one that is not has its
/// magazine changed like any other, which leaves it stopped.
pub fn plan(
    motion: &RifleMotion,
    tuning: &HandlingTuning,
    view: &View,
    triggers: &Triggers,
    weapon: ItemId,
    (wanted, knows): (Wanted, bool),
) -> Result<Job, Refused> {
    let found = found(view.items, view.defs, triggers, weapon).ok_or(Refused::NotAWeapon)?;
    let fast = wanted == Wanted::FastReload;
    let mut line = Line {
        motion,
        tuning,
        fast,
        at: 0.0,
        moments: Vec::new(),
        begun: false,
    };
    let double = found.stopped == Some(Malfunction::DoubleFeed);
    let mut new = None;
    let pull = [
        (REAR, Do::Ask(Ask::PullBack)),
        (FORWARD, Do::Ask(Ask::LetGo)),
    ];
    let kind = match wanted {
        Wanted::CheckMagazine => {
            found.magazine.ok_or(Refused::NoMagazine)?;
            line.take(
                MAG_CHECK,
                Span::WHOLE,
                &[
                    (RELEASE, Do::Catch),
                    (DETACH, Do::Lifted),
                    (LOOK, Do::LookMagazine),
                    (SEAT, Do::Reseated),
                    (GRIP, Do::Free),
                ],
            )
            .ok_or(Refused::TakeMissing)?;
            Kind::CheckMagazine
        }
        Wanted::CheckChamber => {
            // The bolt is drawn only far enough to see: nothing is
            // asked of the action, and the round stays where it is.
            line.take(
                CHAMBER_CHECK,
                Span::WHOLE,
                &[(LOOK, Do::LookChamber), (GRIP, Do::Free)],
            )
            .ok_or(Refused::TakeMissing)?;
            Kind::CheckChamber
        }
        Wanted::Reload | Wanted::FastReload if double && knows => {
            // Kept in the hand, the same magazine goes in again; let
            // fall, or off already, the fullest that is carried does.
            let same = found.magazine.filter(|_| !fast);
            if same.is_none() {
                new = Some(fullest(view, weapon, found.magazine).ok_or(Refused::NoSpare)?);
            }
            if found.magazine.is_some() {
                let (out, way) = if fast {
                    (MAG_OUT_DROP, Off::Dropped)
                } else {
                    (MAG_OUT, Off::InHand)
                };
                let until = line.event(out, DETACH);
                line.take(
                    out,
                    Span { from: 0.0, until },
                    &[(RELEASE, Do::Catch), (DETACH, Do::MagazineOff(way))],
                )
                .ok_or(Refused::TakeMissing)?;
            }
            // A round falls clear at each pull.
            for _ in 0..found.wedged.max(1) {
                line.take(CYCLE, Span::WHOLE, &pull)
                    .ok_or(Refused::TakeMissing)?;
            }
            if same.is_some() {
                let seat = line.event(MAG_IN, SEAT).ok_or(Refused::TakeMissing)?;
                let from = (seat - tuning.before_seat_s).max(0.0);
                line.take(
                    MAG_IN,
                    Span { from, until: None },
                    &[(SEAT, Do::MagazineOn)],
                )
                .ok_or(Refused::TakeMissing)?;
            } else {
                line.take(
                    MAG_IN,
                    Span::WHOLE,
                    &[(RECEIVE, Do::Drawn), (SEAT, Do::MagazineOn)],
                )
                .ok_or(Refused::TakeMissing)?;
            }
            line.take(CYCLE, Span::WHOLE, &[pull[0], pull[1], (GRIP, Do::Free)])
                .ok_or(Refused::TakeMissing)?;
            Kind::Clear { fast }
        }
        Wanted::Reload | Wanted::FastReload => {
            let spare = fullest(view, weapon, found.magazine).ok_or(Refused::NoSpare)?;
            if found
                .magazine
                .is_some_and(|old| rounds(view.items, old) >= rounds(view.items, spare))
            {
                return Err(Refused::NoFuller);
            }
            new = Some(spare);
            if found.magazine.is_some() {
                if fast {
                    line.take(
                        MAG_OUT_DROP,
                        Span::WHOLE,
                        &[
                            (RELEASE, Do::Catch),
                            (DETACH, Do::MagazineOff(Off::Dropped)),
                        ],
                    )
                    .ok_or(Refused::TakeMissing)?;
                } else {
                    // The new magazine is reached for as soon as the
                    // old one is put away.
                    let until = line.event(MAG_OUT, RETAIN);
                    line.take(
                        MAG_OUT,
                        Span { from: 0.0, until },
                        &[
                            (RELEASE, Do::Catch),
                            (DETACH, Do::MagazineOff(Off::Kept)),
                            (RETAIN, Do::Stowed),
                        ],
                    )
                    .ok_or(Refused::TakeMissing)?;
                }
            }
            // A bolt the catch holds goes forward by itself once there
            // is a round for it to take: the hand goes from the
            // magazine to the catch, not back to the rifle between.
            let release = found.bolt == Bolt::Locked && found.stopped.is_none();
            if release {
                let take = motion.get(motion.find(MAG_IN).ok_or(Refused::TakeMissing)?);
                let until = magazine_let_go(take);
                line.take(
                    MAG_IN,
                    Span { from: 0.0, until },
                    &[(RECEIVE, Do::Drawn), (SEAT, Do::MagazineOn)],
                )
                .ok_or(Refused::TakeMissing)?;
                let take = motion.get(motion.find(BOLT_RELEASE).ok_or(Refused::TakeMissing)?);
                line.take(
                    BOLT_RELEASE,
                    Span {
                        from: hand_leaves(take),
                        until: None,
                    },
                    &[(PRESS, Do::Ask(Ask::BoltRelease)), (GRIP, Do::Free)],
                )
                .ok_or(Refused::TakeMissing)?;
            } else {
                line.take(
                    MAG_IN,
                    Span::WHOLE,
                    &[
                        (RECEIVE, Do::Drawn),
                        (SEAT, Do::MagazineOn),
                        (GRIP, Do::Free),
                    ],
                )
                .ok_or(Refused::TakeMissing)?;
            }
            Kind::Reload { fast }
        }
    };
    let mut moments = line.moments;
    moments.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(Job {
        kind,
        weapon,
        new,
        off: None,
        moments,
        seconds: 0.0,
        next: 0,
        ends_at: line.at,
        caught: false,
        open: false,
        free: false,
        broken: false,
    })
}

impl Job {
    /// Moves it on by `dt` seconds: what is to be done now, in order.
    pub fn step(&mut self, dt: f32) -> Vec<Do> {
        self.seconds += dt;
        let mut due = Vec::new();
        while let Some(moment) = self
            .moments
            .get(self.next)
            .filter(|moment| moment.at <= self.seconds)
        {
            due.push(moment.what);
            self.next += 1;
        }
        due
    }

    /// It has done all it does.
    pub fn over(&self) -> bool {
        self.broken || (self.seconds >= self.ends_at && self.next >= self.moments.len())
    }

    /// Does one thing of the job to the inventory and says what is to
    /// be told of it. What it asks of the action it does not do itself:
    /// that is passed on.
    pub fn act(&mut self, hands: &mut Hands, what: Do) -> Vec<Told> {
        let weapon = self.weapon;
        let fitted = fire::magazine(hands.items, hands.defs, weapon);
        match what {
            Do::Play {
                take,
                rate,
                from,
                blend,
            } => vec![Told::Play {
                take,
                rate,
                from,
                blend,
            }],
            Do::Catch => {
                if let Some(magazine) = fitted {
                    press_catch(hands, magazine, true);
                    self.caught = true;
                }
                Vec::new()
            }
            Do::MagazineOff(way) => {
                self.caught = false;
                match take_off(hands, weapon, way) {
                    Ok(magazine) => {
                        self.off = Some(magazine);
                        let mut told = vec![Told::Out(magazine)];
                        if way == Off::Dropped {
                            told.push(Told::Dropped(magazine));
                        }
                        told
                    }
                    Err(why) => self.stop(why),
                }
            }
            Do::Stowed => self.off.map(Told::Stowed).into_iter().collect(),
            Do::Drawn => self.new.map(Told::Drawn).into_iter().collect(),
            Do::MagazineOn => {
                let Some(magazine) = self.new.or(self.off) else {
                    return self.stop(Refused::NoSpare.text().to_owned());
                };
                match put_on(hands, weapon, magazine) {
                    Ok(()) => vec![Told::In(magazine)],
                    Err(why) => self.stop(why),
                }
            }
            Do::Lifted => {
                self.caught = fitted.is_some();
                fitted.map(Told::Out).into_iter().collect()
            }
            Do::Reseated => {
                self.caught = false;
                if let Some(magazine) = fitted {
                    press_catch(hands, magazine, false);
                }
                fitted.map(Told::In).into_iter().collect()
            }
            Do::Ask(ask) => {
                match ask {
                    Ask::PullBack => self.open = true,
                    Ask::LetGo | Ask::Charge => self.open = false,
                    _ => {}
                }
                vec![Told::Ask(ask)]
            }
            Do::LookMagazine => {
                if let Some(magazine) = fitted {
                    let rounds = rounds(hands.items, magazine) as u16;
                    hands
                        .items
                        .set_known(magazine, Known::Counted { rounds, since: 0 });
                }
                Vec::new()
            }
            Do::LookChamber => {
                hands.items.set_known(
                    weapon,
                    Known::Counted {
                        rounds: 0,
                        since: 0,
                    },
                );
                vec![Told::Looked]
            }
            Do::Free => {
                self.free = true;
                Vec::new()
            }
        }
    }

    fn stop(&mut self, why: String) -> Vec<Told> {
        self.broken = true;
        vec![Told::Stopped(why)]
    }

    /// The job is cut short, or has ended: a handle that is held back
    /// is let go and a catch that is pressed on a magazine still in the
    /// weapon comes up again.
    pub fn cancel(&mut self, hands: &mut Hands) -> Vec<Told> {
        if std::mem::take(&mut self.caught)
            && let Some(magazine) = fire::magazine(hands.items, hands.defs, self.weapon)
        {
            press_catch(hands, magazine, false);
        }
        if std::mem::take(&mut self.open) {
            return vec![Told::Ask(Ask::LetGo)];
        }
        Vec::new()
    }
}

pub(super) fn build(app: &mut App) {
    let tuning = HandlingTuning::load();
    tuning.check(app.world().resource::<RifleMotion>());
    app.insert_resource(tuning)
        .add_message::<MagazineOut>()
        .add_message::<MagazineIn>()
        .add_message::<MagazineDropped>()
        .add_message::<PouchStowed>()
        .add_message::<PouchDrawn>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::{
            fitting::{Builds, assemble},
            instance::{Chamber, Location, WeaponSlot},
        },
        weapon::{
            action::Did,
            heat::Air,
            wear::{Kept, WearTuning, Wearing},
        },
    };

    const WHO: Holder = Holder(0);
    const AIR: f32 = 9.0;
    const PACK: &str = "GEAR_PACK_BB102";

    /// A holder with the default rifle up, a pack on and what the
    /// tests put in it.
    struct Bench {
        items: Items,
        defs: Definitions,
        ground: Ground,
        triggers: Triggers,
        wear: WearTuning,
        kept: Kept,
        motion: RifleMotion,
        tuning: HandlingTuning,
        rifle: ItemId,
        magazine: ItemId,
        pack: ItemId,
        /// What the action did when a job asked it, and the live rounds
        /// that left the port.
        did: Vec<Did>,
        thrown: usize,
    }

    impl Bench {
        /// Thirty rounds in the magazine, none in the chamber.
        fn new() -> Self {
            let defs = Definitions::from_repository();
            let builds = Builds::from_repository(&defs);
            let mut items = Items::default();
            let place = Location::Raised(WHO, WeaponSlot::Sling);
            let rifle = assemble(&mut items, &defs, &builds.0[0], place);
            let magazine = fire::magazine(&items, &defs, rifle).unwrap();
            let ball = defs.find("AMMO_556X45_M855").unwrap();
            items.fill_magazine(magazine, ball, 30);
            let pack = items.create(&defs, defs.find(PACK).unwrap(), 0, Location::Worn(WHO));
            assert!(fitting::preset(&mut items, &defs, rifle, "selector", 1));
            Self {
                items,
                defs,
                ground: Ground::default(),
                triggers: Triggers::default(),
                wear: WearTuning::from_repository(),
                kept: Kept::dependable(),
                motion: RifleMotion::from_repository(),
                tuning: HandlingTuning::from_repository(),
                rifle,
                magazine,
                pack,
                did: Vec::new(),
                thrown: 0,
            }
        }

        fn view(&self) -> View<'_> {
            View {
                items: &self.items,
                defs: &self.defs,
                ground: &self.ground,
                holder: WHO,
            }
        }

        /// A magazine with that many rounds, in the pack's column `x`.
        fn spare(&mut self, x: u8, rounds: u16) -> ItemId {
            let def = self.items.get(self.magazine).unwrap().def;
            let grid = Grid::Pack {
                item: self.pack,
                compartment: 0,
            };
            let made = self
                .items
                .create(&self.defs, def, 0, Location::Cell(grid, x, 0));
            let ball = self.defs.find("AMMO_556X45_M855").unwrap();
            self.items.fill_magazine(made, ball, rounds);
            assert!(self.view().carried(made), "the spare is not carried");
            made
        }

        fn ask(&mut self, ask: Ask) -> Vec<Did> {
            let mut worn = Wearing {
                tuning: &self.wear,
                kept: &mut self.kept,
                air: Air::still(AIR),
            };
            let did = fire::work(
                &mut self.items,
                &self.defs,
                &mut self.triggers,
                &mut worn,
                self.rifle,
                ask,
            );
            self.thrown += did
                .iter()
                .filter(|did| matches!(did, Did::Ejected { live: true, .. } | Did::Dud { .. }))
                .count();
            self.did.extend(did.iter().copied());
            did
        }

        fn shoot(&mut self) -> Vec<Did> {
            let did = self.ask(Ask::Press);
            self.ask(Ask::Release);
            let mut worn = Wearing {
                tuning: &self.wear,
                kept: &mut self.kept,
                air: Air::still(AIR),
            };
            fire::tick(
                &mut self.items,
                &self.defs,
                &mut self.triggers,
                &mut worn,
                self.rifle,
                0.5,
            );
            did
        }

        /// Charged, and stopped by two rounds at once.
        fn double_feed(&mut self) {
            self.ask(Ask::Charge);
            self.kept.of(self.rifle, AIR).force = Some(Malfunction::DoubleFeed);
            self.shoot();
            assert_eq!(self.found().stopped, Some(Malfunction::DoubleFeed));
            assert_eq!(self.found().wedged, 2);
            self.did.clear();
            self.thrown = 0;
        }

        fn found(&self) -> Found {
            found(&self.items, &self.defs, &self.triggers, self.rifle).unwrap()
        }

        fn chamber(&self) -> Chamber {
            self.items.get(self.rifle).unwrap().chamber
        }

        fn plan(&self, wanted: Wanted, knows: bool) -> Result<Job, Refused> {
            plan(
                &self.motion,
                &self.tuning,
                &self.view(),
                &self.triggers,
                self.rifle,
                (wanted, knows),
            )
        }

        /// Runs a job at 60 Hz, to its end or until `stop` of its
        /// moments are done and it is cut short there. What it told.
        fn run(&mut self, job: &mut Job, stop: Option<usize>) -> Vec<Told> {
            let mut all = Vec::new();
            let mut done = 0;
            loop {
                let due = job.step(1.0 / 60.0);
                let mut cut = stop == Some(done);
                for what in due {
                    if cut {
                        break;
                    }
                    let told = job.act(
                        &mut Hands {
                            items: &mut self.items,
                            defs: &self.defs,
                            ground: &mut self.ground,
                            holder: WHO,
                        },
                        what,
                    );
                    for told in &told {
                        if let Told::Ask(ask) = told {
                            self.ask(*ask);
                        }
                    }
                    all.extend(told);
                    done += 1;
                    cut = stop == Some(done) || job.broken;
                }
                if cut || job.over() {
                    let told = job.cancel(&mut Hands {
                        items: &mut self.items,
                        defs: &self.defs,
                        ground: &mut self.ground,
                        holder: WHO,
                    });
                    for told in &told {
                        if let Told::Ask(ask) = told {
                            self.ask(*ask);
                        }
                    }
                    all.extend(told);
                    return all;
                }
            }
        }

        /// Every live round there is: in the magazines, in the chamber,
        /// under the bolt, and thrown out of the port by a hand.
        fn rounds(&self) -> usize {
            let held: usize = self.items.iter().map(|item| item.rounds.len()).sum();
            let chambered = usize::from(matches!(self.chamber(), Chamber::Live(_)));
            held + chambered + self.found().wedged + self.thrown
        }

        fn magazines(&self) -> Vec<ItemId> {
            self.items
                .iter()
                .filter(|item| self.defs.get(item.def).magazine.is_some())
                .map(|item| item.id)
                .collect()
        }

        /// The weapon is in a state W6 knows and every magazine is
        /// somewhere: in the well with its catch up, carried, or on the
        /// ground.
        fn whole(&self, when: &str) {
            let found = self.found();
            assert_eq!(
                found.wedged > 0,
                found.stopped == Some(Malfunction::DoubleFeed),
                "{when}: {found:?}"
            );
            if found.stopped.is_none() {
                assert_ne!(
                    found.bolt,
                    Bolt::Back,
                    "{when}: a bolt nobody holds is back"
                );
            }
            let view = self.view();
            for magazine in self.magazines() {
                let fitted = found.magazine == Some(magazine);
                let dropped = self.items.drops.iter().any(|(id, _)| *id == magazine);
                assert!(
                    fitted || dropped || view.place_of(magazine).is_some(),
                    "{when}: a magazine is nowhere"
                );
                let item = self.items.get(magazine).unwrap();
                let state = self.defs.get(item.def).state(SEAT_STATE).unwrap();
                assert_eq!(item.states[usize::from(state)], SEATED, "{when}: the catch");
            }
        }
    }

    fn plays(told: &[Told]) -> usize {
        told.iter()
            .filter(|told| matches!(told, Told::Play { .. }))
            .count()
    }

    fn without_plays(told: &[Told]) -> Vec<Told> {
        told.iter()
            .filter(|told| !matches!(told, Told::Play { .. }))
            .cloned()
            .collect()
    }

    /// The data file names takes of the set, and the rates are the ones
    /// the handoff starts from.
    #[test]
    fn the_rates_are_read() {
        let tuning = HandlingTuning::from_repository();
        tuning.check(&RifleMotion::from_repository());
        assert_eq!(tuning.rate(MAG_OUT, false), 1.4);
        assert_eq!(tuning.rate(MAG_IN, false), 1.4);
        assert_eq!(tuning.rate(MAG_IN, true), 1.5);
        assert_eq!(tuning.rate(MAG_OUT_DROP, true), 1.3);
        assert_eq!(tuning.rate(CYCLE, false), 1.6);
        assert_eq!(tuning.rate(BOLT_RELEASE, false), 1.6);
        assert_eq!(tuning.rate(CHAMBER_CHECK, false), 1.25);
        assert_eq!(tuning.rate(MAG_CHECK, false), 1.3);
        assert_eq!(tuning.rate("Ready", false), 1.0);
        assert_eq!((tuning.blend_s, tuning.cut_s), (0.1, 0.2));
    }

    /// Every path is planned from the takes' own events; printed for the
    /// record with its length as the takes were made and as shipped
    /// (`cargo test the_paths -- --nocapture`).
    #[test]
    fn the_paths_and_their_lengths() {
        let slow = HandlingTuning {
            rates: HashMap::new(),
            fast: HashMap::new(),
            ..HandlingTuning::from_repository()
        };
        type Setup = fn(&mut Bench);
        let dry: Setup = |bench| {
            bench
                .items
                .feed(bench.magazine, |rounds| rounds.truncate(1));
            bench.ask(Ask::Charge);
            bench.shoot();
            assert_eq!(bench.found().bolt, Bolt::Locked);
        };
        let jammed: Setup = |bench| bench.double_feed();
        let used: Setup = |bench| {
            bench.ask(Ask::Charge);
            bench.shoot();
        };
        let paths: [(&str, Wanted, Setup, f32); 9] = [
            ("reload", Wanted::Reload, used, 2.2),
            ("reload, bolt on the catch", Wanted::Reload, dry, 2.6),
            ("fast reload", Wanted::FastReload, used, 1.9),
            (
                "fast reload, bolt on the catch",
                Wanted::FastReload,
                dry,
                2.3,
            ),
            ("check magazine", Wanted::CheckMagazine, |_| {}, 2.26),
            ("check chamber", Wanted::CheckChamber, |_| {}, 1.6),
            ("clear a double feed", Wanted::Reload, jammed, 4.4),
            ("clear a double feed, fast", Wanted::FastReload, jammed, 4.6),
            ("charge (the T key)", Wanted::CheckChamber, |_| {}, 0.0),
        ];
        for (name, wanted, setup, most) in paths {
            if most == 0.0 {
                let take = RifleMotion::from_repository();
                let cycle = take.get(take.find(CYCLE).unwrap());
                let rate = HandlingTuning::from_repository().rate(CYCLE, false);
                println!(
                    "{name}: {:.2} s as made, {:.2} s as shipped",
                    cycle.duration,
                    cycle.duration / rate
                );
                assert!(cycle.duration / rate <= 1.0 + 1e-3);
                continue;
            }
            let mut bench = Bench::new();
            bench.spare(0, 30);
            setup(&mut bench);
            let shipped = bench.plan(wanted, true).unwrap();
            bench.tuning = slow.clone();
            let made = bench.plan(wanted, true).unwrap();
            println!(
                "{name}: {:.2} s as made, {:.2} s as shipped",
                made.ends_at, shipped.ends_at
            );
            for moment in &shipped.moments {
                let take = &bench.motion.get(moment.take).name;
                match (moment.what, moment.event) {
                    (Do::Play { rate, from, .. }, _) => {
                        println!("    {:.2} s  {take} from {from:.2} s at {rate}", moment.at);
                    }
                    (what, Some(event)) => {
                        println!("    {:.2} s  {take} {event}: {what:?}", moment.at);
                    }
                    _ => {}
                }
            }
            assert!(
                shipped.ends_at <= most + 0.05,
                "{name}: {} s",
                shipped.ends_at
            );
            assert!(shipped.ends_at < made.ends_at);
            assert!(
                shipped
                    .moments
                    .windows(2)
                    .all(|pair| pair[0].at <= pair[1].at)
            );
            // The trigger is free before the end, and the last thing done.
            let last = shipped.moments.last().unwrap();
            assert_eq!(last.what, Do::Free, "{name}");
            assert!(last.at <= shipped.ends_at);
            assert!(matches!(shipped.moments[0].what, Do::Play { from, .. } if from == 0.0));
        }
    }

    /// The fullest magazine that is carried goes in, and the old one is
    /// put away with what was in it; the chamber is not touched.
    #[test]
    fn a_reload_changes_the_magazine() {
        let mut bench = Bench::new();
        bench.ask(Ask::Charge);
        for _ in 0..12 {
            bench.shoot();
        }
        let less = bench.spare(0, 20);
        let full = bench.spare(1, 30);
        let empty = bench.spare(2, 0);
        let old = bench.magazine;
        let before = bench.rounds();
        assert_eq!(fullest(&bench.view(), bench.rifle, Some(old)), Some(full));
        let mut job = bench.plan(Wanted::Reload, true).unwrap();
        assert_eq!(
            (job.kind, job.new),
            (Kind::Reload { fast: false }, Some(full))
        );
        let told = bench.run(&mut job, None);
        assert_eq!(plays(&told), 2);
        assert_eq!(
            without_plays(&told),
            [
                Told::Out(old),
                Told::Stowed(old),
                Told::Drawn(full),
                Told::In(full)
            ]
        );
        assert!(job.free && !job.broken);
        assert_eq!(bench.found().magazine, Some(full));
        assert!(bench.view().carried(old), "the old one is carried");
        assert_eq!(rounds(&bench.items, old), 17);
        assert_eq!(bench.rounds(), before);
        assert!(matches!(bench.chamber(), Chamber::Live(_)));
        assert!(
            bench
                .did
                .iter()
                .all(|did| !matches!(did, Did::Ejected { live: true, .. }))
        );
        bench.whole("after a reload");
        // The next fullest is the one that was half used; none fuller
        // than a full one is carried.
        assert_eq!(bench.plan(Wanted::Reload, true), Err(Refused::NoFuller));
        assert_eq!(fullest(&bench.view(), bench.rifle, Some(full)), Some(less));
        let _ = empty;
    }

    /// A fast reload lets the old magazine fall.
    #[test]
    fn a_fast_reload_drops_it() {
        let mut bench = Bench::new();
        bench.ask(Ask::Charge);
        bench.shoot();
        let full = bench.spare(0, 30);
        let old = bench.magazine;
        let before = bench.rounds();
        let mut job = bench.plan(Wanted::FastReload, true).unwrap();
        let slow = bench.plan(Wanted::Reload, true).unwrap();
        assert!(job.ends_at < slow.ends_at);
        let told = bench.run(&mut job, None);
        assert_eq!(
            without_plays(&told),
            [
                Told::Out(old),
                Told::Dropped(old),
                Told::Drawn(full),
                Told::In(full)
            ]
        );
        assert_eq!(bench.items.drops, [(old, WHO)]);
        assert!(!bench.view().carried(old));
        assert_eq!(bench.found().magazine, Some(full));
        assert_eq!(bench.rounds(), before);
        bench.whole("after a fast reload");
    }

    /// Run dry, the bolt is on the catch: the reload ends with the catch
    /// pressed and the top round of the new magazine in the chamber.
    #[test]
    fn a_dry_reload_lets_the_bolt_go() {
        for wanted in [Wanted::Reload, Wanted::FastReload] {
            let mut bench = Bench::new();
            bench
                .items
                .feed(bench.magazine, |rounds| rounds.truncate(2));
            bench.ask(Ask::Charge);
            bench.shoot();
            let did = bench.shoot();
            assert!(did.contains(&Did::LockedBack));
            let full = bench.spare(0, 30);
            let mut job = bench.plan(wanted, true).unwrap();
            let told = bench.run(&mut job, None);
            assert_eq!(
                told.last(),
                Some(&Told::Ask(Ask::BoltRelease)),
                "{wanted:?}"
            );
            assert_eq!(bench.found().bolt, Bolt::Forward);
            assert!(matches!(bench.chamber(), Chamber::Live(_)));
            assert_eq!(rounds(&bench.items, full), 29);
            assert_eq!(bench.found().magazine, Some(full));
            bench.whole("after a dry reload");
        }
    }

    /// What is not begun, and why.
    #[test]
    fn a_job_that_cannot_be_done_is_refused() {
        let mut bench = Bench::new();
        // Nothing else is carried.
        assert_eq!(bench.plan(Wanted::Reload, true), Err(Refused::NoSpare));
        assert_eq!(bench.plan(Wanted::FastReload, true), Err(Refused::NoSpare));
        // An empty one is no spare, and one with less is not fuller.
        bench.spare(0, 0);
        assert_eq!(bench.plan(Wanted::Reload, true), Err(Refused::NoSpare));
        bench.spare(1, 12);
        assert_eq!(bench.plan(Wanted::Reload, true), Err(Refused::NoFuller));
        // A magazine on the ground is not in reach of a reload.
        let old = bench.magazine;
        let mut hands = Hands {
            items: &mut bench.items,
            defs: &bench.defs,
            ground: &mut bench.ground,
            holder: WHO,
        };
        assert_eq!(take_off(&mut hands, bench.rifle, Off::Dropped), Ok(old));
        assert_eq!(
            bench.plan(Wanted::CheckMagazine, true),
            Err(Refused::NoMagazine)
        );
        // With the well empty the one with twelve goes in.
        let job = bench.plan(Wanted::Reload, true).unwrap();
        assert!(job.new.is_some_and(|new| rounds(&bench.items, new) == 12));
        // The chamber can be looked into with no magazine.
        assert!(bench.plan(Wanted::CheckChamber, true).is_ok());
        // Not a weapon.
        let pack = bench.pack;
        let asked = (Wanted::Reload, true);
        let view = bench.view();
        assert_eq!(
            plan(
                &bench.motion,
                &bench.tuning,
                &view,
                &bench.triggers,
                pack,
                asked
            ),
            Err(Refused::NotAWeapon)
        );
    }

    /// Cut short after any of its moments, a reload leaves every round
    /// and every magazine in the inventory and the weapon in a state
    /// that can be reloaded again.
    #[test]
    fn a_reload_cut_short_loses_nothing() {
        type Setup = fn(&mut Bench);
        let loaded: Setup = |bench| {
            bench.ask(Ask::Charge);
            bench.shoot();
        };
        let dry: Setup = |bench| {
            bench
                .items
                .feed(bench.magazine, |rounds| rounds.truncate(1));
            bench.ask(Ask::Charge);
            bench.shoot();
        };
        for (wanted, setup) in [
            (Wanted::Reload, loaded),
            (Wanted::FastReload, loaded),
            (Wanted::Reload, dry),
            (Wanted::FastReload, dry),
            (Wanted::CheckMagazine, loaded),
            (Wanted::CheckChamber, loaded),
        ] {
            let moments = {
                let mut bench = Bench::new();
                bench.spare(0, 30);
                setup(&mut bench);
                bench.plan(wanted, true).unwrap().moments.len()
            };
            for stop in 0..=moments {
                let when = format!("{wanted:?} cut after {stop} of {moments}");
                let mut bench = Bench::new();
                bench.spare(0, 30);
                bench.spare(1, 9);
                setup(&mut bench);
                let before = (bench.rounds(), bench.magazines().len());
                let chamber = bench.chamber();
                let mut job = bench.plan(wanted, true).unwrap();
                bench.run(&mut job, Some(stop));
                assert!(!job.broken, "{when}");
                assert_eq!((bench.rounds(), bench.magazines().len()), before, "{when}");
                bench.whole(&when);
                // The round in the chamber is thrown out by nothing.
                if matches!(chamber, Chamber::Live(_)) {
                    assert_eq!(bench.chamber(), chamber, "{when}");
                }
                assert_eq!(bench.thrown, 0, "{when}");
                // And the key does it again from there.
                match bench.plan(Wanted::Reload, true) {
                    Ok(mut again) => {
                        bench.run(&mut again, None);
                        assert!(!again.broken, "{when}");
                        assert!(bench.found().magazine.is_some(), "{when}");
                    }
                    Err(refused) => assert_eq!(refused, Refused::NoFuller, "{when}"),
                }
                assert_eq!((bench.rounds(), bench.magazines().len()), before, "{when}");
                bench.whole(&when);
            }
        }
    }

    /// The two checks: the magazine's rounds are counted and it never
    /// leaves the weapon; the chamber is looked into and the round in
    /// it stays there.
    #[test]
    fn the_checks_look_and_change_nothing() {
        let mut bench = Bench::new();
        bench.ask(Ask::Charge);
        bench.shoot();
        bench.did.clear();
        let magazine = bench.magazine;
        bench.items.set_known(magazine, Known::Unknown);
        bench.items.set_known(bench.rifle, Known::Unknown);
        let before = bench.rounds();
        let mut job = bench.plan(Wanted::CheckMagazine, true).unwrap();
        let told = bench.run(&mut job, None);
        assert_eq!(
            without_plays(&told),
            [Told::Out(magazine), Told::In(magazine)]
        );
        assert_eq!(
            bench.items.get(magazine).unwrap().known,
            Known::Counted {
                rounds: 28,
                since: 0
            }
        );
        assert_eq!(bench.found().magazine, Some(magazine));
        assert_eq!(bench.items.get(bench.rifle).unwrap().known, Known::Unknown);
        bench.whole("after a magazine check");

        let chamber = bench.chamber();
        let mut job = bench.plan(Wanted::CheckChamber, true).unwrap();
        let told = bench.run(&mut job, None);
        assert_eq!(without_plays(&told), [Told::Looked]);
        assert!(bench.did.is_empty(), "the action was asked nothing");
        assert_eq!(bench.chamber(), chamber);
        assert_eq!(bench.rounds(), before);
        assert_ne!(bench.items.get(bench.rifle).unwrap().known, Known::Unknown);
        bench.whole("after a chamber check");
    }

    /// A double feed that is known is cleared by the reload key: the
    /// magazine out, a round thrown clear at each of two pulls, the
    /// same magazine in again and the handle once more. The fast key
    /// lets the magazine fall and takes the fullest other.
    #[test]
    fn a_known_double_feed_is_cleared_by_the_reload_key() {
        for fast in [false, true] {
            let mut bench = Bench::new();
            let spare = bench.spare(0, 30);
            bench.double_feed();
            let old = bench.magazine;
            let before = bench.rounds();
            let wanted = if fast {
                Wanted::FastReload
            } else {
                Wanted::Reload
            };
            let mut job = bench.plan(wanted, true).unwrap();
            assert_eq!(job.kind, Kind::Clear { fast });
            let told = bench.run(&mut job, None);
            assert!(!job.broken && job.free);
            let pulls = [Told::Ask(Ask::PullBack), Told::Ask(Ask::LetGo)];
            let goes_in = if fast { spare } else { old };
            let mut wanted = vec![Told::Out(old)];
            if fast {
                wanted.push(Told::Dropped(old));
            }
            wanted.extend(pulls.iter().cloned());
            wanted.extend(pulls.iter().cloned());
            if fast {
                wanted.push(Told::Drawn(spare));
            }
            wanted.push(Told::In(goes_in));
            wanted.extend(pulls.iter().cloned());
            assert_eq!(without_plays(&told), wanted, "fast {fast}");
            assert_eq!(plays(&told), 5);
            // Two rounds on the ground, the stoppage cleared, a round in
            // the chamber: as many rounds as there were.
            assert_eq!(bench.thrown, 2);
            let cleared = Did::Cleared(Malfunction::DoubleFeed);
            assert_eq!(bench.did.iter().filter(|did| **did == cleared).count(), 1);
            let found = bench.found();
            assert_eq!((found.stopped, found.wedged), (None, 0));
            assert_eq!(found.magazine, Some(goes_in));
            assert_eq!(found.bolt, Bolt::Forward);
            assert!(matches!(bench.chamber(), Chamber::Live(_)));
            assert_eq!(bench.rounds(), before, "fast {fast}");
            assert_eq!(fast, bench.items.drops.contains(&(old, WHO)));
            bench.whole("after clearing");
        }
    }

    /// One that is not known has its magazine changed like any other,
    /// and is still there.
    #[test]
    fn an_unknown_double_feed_is_only_reloaded() {
        let mut bench = Bench::new();
        let spare = bench.spare(0, 30);
        bench.double_feed();
        let before = bench.rounds();
        let mut job = bench.plan(Wanted::Reload, false).unwrap();
        assert_eq!(job.kind, Kind::Reload { fast: false });
        let told = bench.run(&mut job, None);
        assert!(!told.iter().any(|told| matches!(told, Told::Ask(_))));
        let found = bench.found();
        assert_eq!(found.stopped, Some(Malfunction::DoubleFeed));
        assert_eq!((found.wedged, found.magazine), (2, Some(spare)));
        assert_eq!(bench.rounds(), before);
        bench.whole("after a reload on a double feed");
        // Looked into, it is cleared from there.
        let mut job = bench.plan(Wanted::Reload, true).unwrap();
        assert_eq!(job.kind, Kind::Clear { fast: false });
        bench.run(&mut job, None);
        assert_eq!(bench.found().stopped, None);
        assert_eq!(bench.rounds(), before);
    }

    /// Cut short after any of its moments, the clearing leaves a state
    /// W6 knows: the magazine in and two rounds under the bolt, or the
    /// magazine off with two, one or none; no round is lost or made.
    /// The key then ends it from there.
    #[test]
    fn clearing_cut_short_leaves_a_stoppage_that_is_known() {
        for fast in [false, true] {
            let wanted = if fast {
                Wanted::FastReload
            } else {
                Wanted::Reload
            };
            let moments = {
                let mut bench = Bench::new();
                bench.spare(0, 30);
                bench.double_feed();
                bench.plan(wanted, true).unwrap().moments.len()
            };
            let mut seen = std::collections::BTreeSet::new();
            for stop in 0..=moments {
                let when = format!("clearing (fast {fast}) cut after {stop} of {moments}");
                let mut bench = Bench::new();
                bench.spare(0, 30);
                bench.double_feed();
                let before = (bench.rounds(), bench.magazines().len());
                let mut job = bench.plan(wanted, true).unwrap();
                bench.run(&mut job, Some(stop));
                assert!(!job.broken, "{when}");
                assert_eq!((bench.rounds(), bench.magazines().len()), before, "{when}");
                bench.whole(&when);
                let found = bench.found();
                seen.insert((found.magazine.is_some(), found.wedged));
                // With the magazine in and rounds wedged nothing moves.
                if found.magazine.is_some() && found.wedged > 0 {
                    assert_eq!(found.wedged, 2, "{when}");
                    assert_eq!(
                        bench.ask(Ask::Charge),
                        [Did::Stuck(Malfunction::DoubleFeed)],
                        "{when}"
                    );
                }
                // The key again: cleared, or (cleared already) reloaded.
                match bench.plan(Wanted::Reload, true) {
                    Ok(mut again) => {
                        bench.run(&mut again, None);
                        assert!(!again.broken, "{when}");
                    }
                    // Cleared already, with the only other magazine in.
                    Err(refused) => assert!(
                        matches!(refused, Refused::NoFuller | Refused::NoSpare),
                        "{when}: {refused:?}"
                    ),
                }
                let found = bench.found();
                assert_eq!((found.stopped, found.wedged), (None, 0), "{when}");
                assert!(found.magazine.is_some(), "{when}");
                assert_eq!((bench.rounds(), bench.magazines().len()), before, "{when}");
                bench.whole(&when);
            }
            // Each state of the handoff was passed through.
            for state in [(true, 2), (false, 2), (false, 1), (false, 0), (true, 0)] {
                assert!(seen.contains(&state), "fast {fast}: never {state:?}");
            }
        }
    }

    /// A stoppage that a pull of the handle clears is found by the
    /// chamber check and left as it is; the handle then clears it.
    #[test]
    fn a_chamber_check_leaves_the_stoppage() {
        let mut bench = Bench::new();
        bench.ask(Ask::Charge);
        bench.kept.of(bench.rifle, AIR).force = Some(Malfunction::Stovepipe);
        bench.shoot();
        assert_eq!(bench.found().stopped, Some(Malfunction::Stovepipe));
        let (chamber, before) = (bench.chamber(), bench.rounds());
        bench.did.clear();
        let mut job = bench.plan(Wanted::CheckChamber, false).unwrap();
        let told = bench.run(&mut job, None);
        assert_eq!(without_plays(&told), [Told::Looked]);
        assert!(bench.did.is_empty());
        assert_eq!(bench.found().stopped, Some(Malfunction::Stovepipe));
        assert_eq!((bench.chamber(), bench.rounds()), (chamber, before));
        // The Charge key's two asks, as its take has them.
        bench.ask(Ask::PullBack);
        bench.ask(Ask::LetGo);
        assert!(bench.did.contains(&Did::Cleared(Malfunction::Stovepipe)));
        assert_eq!(bench.found().stopped, None);
    }

    /// How far the takes draw the bolt, as a share of its travel
    /// (`cargo test the_takes_draw_the_bolt -- --nocapture`). `Cycle`
    /// draws it all the way, from where any stoppage holds it; the bolt
    /// follows the hand from the moment the hand has it further back
    /// than the stoppage does, which is before the take's `rear`.
    #[test]
    fn the_takes_draw_the_bolt() {
        use crate::{inventory::defs::weapon::Motion, weapon::held::Handling};
        let bench = Bench::new();
        let Some(handling) = Handling::from_repository(&bench.motion) else {
            eprintln!("skipped: the takes' parts are not on disk (git lfs pull)");
            return;
        };
        let of = bench.defs.get(bench.items.get(bench.rifle).unwrap().def);
        let bolt = &of.weapon.as_ref().unwrap().action.as_ref().unwrap().bolt;
        let (part, state, _) =
            fitting::find_state(&bench.items, &bench.defs, bench.rifle, bolt).unwrap();
        let part = bench.defs.get(bench.items.get(part).unwrap().def);
        let Motion::Slide { nodes, travel, .. } = &part.states()[usize::from(state)].motion else {
            panic!("the bolt does not slide");
        };
        let rig = bench.defs.rig_of(part).unwrap();
        let travel = Vec3::from(*travel);
        // The share of its travel the bolt's first node is drawn at a
        // moment of a take.
        let drawn = |take: TakeId, seconds: f32| -> Option<f32> {
            let share = crate::character::animation::rifle::layer::Share {
                take,
                weight: 1.0,
                time: seconds,
            };
            let parts = handling.parts(&bench.motion, &[share]);
            let (_, node) = parts
                .iter()
                .find(|(name, _)| nodes.iter().any(|n| n == name))?;
            let rest = rig.nodes[rig.node(&nodes[0])?].rest.translation;
            Some((node.translation? - rest).dot(travel) / travel.length_squared())
        };
        let faults = &bench.wear.faults;
        for name in [CYCLE, CHAMBER_CHECK] {
            let id = bench.motion.find(name).unwrap();
            let take = bench.motion.get(id);
            let (mut most, mut when) = (0.0_f32, 0.0);
            for frame in 0..=(take.duration * 120.0) as usize {
                let seconds = frame as f32 / 120.0;
                let share = drawn(id, seconds).unwrap_or(0.0);
                if share > most {
                    (most, when) = (share, seconds);
                }
            }
            let rear = event(take, REAR).unwrap();
            println!(
                "{name}: the bolt is drawn at most {most:.2} of its travel, at {when:.2} s \
                 (rear {rear:.2} s: {:.2})",
                drawn(id, rear).unwrap_or(0.0)
            );
            if name == CYCLE {
                assert!(most > 0.95, "{most}");
                for kind in [
                    Malfunction::Stovepipe,
                    Malfunction::FailureToFeed,
                    Malfunction::DoubleFeed,
                ] {
                    let held = faults.bolt_share(kind).unwrap();
                    let rest = Vec3::ZERO;
                    let past = |seconds: f32| {
                        let taken = travel * drawn(id, seconds).unwrap_or(0.0);
                        super::super::stuck::drawn_past(rest, travel * held, taken)
                    };
                    // Held by the stoppage as the take starts and the
                    // hand's by the time the bolt is at the rear, where
                    // the case leaves.
                    assert!(!past(0.0), "{kind:?}");
                    assert!(past(rear), "{kind:?}");
                    let first = (0..=(rear * 120.0) as usize)
                        .map(|frame| frame as f32 / 120.0)
                        .find(|seconds| past(*seconds))
                        .unwrap();
                    println!("    {kind:?} (held at {held:.2}): the hand has it from {first:.2} s");
                }
            }
        }
        // The case of a stovepipe leaves at the take's eject, which is
        // the moment the handle is asked back.
        let cycle = bench.motion.get(bench.motion.find(CYCLE).unwrap());
        assert_eq!(event(cycle, "eject"), event(cycle, REAR));
    }
}
