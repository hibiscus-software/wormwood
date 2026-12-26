/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a hand does to a weapon and to its ammunition: each message of
//! the weapon's, and each thing seen of the items, as the sound the
//! weapon's data gives it (`Cue`).
//!
//! Sounds made at the weapon come from where it is; sounds made in the
//! Gear screen (a round into a magazine, a part going on) have no place
//! and are heard as the interface's are.
//!
//! Nothing tells of a part fitted or removed or of a carton opened:
//! both are read off the items, as they were a frame ago against as
//! they are now.

use bevy::{ecs::system::SystemParam, platform::collections::HashMap, prelude::*};

use crate::{
    audio::{
        engine::{Ear, amp},
        vehicle::cabin::{Cabs, OPEN_HZ},
    },
    inventory::{
        Definitions, Items,
        ammo::Work,
        instance::{ItemId, Location, WeaponSlot},
    },
    player::{Footstep, Player, interact::PLAYER_HOLDER, rounds::Handling},
    weapon::{
        AimEnded, AimStarted, FireModeChanged, RoundLoaded, RoundUnloaded, WeaponPartMoved,
        WeaponRaised, WeaponSlung,
        action::Malfunction,
        faults::{WeaponStopped, WeaponUnfit},
        fire::{Ask as Asked, BoltLockedBack, BoltReleased, DryFire, WorkAction},
        reload::{MagazineDropped, MagazineIn, MagazineOut, PouchDrawn, PouchStowed},
    },
};

use super::{
    WeaponAudio, Whereabouts,
    book::{Ask, Book, Group},
    bullets::placed,
    data::{Cue, MixTuning, Use, WeaponSounds},
    shot::{crunches, sounds_of},
};

/// A trigger pressed this long ago or less is the press a stopped
/// weapon answers, seconds.
const PRESSED_WITHIN: f32 = 0.25;
/// A weapon too worn to fire clicks once a press: not again within
/// this, seconds.
const UNFIT_EVERY: f32 = 0.15;
/// More parts than this changing place in one frame is a weapon put
/// together or taken apart whole, which is heard as one part.
const PARTS_AT_ONCE: usize = 3;
/// Metres over a step that the rifle's rattle is heard from.
const RATTLE_UP: f32 = 1.1;

/// What a stoppage, or a press on a stopped weapon, is heard as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StoppedSound {
    pub cue: Cue,
    pub gain_db: f32,
    /// Seconds from now.
    pub after: f32,
}

/// The sound of a `WeaponStopped`. As it happens (`again` false): the
/// bolt stopping short, or the hammer falling on nothing that fires,
/// which is not played twice where a dry fire was told as well. Told
/// again: the trigger's click if it was a press and the trigger of that
/// stoppage still clicks; a pull that did not clear it is the charging
/// handle's own sounds and nothing else.
pub fn stopped_sound(
    mix: &MixTuning,
    kind: Malfunction,
    again: bool,
    pressed: bool,
    dry_fired: bool,
) -> Option<StoppedSound> {
    let rules = &mix.stoppage;
    if again {
        let clicks = rules
            .clicks_again
            .iter()
            .any(|name| *name == format!("{kind:?}"));
        return (pressed && clicks).then_some(StoppedSound {
            cue: Cue::DryFire,
            gain_db: rules.again_db,
            after: 0.0,
        });
    }
    if crunches(kind) {
        return Some(StoppedSound {
            cue: Cue::Stoppage,
            gain_db: 0.0,
            after: 0.0,
        });
    }
    // A misfire is the hammer's own fall; the other two are found by
    // the hammer of the shot that does not come.
    let after = if kind == Malfunction::Misfire {
        0.0
    } else {
        rules.after_s
    };
    (!dry_fired).then_some(StoppedSound {
        cue: Cue::DryFire,
        gain_db: 0.0,
        after,
    })
}

/// The cue of a weapon coming up from a slot.
pub fn raised_cue(slot: WeaponSlot) -> Cue {
    match slot {
        WeaponSlot::Sling => Cue::Raised,
        WeaponSlot::Back => Cue::FromBack,
    }
}

/// The cue of a weapon going back to a slot.
pub fn slung_cue(slot: WeaponSlot) -> Cue {
    match slot {
        WeaponSlot::Sling => Cue::Lowered,
        WeaponSlot::Back => Cue::ToBack,
    }
}

/// The cue of something on a weapon moving, if it has one.
pub fn moved_cue(sounds: &WeaponSounds, what: &str, to: &str) -> Option<Cue> {
    sounds
        .moved
        .iter()
        .find(|moved| moved.what == what && moved.to.as_deref().is_none_or(|place| place == to))
        .map(|moved| moved.cue)
}

/// Whether the `count`th round of a job (from 1) has a sound, and
/// whether it is a clip's: rounds on clips of `clip` go in a clip at a
/// time, heard once as each clip starts.
pub fn round_in(clip: Option<u16>, count: u16) -> Option<bool> {
    match clip {
        Some(clip) if clip > 1 => (count.max(1) - 1).is_multiple_of(clip).then_some(true),
        _ => Some(false),
    }
}

/// What the items were a frame ago: for each, what it was fitted to and
/// whether it was opened.
pub type Seen = HashMap<ItemId, (Option<ItemId>, bool)>;

/// Something seen to have happened to an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Fitted(ItemId),
    Removed(ItemId),
    Opened(ItemId),
}

/// What changed between `seen` and the items as they are, and `seen`
/// brought up to them. An item that is new is not a change: it was made
/// as it is.
pub fn changes(seen: &mut Seen, items: &Items) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut now = Seen::default();
    for item in items.iter() {
        let fitted = match item.loc {
            Location::Fitted { parent, .. } => Some(parent),
            _ => None,
        };
        if let Some((was, opened)) = seen.get(&item.id) {
            match (was, fitted) {
                (was, Some(to)) if *was != Some(to) => changes.push(Change::Fitted(item.id)),
                (Some(_), None) => changes.push(Change::Removed(item.id)),
                _ => {}
            }
            if item.opened && !opened {
                changes.push(Change::Opened(item.id));
            }
        }
        now.insert(item.id, (fitted, item.opened));
    }
    *seen = now;
    changes.sort_by_key(|change| match change {
        Change::Fitted(id) | Change::Removed(id) | Change::Opened(id) => *id,
    });
    changes
}

/// The changes that no message told of: a magazine that the hands of
/// a reload took off or seated has its own sound (`magazines`), and is
/// not heard again as a part.
pub fn untold(changes: Vec<Change>, told: &[ItemId]) -> Vec<Change> {
    changes
        .into_iter()
        .filter(|change| match change {
            Change::Fitted(id) | Change::Removed(id) => !told.contains(id),
            Change::Opened(_) => true,
        })
        .collect()
}

/// Every message a weapon's handling is heard by.
#[derive(SystemParam)]
pub(super) struct Told<'w, 's> {
    dry: MessageReader<'w, 's, DryFire>,
    mode: MessageReader<'w, 's, FireModeChanged>,
    work: MessageReader<'w, 's, WorkAction>,
    locked: MessageReader<'w, 's, BoltLockedBack>,
    released: MessageReader<'w, 's, BoltReleased>,
    moved: MessageReader<'w, 's, WeaponPartMoved>,
    raised: MessageReader<'w, 's, WeaponRaised>,
    slung: MessageReader<'w, 's, WeaponSlung>,
    aim: MessageReader<'w, 's, AimStarted>,
    lowered: MessageReader<'w, 's, AimEnded>,
    stopped: MessageReader<'w, 's, WeaponStopped>,
    unfit: MessageReader<'w, 's, WeaponUnfit>,
    steps: MessageReader<'w, 's, Footstep>,
}

/// What the handling remembers from frame to frame.
#[derive(Default)]
pub(super) struct Memory {
    /// When each weapon's trigger was last pressed.
    pressed: HashMap<ItemId, f32>,
    /// When each weapon last clicked for being unfit.
    unfit: HashMap<ItemId, f32>,
}

/// Who asks, and for what they hear with.
#[derive(SystemParam)]
pub(super) struct Hands<'w, 's> {
    time: Res<'w, Time>,
    tuning: Res<'w, WeaponAudio>,
    ear: Res<'w, Ear>,
    items: Res<'w, Items>,
    defs: Res<'w, Definitions>,
    cabs: Cabs<'w, 's>,
    whereabouts: Whereabouts<'w, 's>,
    book: ResMut<'w, Book>,
}

impl Hands<'_, '_> {
    fn now(&self) -> f32 {
        self.time.elapsed_secs()
    }

    /// Asks for a use of a sound at a place, or at the listener with
    /// none, `gain_db` louder and `after` seconds later than it is.
    fn play(&mut self, used: &Use, at: Option<Vec3>, weapon: Option<ItemId>, more: (f32, f32)) {
        let (gain_db, after) = more;
        let hand = self.tuning.mix.hand;
        let ask = match (at, self.ear.0) {
            (Some(at), Some(ear)) => placed(
                &self.tuning,
                &self.cabs,
                ear,
                (used, Group::Hand),
                at,
                (hand.reference_m, hand.reach_m),
            ),
            (Some(_), None) => None,
            (None, _) => self.tuning.sound(&used.sound).map(|sound| Ask {
                sound,
                group: Group::Hand,
                weapon: None,
                at: None,
                reference: hand.reference_m,
                gain: amp(used.gain_db),
                cutoff_hz: OPEN_HZ,
                delay: 0.0,
                distance: 0.0,
                variation: self.tuning.mix.hand_variation,
            }),
        };
        if let Some(mut ask) = ask {
            ask.weapon = weapon;
            ask.gain *= amp(gain_db);
            ask.delay += after;
            let now = self.now();
            self.book.ask(now, ask);
        }
    }

    /// Asks for a weapon's cue, at the weapon.
    pub(super) fn cue(&mut self, weapon: ItemId, cue: Cue, more: (f32, f32)) {
        let used = sounds_of(&self.tuning, &self.items, &self.defs, weapon)
            .and_then(|sounds| sounds.cues.get(&cue))
            .cloned();
        let at = self.whereabouts.of(weapon);
        if let (Some(used), Some(at)) = (used, at) {
            self.play(&used, Some(at), Some(weapon), more);
        }
    }
}

/// The sounds of what was done to the weapons this frame.
pub(super) fn said(mut hands: Hands, mut told: Told, mut memory: Local<Memory>) {
    let now = hands.now();
    let none = (0.0, 0.0);
    let dry: Vec<ItemId> = told.dry.read().map(|dry| dry.weapon).collect();
    for weapon in &dry {
        hands.cue(*weapon, Cue::DryFire, none);
    }
    for changed in told.mode.read() {
        hands.cue(changed.weapon, Cue::FireModeChanged, none);
    }
    for WorkAction { weapon, ask } in told.work.read().copied() {
        // The action hears only what is asked of a weapon in the hands.
        let in_hands = hands
            .items
            .get(weapon)
            .is_some_and(|item| matches!(item.loc, Location::Raised(..)));
        if !in_hands {
            continue;
        }
        let gap = hands.tuning.mix.charge_gap_s;
        match ask {
            Asked::Press => {
                memory.pressed.insert(weapon, now);
            }
            Asked::PullBack => hands.cue(weapon, Cue::PullBack, none),
            Asked::LetGo => hands.cue(weapon, Cue::LetGo, none),
            Asked::Charge => {
                hands.cue(weapon, Cue::PullBack, none);
                hands.cue(weapon, Cue::LetGo, (0.0, gap));
            }
            Asked::Release | Asked::BoltRelease => {}
        }
    }
    for locked in told.locked.read() {
        hands.cue(locked.weapon, Cue::BoltLockedBack, none);
    }
    for released in told.released.read() {
        hands.cue(released.weapon, Cue::BoltReleased, none);
    }
    for moved in told.moved.read() {
        let cue = sounds_of(&hands.tuning, &hands.items, &hands.defs, moved.weapon)
            .and_then(|sounds| moved_cue(sounds, &moved.what, &moved.to));
        if let Some(cue) = cue {
            hands.cue(moved.weapon, cue, none);
        }
    }
    for raised in told.raised.read() {
        hands.cue(raised.weapon, raised_cue(raised.slot), none);
    }
    for slung in told.slung.read() {
        hands.cue(slung.weapon, slung_cue(slung.slot), none);
    }
    for aim in told.aim.read() {
        hands.cue(aim.weapon, Cue::AimStarted, none);
    }
    for aim in told.lowered.read() {
        hands.cue(aim.weapon, Cue::AimEnded, none);
    }
    for stopped in told.stopped.read() {
        let pressed = memory
            .pressed
            .get(&stopped.weapon)
            .is_some_and(|at| now - at <= PRESSED_WITHIN);
        let sound = stopped_sound(
            &hands.tuning.mix,
            stopped.kind,
            stopped.again,
            pressed,
            dry.contains(&stopped.weapon),
        );
        if let Some(sound) = sound {
            hands.cue(stopped.weapon, sound.cue, (sound.gain_db, sound.after));
        }
        if stopped.again {
            // One press, one click.
            memory.pressed.remove(&stopped.weapon);
        }
    }
    for unfit in told.unfit.read() {
        let lately = memory
            .unfit
            .get(&unfit.weapon)
            .is_some_and(|at| now - at < UNFIT_EVERY);
        if !lately {
            memory.unfit.insert(unfit.weapon, now);
            let quieter = hands.tuning.mix.stoppage.unfit_db;
            hands.cue(unfit.weapon, Cue::DryFire, (quieter, 0.0));
        }
    }
    // The rifle's rattle under a step at a run.
    let fast = hands.tuning.mix.rattle_above_ms;
    for step in told.steps.read().filter(|step| step.speed >= fast) {
        let Some((weapon, _)) = hands.items.raised(PLAYER_HOLDER) else {
            continue;
        };
        let used = sounds_of(&hands.tuning, &hands.items, &hands.defs, weapon)
            .and_then(|sounds| sounds.cues.get(&Cue::Rattle))
            .cloned();
        if let Some(used) = used {
            hands.play(
                &used,
                Some(step.at + Vec3::Y * RATTLE_UP),
                Some(weapon),
                none,
            );
        }
    }
}

/// The job whose rounds are being counted: its magazine, what it takes
/// them from, the clips they are on, and how many have gone in.
type Counting = Option<(ItemId, ItemId, Option<u16>, u16)>;

/// Rounds into a magazine and out of one, by hand: no place, as the
/// Gear screen's sounds have none. From a carton whose rounds are on
/// clips, a clip at a time.
pub(super) fn rounds(
    mut hands: Hands,
    (mut loaded, mut unloaded): (MessageReader<RoundLoaded>, MessageReader<RoundUnloaded>),
    player: Query<&Handling, With<Player>>,
    mut counting: Local<Counting>,
) {
    let job = player.iter().next().and_then(|handling| handling.0);
    let load = job.and_then(|job| match job.work {
        Work::Load { magazine, source } => Some((magazine, source)),
        Work::Unload { .. } => None,
    });
    for round in loaded.read() {
        let count = match (*counting, load) {
            (Some((magazine, source, clip, count)), _)
                if magazine == round.magazine
                    && load.is_none_or(|(to, from)| to == magazine && from == source) =>
            {
                (magazine, source, clip, count + 1)
            }
            (_, Some((magazine, source))) if magazine == round.magazine => {
                let clip = hands
                    .items
                    .get(source)
                    .and_then(|item| hands.defs.get(item.def).carton.as_ref())
                    .and_then(|carton| carton.clip);
                (magazine, source, clip, 1)
            }
            _ => (round.magazine, round.magazine, None, 1),
        };
        *counting = Some(count);
        let used = match round_in(count.2, count.3) {
            Some(true) => hands.tuning.common.clip.clone(),
            Some(false) => hands.tuning.common.round_in.clone(),
            None => continue,
        };
        hands.play(&used, None, None, (0.0, 0.0));
    }
    if job.is_none() {
        *counting = None;
    }
    for _ in unloaded.read() {
        let used = hands.tuning.common.round_out.clone();
        hands.play(&used, None, None, (0.0, 0.0));
    }
}

/// The magazine in the hands of a reload, a check or a clearing
/// (handoff W4b), at the weapon: out of the well and into it, let
/// fall, and the pouch it goes to and comes from.
pub(super) fn magazines(
    mut hands: Hands,
    (mut out, mut seated, mut dropped): (
        MessageReader<MagazineOut>,
        MessageReader<MagazineIn>,
        MessageReader<MagazineDropped>,
    ),
    (mut stowed, mut drawn): (MessageReader<PouchStowed>, MessageReader<PouchDrawn>),
) {
    let none = (0.0, 0.0);
    for told in out.read() {
        hands.cue(told.weapon, Cue::MagazineOut, none);
    }
    for told in seated.read() {
        hands.cue(told.weapon, Cue::MagazineIn, none);
    }
    for told in dropped.read() {
        hands.cue(told.weapon, Cue::MagazineDropped, none);
    }
    // The pouch is heard where the weapon in the hands is.
    let pouches = stowed
        .read()
        .map(|told| (told.holder, Cue::PouchStowed))
        .chain(drawn.read().map(|told| (told.holder, Cue::PouchDrawn)))
        .collect::<Vec<_>>();
    for (holder, cue) in pouches {
        if let Some((weapon, _)) = hands.items.raised(holder) {
            hands.cue(weapon, cue, none);
        }
    }
}

/// Parts going on and coming off, and cartons opened: read off the
/// items, and without a place.
pub(super) fn parts(
    mut hands: Hands,
    (mut out, mut seated): (MessageReader<MagazineOut>, MessageReader<MagazineIn>),
    mut seen: Local<Seen>,
    mut begun: Local<bool>,
) {
    let told: Vec<ItemId> = out
        .read()
        .map(|told| told.magazine)
        .chain(seated.read().map(|told| told.magazine))
        .collect();
    if !hands.items.is_changed() && *begun {
        return;
    }
    *begun = true;
    let changed = untold(changes(&mut seen, &hands.items), &told);
    let whole = changed
        .iter()
        .filter(|change| !matches!(change, Change::Opened(_)))
        .count()
        > PARTS_AT_ONCE;
    let mut fitted = 0;
    for change in changed {
        let (id, on) = match change {
            Change::Opened(_) => {
                let used = hands.tuning.common.carton.clone();
                hands.play(&used, None, None, (0.0, 0.0));
                continue;
            }
            Change::Fitted(id) => (id, true),
            Change::Removed(id) => (id, false),
        };
        fitted += 1;
        if whole && fitted > 1 {
            continue;
        }
        let Some(item) = hands.items.get(id) else {
            continue;
        };
        let name = hands.defs.get(item.def).id.as_str();
        let part = hands.tuning.parts.get(name).unwrap_or(&hands.tuning.part);
        let used = if on { &part.fitted } else { &part.removed }.clone();
        hands.play(&used, None, None, (0.0, 0.0));
    }
}
