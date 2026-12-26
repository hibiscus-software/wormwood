/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player's weapons (handoff W3): which of the two carried ones is
//! up in the hands, and when.
//!
//! The keys of the sling and of the back bring that slot's weapon up, or
//! put it away if it is the one that is up. One weapon is up at most: the
//! other slot's key puts this one away first. A weapon that lacks a part
//! it needs can hang in a slot but does not come up, and the HUD says
//! what it lacks.
//!
//! What else the hands do is decided here and nowhere else
//! ([`hands_busy`]): carrying something in both hands, stooping to pick a
//! thing up, using an item, working on a vehicle and sitting in a seat
//! all sling the weapon, and it comes up again by itself when they end,
//! unless the player put it away or asked for the other one meanwhile.
//!
//! The aim button brings the weapon that is up to the eye ([`aim`]):
//! held, or a toggle by `Settings.controls.aim_toggle`. Sprinting and
//! being off the ground lower it again, and it does not come up until
//! they are over.
//!
//! Two keys work a part of the weapon that is up ([`work_parts`]): the
//! stock is folded and drawn out. (The folding sights are not worked:
//! they stand while no optic is fitted, `weapon::sights`.) The left hand goes to the part, the part moves by its
//! own clip while the hand is there, and the hand comes back. Which
//! state a key steps and where the hand goes is data (`handled` in
//! `items/weapons.ron`). A part further than the arm has the rifle come
//! to the hand (`weapon::reach`, handoff W3a); at the eye that would
//! take the sights off the view, so the weapon is lowered to the ready
//! first and stays there until the hand is back.
//!
//! A weapon on its way to the hands and back from them has a take of
//! the body with it ([`play_way`], handoff 12c): `Raise` and `Lower`
//! for the one on the sling, `FromBack` and `ToBack` for the one on
//! the back. The takes are started by the messages the change of
//! weapons already writes; how long the weapon is on its way is still
//! `bring_up_s` and `put_away_s`, and it goes between where it is worn
//! and where the take has it in the hands.
//!
//! The fire mode key steps the selector of the weapon that is up
//! ([`select`]): Safe, Semi, Auto and round again. From Safe to Semi the
//! right hand plays the `SafeOff` take and the lever turns at the take's
//! own moment; for the other steps the thumb goes to the lever and back
//! over the same time (`HP_ThumbSafety`). A new weapon is on Safe.
//!
//! The body shows it ([`show`]): it bears the holder's weapons
//! (`weapon::held`), and its rifle layer is in the holds the weapon in
//! its hands asks for (`weapon::aim::holds`).

pub mod reload;
pub mod state;
pub mod stoppage;

use bevy::{math::Affine3A, prelude::*};

use super::{
    CharacterState, Eye, Locomotion, LocomotionState, Movement, Player, PlayerLook, Posture,
    Stance, body::PlayerBody, camera::CameraMode, carry::Carrying, interact::Interact,
    movement::SightBase, seat::Seated, vitals::VitalsRules, vitals::needs::Vitals,
    vitals::using::UseSaid, vitals::using::Using,
};
use crate::{
    character::{
        animation::rifle::{PlayAs, RifleDrive, RifleMotion, WantsRifle},
        debug::rifle::RifleReview,
        model::{Character, CharacterLibrary},
    },
    core::Settings,
    input::{Actions, PointerFree},
    inventory::{
        Definitions, Items,
        defs::weapon::{FireMode, PartKey},
        fitting,
        instance::{Holder, ItemId, WeaponSlot},
        model::{Assembly, contact_of},
        placement::Reject,
        storage::Ground,
    },
    weapon::Corrections,
    weapon::sway::{Sway, SwayTuning, Unsteady},
    weapon::{
        AimEnded, AimStarted, FireModeChanged, WeaponRaised, WeaponSlung,
        aim::{
            AimBlend, AimTuning, AimView, BARE_BLEND_S, SightLine, at_a_sprint, holds, with_bare,
        },
        carry::{CarryTuning, ease},
        fire::{self, Ask, Triggers, WorkAction},
        grip::{GripShift, LeftReach, SelectorThumb, TriggerFinger},
        heat::Air,
        held::{Bearer, HeldRifle},
        muzzle::MuzzleBlock,
        reach::ToHand,
        recoil::{Hold, Kicked},
        reload::{self as handling, HandlingTuning, ReloadHands},
        trigger::{Free, Pull, TriggerHand},
        wear::{Kept, WearTuning, Wearing},
    },
};

/// What the player's hands are to do with the weapons, between frames.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
#[require(
    AimBlend,
    PartHands,
    SelectorHands,
    ChargeHands,
    ReloadHands,
    TriggerHand,
    Sway,
    state::WeaponState
)]
pub struct WeaponHands {
    /// The slot whose weapon was slung for something else the hands had
    /// to do: it comes up again when they are free.
    pub resume: Option<WeaponSlot>,
    /// The slot whose weapon was asked for while another was still on
    /// its way down.
    pub queued: Option<WeaponSlot>,
    /// Seconds until the hands have finished bringing a weapon up or
    /// putting one away.
    pub settle: f32,
}

/// What became of the weapons this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Raised(ItemId, WeaponSlot),
    /// Put away; `true` if something else the hands had to do did it.
    Slung(ItemId, WeaponSlot, bool),
    Refused(Reject),
}

/// Whether the hands are at something a weapon cannot be held through.
/// Every such thing is named here and nowhere else.
pub fn hands_busy(carrying: &Carrying, interact: &Interact, using: &Using, seated: bool) -> bool {
    Jobs {
        carrying: carrying.0.is_some(),
        picking_up: interact.pick_up.is_some(),
        working: interact.work.is_some(),
        using: using.0.is_some(),
        seated,
    }
    .busy()
}

/// The jobs that take both hands, each going on or not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Jobs {
    /// Something is carried in both hands.
    pub carrying: bool,
    /// The body stoops to pick something up.
    pub picking_up: bool,
    /// Work on a vehicle's parts.
    pub working: bool,
    /// An item is being used (eaten, drunk, bandaged with).
    pub using: bool,
    /// In a vehicle's seat.
    pub seated: bool,
}

impl Jobs {
    pub fn busy(self) -> bool {
        self.carrying || self.picking_up || self.working || self.using || self.seated
    }
}

/// Takes the weapon of a slot up, if there is one and it is whole.
fn try_raise(
    items: &mut Items,
    defs: &Definitions,
    holder: Holder,
    slot: WeaponSlot,
) -> Result<ItemId, Reject> {
    let id = items.in_slot(holder, slot).ok_or(Reject::NoWeapon)?;
    if fitting::incomplete(items, defs, id) {
        return Err(Reject::Incomplete);
    }
    if items.in_hands(holder).is_some() {
        return Err(Reject::HandsBusy);
    }
    items.raise(holder, slot).ok_or(Reject::HandsBusy)
}

/// One frame of the hands: `key` is the slot whose key was pressed,
/// `busy` whether they are at something else ([`hands_busy`]).
pub fn decide(
    items: &mut Items,
    defs: &Definitions,
    holder: Holder,
    hands: &mut WeaponHands,
    tuning: &CarryTuning,
    (busy, key, dt): (bool, Option<WeaponSlot>, f32),
) -> Vec<Change> {
    let mut out = Vec::new();
    hands.settle = (hands.settle - dt).max(0.0);
    let up = items.raised(holder);
    let mut sling = |items: &mut Items, hands: &mut WeaponHands, forced: bool| {
        if let Some((id, slot)) = items.sling(holder) {
            hands.settle = tuning.put_away_s;
            out.push(Change::Slung(id, slot, forced));
        }
    };
    // A weapon that has lost a part it needs while it was up (the Gear
    // screen's Modding window) is not held ready.
    if let Some((id, _)) = up
        && fitting::incomplete(items, defs, id)
    {
        sling(items, hands, true);
        (hands.queued, hands.resume) = (None, None);
        out.push(Change::Refused(Reject::Incomplete));
        return out;
    }
    if busy {
        hands.queued = None;
        if let Some((_, slot)) = up {
            sling(items, hands, true);
            hands.resume = Some(slot);
        }
        if key.is_some() {
            out.push(Change::Refused(Reject::HandsBusy));
        }
        return out;
    }
    if let Some(slot) = key {
        hands.resume = None;
        hands.queued = match up {
            // The key of the weapon that is up puts it away.
            Some((_, of)) => {
                sling(items, hands, false);
                (of != slot).then_some(slot)
            }
            None => Some(slot),
        };
    }
    let asked = hands.queued.is_some();
    if let Some(slot) = hands.queued.or(hands.resume)
        && hands.settle <= 0.0
        && items.raised(holder).is_none()
    {
        (hands.queued, hands.resume) = (None, None);
        match try_raise(items, defs, holder, slot) {
            Ok(id) => {
                hands.settle = tuning.bring_up_s;
                out.push(Change::Raised(id, slot));
            }
            // Coming up by itself it says nothing if it cannot.
            Err(reject) if asked => out.push(Change::Refused(reject)),
            Err(_) => {}
        }
    }
    out
}

/// Why a weapon is not whole, for the HUD: the first thing it lacks.
pub fn why_incomplete(items: &Items, defs: &Definitions, id: ItemId) -> String {
    let lacks = fitting::missing_required(items, defs, id)
        .first()
        .and_then(|slot| {
            let owner = items.get(slot.owner)?;
            Some(
                defs.get(owner.def).slots[usize::from(slot.slot)]
                    .label
                    .to_lowercase(),
            )
        });
    match lacks {
        Some(part) => format!("Weapon incomplete: no {part}"),
        None => Reject::Incomplete.text().to_owned(),
    }
}

type Hands<'a> = (
    &'a Holder,
    &'a mut WeaponHands,
    &'a Carrying,
    &'a Interact,
    &'a Using,
    Has<Seated>,
);

/// Reads the slot keys and keeps the shared-hands rule.
pub(super) fn handle(
    time: Res<Time>,
    actions: Res<Actions>,
    tuning: Res<CarryTuning>,
    defs: Res<Definitions>,
    mut items: ResMut<Items>,
    mut player: Single<Hands, With<Player>>,
    (mut said, mut raised, mut slung): (
        MessageWriter<UseSaid>,
        MessageWriter<WeaponRaised>,
        MessageWriter<WeaponSlung>,
    ),
) {
    let (holder, hands, carrying, interact, using, seated) = &mut *player;
    let holder = **holder;
    let key = if actions.weapon.sling {
        Some(WeaponSlot::Sling)
    } else if actions.weapon.back {
        Some(WeaponSlot::Back)
    } else {
        None
    };
    let busy = hands_busy(carrying, interact, using, *seated);
    // Nothing to do, and nothing to change: the inventory is left
    // unmarked.
    let idle = key.is_none()
        && hands.queued.is_none()
        && hands.settle <= 0.0
        && items.raised(holder).is_none()
        && (busy || hands.resume.is_none());
    if idle {
        return;
    }
    let mut next = **hands;
    let asked = key.or(next.queued);
    let changes = decide(
        items.bypass_change_detection(),
        &defs,
        holder,
        &mut next,
        &tuning,
        (busy, key, time.delta_secs()),
    );
    if **hands != next {
        **hands = next;
    }
    if !changes.is_empty() {
        items.set_changed();
    }
    for change in changes {
        match change {
            Change::Raised(weapon, slot) => {
                raised.write(WeaponRaised {
                    holder,
                    weapon,
                    slot,
                });
            }
            Change::Slung(weapon, slot, _) => {
                slung.write(WeaponSlung {
                    holder,
                    weapon,
                    slot,
                });
            }
            Change::Refused(reject) => {
                let incomplete = asked
                    .and_then(|slot| items.in_slot(holder, slot))
                    .filter(|_| reject == Reject::Incomplete);
                let text = match incomplete {
                    Some(id) => why_incomplete(&items, &defs, id),
                    None => reject.text().to_owned(),
                };
                said.write(UseSaid {
                    text,
                    refused: true,
                });
            }
        }
    }
}

/// A part of the weapon in the hands being worked by the left hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartWork {
    /// The part, the state of it that is stepped and the value it goes
    /// to.
    pub part: ItemId,
    pub state: u8,
    pub to: u8,
    /// Where the palm goes, in the weapon's own space.
    pub at: Affine3A,
    /// Seconds since the hand set off.
    pub seconds: f32,
    /// The part has been moved.
    pub done: bool,
    /// The rifle has been asked what the reach takes of it, and the
    /// hand has set off.
    pub asked: bool,
    pub started: bool,
    /// The rifle comes to the hand: the weapon is not at the eye while
    /// this goes on.
    pub needs_ready: bool,
}

/// What the player's left hand is doing to a part of the weapon.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct PartHands(pub Option<PartWork>);

/// How much of the way to a part the hand is, `seconds` after it set
/// off: there in `reach_s`, on it for `hold_s`, back in `reach_s`.
pub fn part_share(seconds: f32, reach_s: f32, hold_s: f32) -> f32 {
    if seconds < reach_s {
        ease(seconds / reach_s)
    } else if seconds < reach_s + hold_s {
        1.0
    } else {
        1.0 - ease((seconds - reach_s - hold_s) / reach_s)
    }
}

/// The part of a weapon that a key works: the part, its state, the
/// value the key takes it to and the contact point the hand goes to.
pub fn part_for(
    items: &Items,
    defs: &Definitions,
    weapon: ItemId,
    key: PartKey,
) -> Option<(ItemId, u8, u8, String)> {
    fitting::parts(items, defs, weapon)
        .into_iter()
        .find_map(|id| {
            let item = items.get(id)?;
            let states = defs.get(item.def).states();
            let (state, handled) = states.iter().enumerate().find_map(|(at, state)| {
                let handled = state.handled.as_ref()?;
                (handled.key == key).then_some((at, handled))
            })?;
            let now = *item.states.get(state)?;
            let to = (now + 1) % states[state].values.len().max(1) as u8;
            Some((id, state as u8, to, handled.contact.clone()))
        })
}

type Worker<'a> = (
    &'a Holder,
    &'a WeaponHands,
    &'a mut PartHands,
    &'a mut Ground,
    &'a AimBlend,
    &'a ReloadHands,
);

/// Reads the part keys and works the part: the hand out, the part
/// moved, the hand back.
pub(super) fn work_parts(
    mut commands: Commands,
    (time, actions, tuning, defs): (Res<Time>, Res<Actions>, Res<AimTuning>, Res<Definitions>),
    mut items: ResMut<Items>,
    mut player: Single<Worker, With<Player>>,
    body: Query<(Entity, Has<LeftReach>), With<PlayerBody>>,
    rifles: Query<(&HeldRifle, &Assembly, &ToHand)>,
    mut said: MessageWriter<UseSaid>,
) {
    let (holder, hands, work, ground, aim, reload) = &mut *player;
    let Some((body, reaching)) = body.iter().next() else {
        return;
    };
    let weapon = items
        .raised(**holder)
        .map(|(id, _)| id)
        .filter(|_| hands.settle <= 0.0);
    let Some(weapon) = weapon else {
        // Put away: whatever the hand was at is dropped.
        if work.0.is_some() {
            work.0 = None;
        }
        if reaching {
            commands.entity(body).remove::<LeftReach>();
        }
        return;
    };
    let keys = &actions.weapon;
    let key = [
        (keys.fold_stock, PartKey::FoldStock),
        (keys.stock_length, PartKey::StockLength),
    ]
    .into_iter()
    .find_map(|(pressed, key)| pressed.then_some(key));
    let ours =
        |held: &HeldRifle| held.holder == body && held.weapon.map(|(id, _)| id) == Some(weapon);
    // One part at a time: a key pressed while the hand is out, or at
    // the magazine, is lost.
    if let (None, Some(key), None) = (work.0, key, &reload.0) {
        let found = part_for(&items, &defs, weapon, key).and_then(|(part, state, to, contact)| {
            let (_, assembly, _) = rifles.iter().find(|(held, ..)| ours(held))?;
            let index = assembly
                .spec
                .parts
                .iter()
                .position(|of| of.item == Some(part))?;
            let at = contact_of(&assembly.spec, &defs, index, &contact)?;
            Some(PartWork {
                part,
                state,
                to,
                at,
                seconds: 0.0,
                done: false,
                asked: false,
                started: false,
                needs_ready: false,
            })
        });
        match found {
            Some(found) => work.0 = Some(found),
            None => {
                said.write(UseSaid {
                    text: "Not fitted".to_owned(),
                    refused: true,
                });
            }
        }
    }
    let Some(mut now) = work.0 else {
        if reaching {
            commands.entity(body).remove::<LeftReach>();
        }
        return;
    };
    if !now.started {
        // The rifle is first asked what the reach takes of it: the hand
        // is wanted there with none of the way gone.
        if !now.asked {
            now.asked = true;
            work.0 = Some(now);
            commands.entity(body).insert(LeftReach {
                at: now.at,
                share: 0.0,
            });
            return;
        }
        let moves = rifles
            .iter()
            .find(|(held, ..)| ours(held))
            .and_then(|(.., to_hand)| to_hand.0)
            .is_some_and(|bring| bring.moves());
        now.needs_ready |= moves;
        // From the eye the weapon is lowered first (`aim` sees it).
        if now.needs_ready && aim.blend() > 0.0 {
            work.0 = Some(now);
            return;
        }
        now.started = true;
    }
    now.seconds += time.delta_secs();
    if !now.done && now.seconds >= tuning.part_reach_s {
        now.done = true;
        let moved = fitting::set_state(
            &mut items, &defs, ground, **holder, now.part, now.state, now.to,
        );
        if let Err(reject) = moved {
            said.write(UseSaid {
                text: reject.text().to_owned(),
                refused: true,
            });
        }
    }
    let over = now.seconds >= tuning.part_reach_s * 2.0 + tuning.part_hold_s;
    work.0 = (!over).then_some(now);
    if over {
        commands.entity(body).remove::<LeftReach>();
    } else {
        commands.entity(body).insert(LeftReach {
            at: now.at,
            share: part_share(now.seconds, tuning.part_reach_s, tuning.part_hold_s),
        });
    }
}

/// The take of the body with a weapon on its way: to the hands or from
/// them, by the slot it is worn in.
pub fn way_take(slot: WeaponSlot, to_hands: bool) -> &'static str {
    match (slot, to_hands) {
        (WeaponSlot::Sling, true) => "Raise",
        (WeaponSlot::Sling, false) => "Lower",
        (WeaponSlot::Back, true) => "FromBack",
        (WeaponSlot::Back, false) => "ToBack",
    }
}

/// Starts the take of a weapon on its way, as the change of weapons
/// tells of it (`WeaponRaised`, `WeaponSlung`). The last told wins: a
/// weapon put away for another has the other's take.
pub(super) fn play_way(
    motion: Res<RifleMotion>,
    player: Single<&Holder, With<Player>>,
    mut raised: MessageReader<WeaponRaised>,
    mut slung: MessageReader<WeaponSlung>,
    mut body: Query<&mut RifleDrive, With<PlayerBody>>,
) {
    let mut take = None;
    for told in slung.read().filter(|told| told.holder == **player) {
        take = Some(way_take(told.slot, false));
    }
    for told in raised.read().filter(|told| told.holder == **player) {
        take = Some(way_take(told.slot, true));
    }
    let (Some(take), Some(mut drive)) = (take, body.iter_mut().next()) else {
        return;
    };
    if let Some(take) = motion.find(take) {
        drive.play = Some(take);
    }
}

/// The take of the selector going from Safe, and its event at which the
/// lever turns.
const SAFE_OFF: &str = "SafeOff";
const LEVER_EVENT: &str = "fire_mode";

/// The selector of the weapon in the hands being turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectorWork {
    pub weapon: ItemId,
    pub state: u8,
    pub to: u8,
    /// Seconds since the thumb set off, the second at which the lever
    /// turns and the second at which the thumb is back.
    pub seconds: f32,
    pub turns_at: f32,
    pub ends_at: f32,
    /// The take plays the hand: the thumb is its own.
    pub take: bool,
    pub done: bool,
}

impl SelectorWork {
    /// How much the thumb is on the lever: there as the lever turns,
    /// back on the grip at the end.
    pub fn thumb(&self) -> f32 {
        if self.take {
            return 0.0;
        }
        let through = if self.seconds < self.turns_at {
            0.5 * self.seconds / self.turns_at
        } else {
            0.5 + 0.5 * (self.seconds - self.turns_at) / (self.ends_at - self.turns_at)
        };
        (through.clamp(0.0, 1.0) * std::f32::consts::PI).sin()
    }
}

/// What the player's right thumb is doing to the selector.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct SelectorHands(pub Option<SelectorWork>);

/// The selector of a weapon: its state and the value the key takes it
/// to, the next of its fire modes and round again.
pub fn next_mode(items: &Items, defs: &Definitions, weapon: ItemId) -> Option<(u8, u8, u8)> {
    let item = items.get(weapon)?;
    let def = defs.get(item.def);
    let modes = def.weapon.as_ref()?;
    let state = def.state(modes.selector.as_ref()?)?;
    let now = *item.states.get(usize::from(state))?;
    let count = modes.fire_modes.len().max(1) as u8;
    Some((state, now, (now + 1) % count))
}

type Selecting<'a> = (
    &'a Holder,
    &'a WeaponHands,
    &'a mut SelectorHands,
    &'a mut Ground,
    &'a ReloadHands,
);

/// Reads the fire mode key and turns the selector.
pub(super) fn select(
    mut commands: Commands,
    (time, actions, motion, defs): (Res<Time>, Res<Actions>, Res<RifleMotion>, Res<Definitions>),
    mut items: ResMut<Items>,
    mut player: Single<Selecting, With<Player>>,
    mut body: Query<(Entity, &mut RifleDrive, Has<SelectorThumb>), With<PlayerBody>>,
    (mut changed, mut said): (MessageWriter<FireModeChanged>, MessageWriter<UseSaid>),
) {
    let (holder, hands, work, ground, reload) = &mut *player;
    let Some((body, mut drive, thumbing)) = body.iter_mut().next() else {
        return;
    };
    let weapon = items
        .raised(**holder)
        .map(|(id, _)| id)
        .filter(|_| hands.settle <= 0.0);
    // Put away, or another weapon: the lever is left as it is.
    if work.0.is_some_and(|work| Some(work.weapon) != weapon) {
        work.0 = None;
    }
    // Its take would take the place of a reload's.
    let asked = actions.weapon.fire_mode && reload.0.is_none();
    if let (Some(weapon), None, true) = (weapon, work.0, asked)
        && let Some((state, now, to)) = next_mode(&items, &defs, weapon)
        && to != now
    {
        // The take's timing is every step's; off Safe the take itself
        // is played.
        let take = motion.find(SAFE_OFF);
        let (turns_at, ends_at) = take.map_or((0.22, 0.46), |take| {
            let take = motion.get(take);
            let turns = take
                .events
                .iter()
                .find(|event| event.name == LEVER_EVENT)
                .map_or(take.duration * 0.5, |event| event.time);
            (turns, take.duration)
        });
        let from_safe = now == 0 && take.is_some();
        if from_safe {
            drive.play = take;
        }
        work.0 = Some(SelectorWork {
            weapon,
            state,
            to,
            seconds: 0.0,
            turns_at,
            ends_at,
            take: from_safe,
            done: false,
        });
    }
    let Some(mut now) = work.0 else {
        if thumbing {
            commands.entity(body).remove::<SelectorThumb>();
        }
        return;
    };
    now.seconds += time.delta_secs();
    if !now.done && now.seconds >= now.turns_at {
        now.done = true;
        let turned = fitting::set_state(
            &mut items, &defs, ground, **holder, now.weapon, now.state, now.to,
        );
        match (turned, fitting::fire_mode(&items, &defs, now.weapon)) {
            (Ok(()), Some(mode)) => {
                changed.write(FireModeChanged {
                    holder: **holder,
                    weapon: now.weapon,
                    mode,
                });
            }
            (Err(reject), _) => {
                said.write(UseSaid {
                    text: reject.text().to_owned(),
                    refused: true,
                });
            }
            _ => {}
        }
    }
    let over = now.seconds >= now.ends_at;
    work.0 = (!over).then_some(now);
    let thumb = if over { 0.0 } else { now.thumb() };
    if thumb > 0.0 {
        commands.entity(body).insert(SelectorThumb(thumb));
    } else if thumbing {
        commands.entity(body).remove::<SelectorThumb>();
    }
}

/// The take of the charging handle, and its events at which the bolt
/// is all the way back and at which it is let go
/// (`player_motion.ron`).
const CYCLE: &str = handling::CYCLE;
const REAR_EVENT: &str = handling::REAR;
const FORWARD_EVENT: &str = handling::FORWARD;

/// The charging handle of the weapon in the hands being pulled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChargeWork {
    pub weapon: ItemId,
    /// Seconds since the hand set off, the seconds at which the bolt is
    /// back and at which it is let go, and the second the take ends.
    pub seconds: f32,
    pub back_at: f32,
    pub forward_at: f32,
    pub ends_at: f32,
    /// What of it has been asked of the action.
    pub pulled: bool,
    pub let_go: bool,
}

impl ChargeWork {
    /// A pull of the handle of `weapon` by the take's own moments,
    /// with the take played at `rate` (`weapon_handling.ron`).
    pub fn new(motion: &RifleMotion, weapon: ItemId, rate: f32) -> Option<Self> {
        let take = motion.get(motion.find(CYCLE)?);
        let at = |name: &str, share: f32| {
            take.events
                .iter()
                .find(|event| event.name == name)
                .map_or(take.duration * share, |event| event.time)
                / rate
        };
        Some(Self {
            weapon,
            seconds: 0.0,
            back_at: at(REAR_EVENT, 0.49),
            forward_at: at(FORWARD_EVENT, 0.6),
            ends_at: take.duration / rate,
            pulled: false,
            let_go: false,
        })
    }

    /// Moves it on by `dt` seconds: what is asked of the action, and
    /// whether the take is over.
    pub fn step(&mut self, dt: f32) -> (Vec<Ask>, bool) {
        self.seconds += dt;
        let mut asked = Vec::new();
        if !self.pulled && self.seconds >= self.back_at {
            self.pulled = true;
            asked.push(Ask::PullBack);
        }
        if !self.let_go && self.seconds >= self.forward_at {
            self.let_go = true;
            asked.push(Ask::LetGo);
        }
        (asked, self.seconds >= self.ends_at)
    }
}

/// What the player's left hand is doing to the charging handle.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ChargeHands(pub Option<ChargeWork>);

type Charging<'a> = (
    &'a Holder,
    &'a WeaponHands,
    &'a mut ChargeHands,
    &'a PartHands,
    &'a SelectorHands,
    &'a Locomotion,
    &'a ReloadHands,
);

/// Reads the charging handle's key and plays the `Cycle` take, whose
/// events work the action.
pub(super) fn charge(
    (time, actions, motion, defs): (Res<Time>, Res<Actions>, Res<RifleMotion>, Res<Definitions>),
    (mut items, mut triggers): (ResMut<Items>, ResMut<Triggers>),
    (wear, mut kept, rates): (Res<WearTuning>, ResMut<Kept>, Res<HandlingTuning>),
    mut player: Single<Charging, With<Player>>,
    mut body: Query<&mut RifleDrive, With<PlayerBody>>,
    mut work: MessageWriter<WorkAction>,
) {
    let (holder, hands, charge, parts, selector, locomotion, reload) = &mut *player;
    let weapon = items
        .raised(**holder)
        .map(|(id, _)| id)
        .filter(|_| hands.settle <= 0.0);
    // Put away with the handle back: it is let go, so that no bolt is
    // left half way.
    if let Some(now) = charge.0
        && Some(now.weapon) != weapon
    {
        if now.pulled && !now.let_go {
            let mut worn = Wearing {
                tuning: &wear,
                kept: &mut kept,
                air: Air::default(),
            };
            fire::work(
                items.bypass_change_detection(),
                &defs,
                &mut triggers,
                &mut worn,
                now.weapon,
                Ask::LetGo,
            );
            items.set_changed();
        }
        charge.0 = None;
    }
    let Some(weapon) = weapon else {
        return;
    };
    let hands_free =
        parts.0.is_none() && selector.0.is_none() && reload.0.is_none() && !locomotion.sprinting;
    let rate = rates.rate(CYCLE, false);
    if actions.weapon.charge
        && charge.0.is_none()
        && hands_free
        && let Some(mut drive) = body.iter_mut().next()
        && let Some(next) = ChargeWork::new(&motion, weapon, rate)
    {
        drive.play = motion.find(CYCLE);
        drive.play_as = PlayAs { rate, ..default() };
        charge.0 = Some(next);
    }
    let Some(mut now) = charge.0 else {
        return;
    };
    let (asked, over) = now.step(time.delta_secs());
    for ask in asked {
        work.write(WorkAction { weapon, ask });
    }
    charge.0 = (!over).then_some(now);
}

type Firing<'a> = (
    &'a Holder,
    &'a WeaponHands,
    &'a AimBlend,
    &'a Locomotion,
    &'a PartHands,
    &'a ChargeHands,
    &'a ReloadHands,
    &'a mut TriggerHand,
);

/// The player's body as the trigger needs it.
type Fingered<'a> = (Entity, Option<&'a AimView>, Option<&'a TriggerFinger>);

/// Reads the fire button: the press goes to the trigger of the weapon
/// that is up once the rifle is where it is fired from
/// (`weapon::trigger`), and the trigger finger shows it.
pub(super) fn trigger(
    mut commands: Commands,
    (time, actions, pointer): (Res<Time>, Res<Actions>, Res<PointerFree>),
    (tuning, defs, items): (Res<AimTuning>, Res<Definitions>, Res<Items>),
    mut player: Single<Firing, With<Player>>,
    body: Query<Fingered, With<PlayerBody>>,
    rifles: Query<&HeldRifle>,
    mut work: MessageWriter<WorkAction>,
) {
    let (holder, hands, aim, locomotion, parts, charge, reload, hand) = &mut *player;
    let Some((body, view, finger)) = body.iter().next() else {
        return;
    };
    let weapon = items.raised(**holder).map(|(id, _)| id);
    let all_the_way = weapon.is_some_and(|weapon| {
        rifles.iter().any(|held| {
            held.holder == body && held.up >= 1.0 && held.weapon.is_some_and(|(id, _)| id == weapon)
        })
    });
    let free = Free {
        up: all_the_way && hands.settle <= 0.0,
        screens_closed: !pointer.0,
        left_on: parts.0.is_none(),
        not_charging: charge.0.is_none(),
        not_reloading: !reload.busy(),
        not_sprinting: !locomotion.sprinting,
    };
    let pull = Pull {
        down: actions.weapon.fire,
        pressed: actions.weapon.fire_pressed,
        free: free.all(),
        safe: weapon
            .and_then(|weapon| fitting::fire_mode(&items, &defs, weapon))
            .is_none_or(|mode| mode == FireMode::Safe),
        aim_on: aim.on,
        aim: aim.progress,
        placed: view.is_some_and(|view| view.low > 0.0),
    };
    if !(pull.down || pull.pressed || pull.aim_on) && hand.idle() {
        if finger.is_some() {
            commands.entity(body).remove::<TriggerFinger>();
        }
        return;
    }
    let mut next = **hand;
    let asked = next.step(pull, &tuning.point_fire, tuning.finger_s, time.delta_secs());
    if **hand != next {
        **hand = next;
    }
    if let Some(weapon) = weapon {
        for ask in asked {
            work.write(WorkAction { weapon, ask });
        }
    }
    let shown = TriggerFinger {
        on_trigger: next.on_trigger,
        pressed: next.pressed,
    };
    if shown.on_trigger <= 0.0 {
        if finger.is_some() {
            commands.entity(body).remove::<TriggerFinger>();
        }
    } else if finger != Some(&shown) {
        commands.entity(body).insert(shown);
    }
}

/// A body going faster than this over the ground is moving, for the
/// recoil's hold, metres a second.
const MOVING: f32 = 0.5;

/// The player and what of it holds the weapon steady.
type Steadying<'a> = (
    &'a mut Eye,
    &'a AimBlend,
    &'a Stance,
    &'a Posture,
    &'a PartHands,
    &'a ChargeHands,
    &'a ReloadHands,
    &'a LocomotionState,
);

/// The player's body as the recoil has it.
type Steadied<'a> = (Entity, Option<&'a Kicked>, Option<&'a Hold>);

/// The camera's own kick and roll from a shot, by the `view_kick`
/// setting. It goes to the camera alone (`Eye::kick`): the view a
/// weapon is placed from (`AimView`) does not have it, so it turns no
/// bullet.
pub fn camera_kick(kicked: &Kicked, setting: f32, on: bool) -> Vec2 {
    let share = if on { setting.clamp(0.0, 1.0) } else { 0.0 };
    Vec2::new(kicked.view, kicked.roll) * share
}

/// Tells the recoil how the weapon is held, and takes what a shot does
/// to the view (handoff W5): the part of the rise and the turn that
/// stays goes into the look, and the camera has a kick and a roll of
/// its own by the `view_kick` setting.
pub(super) fn recoil(
    mut commands: Commands,
    (settings, corrections): (Res<Settings>, Res<Corrections>),
    mut look: ResMut<PlayerLook>,
    mut player: Single<Steadying, With<Player>>,
    body: Query<Steadied, With<PlayerBody>>,
) {
    let (eye, aim, stance, posture, parts, charge, reload, moving) = &mut *player;
    let Some((body, kicked, hold)) = body.iter().next() else {
        return;
    };
    let now = Hold {
        crouch: stance.height,
        prone: posture.lying(),
        moving: moving.speed > MOVING,
        aim: aim.blend(),
        left_on: parts.0.is_none() && charge.0.is_none() && !reload.busy(),
    };
    if hold != Some(&now) {
        commands.entity(body).insert(now);
    }
    let kicked = kicked.copied().unwrap_or_default();
    if kicked.look != Vec2::ZERO {
        // The look's yaw is to the left; its pitch is kept in its range
        // by the mouse look.
        look.pitch += kicked.look.x;
        look.yaw = (look.yaw - kicked.look.y).rem_euclid(std::f32::consts::TAU);
    }
    let kick = camera_kick(&kicked, settings.controls.view_kick, corrections.view_kick);
    if eye.kick != kick {
        eye.kick = kick;
    }
}

/// The player and what of it moves a held weapon.
type Swaying<'a> = (
    &'a mut Sway,
    &'a AimBlend,
    &'a Stance,
    &'a Posture,
    &'a Locomotion,
    &'a LocomotionState,
    &'a Vitals,
);

/// The player's body as the sway has it.
type Swayed<'a> = (Entity, Option<&'a Kicked>, Option<&'a Unsteady>);

/// Moves the weapon in the hands with the body (handoff W5): the
/// breath, the step and the turn of the view, and the sprint's hold. It
/// runs on the game's clock, so nothing moves while that is stopped.
/// What a shot did to the look this frame is not a turn of the view.
pub(super) fn sway(
    mut commands: Commands,
    time: Res<Time>,
    (tuning, rules): (Res<SwayTuning>, Res<VitalsRules>),
    look: Res<PlayerLook>,
    mut player: Single<Swaying, With<Player>>,
    body: Query<Swayed, With<PlayerBody>>,
    mut looked: Local<Option<(f32, f32)>>,
) {
    let (sway, aim, stance, posture, locomotion, moving, vitals) = &mut *player;
    let Some((body, kicked, unsteady)) = body.iter().next() else {
        return;
    };
    let (pitch, yaw) = looked
        .replace((look.pitch, look.yaw))
        .unwrap_or((look.pitch, look.yaw));
    let around = std::f32::consts::PI;
    // The look's yaw is to the left, and wraps.
    let right = -((look.yaw - yaw + around).rem_euclid(2.0 * around) - around);
    let turned = Vec2::new(look.pitch - pitch, right) - kicked.map_or(Vec2::ZERO, |k| k.look);
    let most = rules.stamina.most.max(1e-3);
    let now = sway.step(
        &tuning,
        crate::weapon::sway::Body {
            aim: aim.blend(),
            crouch: stance.height,
            prone: posture.lying(),
            tired: 1.0 - (vitals.stamina / most).clamp(0.0, 1.0),
            speed: moving.speed,
            sprinting: locomotion.sprinting,
            turned,
        },
        time.delta_secs(),
    );
    if unsteady != Some(&now) {
        commands.entity(body).insert(now);
    }
}

/// Whether the aim is on. `latched` is the toggle, kept between
/// frames; `button` the aim button, down and pressed this frame; `up`
/// whether a weapon is up and the hands have finished with bringing
/// it; `free` whether the body can aim at all (on the ground, not
/// sprinting).
pub fn aim_on(
    latched: &mut bool,
    toggle: bool,
    (down, pressed): (bool, bool),
    up: bool,
    free: bool,
) -> bool {
    if !up || !toggle {
        *latched = false;
        return up && free && down;
    }
    if pressed {
        *latched = !*latched;
    }
    // What stops the aim ends it: it is asked for again afterwards.
    if !free {
        *latched = false;
    }
    *latched
}

/// The player's body, whose muzzle may be blocked.
type Blockable<'a> = Option<&'a MuzzleBlock>;

type Aimer<'a> = (
    &'a Holder,
    &'a WeaponHands,
    &'a mut AimBlend,
    &'a Locomotion,
    &'a CharacterState,
    &'a Posture,
    &'a PartHands,
    &'a ChargeHands,
    &'a ReloadHands,
);

/// Reads the aim button and moves the aim on.
pub(super) fn aim(
    time: Res<Time>,
    (actions, settings): (Res<Actions>, Res<Settings>),
    (tuning, defs, items): (Res<AimTuning>, Res<Definitions>, Res<Items>),
    mut player: Single<Aimer, With<Player>>,
    body: Query<Blockable, With<PlayerBody>>,
    mut latched: Local<bool>,
    (mut started, mut ended): (MessageWriter<AimStarted>, MessageWriter<AimEnded>),
) {
    let (holder, hands, blend, locomotion, state, posture, parts, charge, reload) = &mut *player;
    let weapon = items.raised(**holder).map(|(id, _)| id);
    let up = weapon.is_some() && hands.settle <= 0.0;
    // The rifle has come, or is to come, to the left hand: not at the
    // eye meanwhile.
    let at_hand = parts.0.is_some_and(|work| work.needs_ready);
    // Something in the muzzle's way refuses the aim (`weapon::muzzle`).
    let blocked = body
        .iter()
        .next()
        .flatten()
        .is_some_and(|block| block.blocked);
    let free = state.grounded
        && !locomotion.sprinting
        && **posture != Posture::Airborne
        && !blocked
        && !at_hand
        // The charging handle is worked from the ready (handoff W5),
        // and so are the magazine and the checks (W4b).
        && charge.0.is_none()
        && !reload.busy();
    let on = aim_on(
        &mut latched,
        settings.controls.aim_toggle,
        (actions.weapon.aim, actions.weapon.aim_pressed),
        up,
        free,
    );
    if !on && !blend.on && blend.progress <= 0.0 {
        return;
    }
    let to_eye_s = weapon
        .and_then(|id| items.get(id))
        .and_then(|item| defs.get(item.def).weapon.as_ref())
        .map_or(tuning.back_s, |weapon| weapon.aim_seconds);
    let was = blend.on;
    blend.step(on, to_eye_s, tuning.back_s, time.delta_secs());
    if on != was
        && let Some(weapon) = weapon
    {
        if on {
            started.write(AimStarted {
                holder: **holder,
                weapon,
            });
        } else {
            ended.write(AimEnded {
                holder: **holder,
                weapon,
            });
        }
    }
}

/// The holds the body is in and the share of the rifle layer each has:
/// those of a weapon in the hands for as long as one is `off_its_slot`,
/// which is from the moment it is asked for until it is back on its
/// sling or the back, and none after. The layer must not go while the
/// weapon is still on its way down (handoff W3a): the hands are held to
/// the rifle by as much as the layer has of the upper body, and a
/// rifle whose layer has gone rides a right arm that hangs at the side,
/// pointing at the ground with the left hand off it.
fn held_in(off_its_slot: bool, aim: f32, crouch: f32, lying: f32) -> Vec<(&'static str, f32)> {
    if !off_its_slot {
        return Vec::new();
    }
    holds(aim, crouch, lying)
        .into_iter()
        .filter(|(_, share)| *share > 0.0)
        .collect()
}

/// The player's body and what of it the weapons need.
type Body<'a> = (
    Entity,
    &'a Character,
    Option<&'a Bearer>,
    &'a mut RifleDrive,
    Has<WantsRifle>,
    Option<&'a Unsteady>,
);

/// Has the player's body bear the player's weapons and hold the one
/// that is up.
pub(super) fn show(
    mut commands: Commands,
    (items, motion, library): (Res<Items>, Res<RifleMotion>, Res<CharacterLibrary>),
    (movement, time, review): (Res<Movement>, Res<Time>, Option<Res<RifleReview>>),
    player: Single<(&Holder, &AimBlend, &Stance, &Posture), With<Player>>,
    mut body: Query<Body, With<PlayerBody>>,
    rifles: Query<(&HeldRifle, Option<&GripShift>)>,
    mut bare: Local<f32>,
) {
    let (holder, aim, stance, posture) = *player;
    let holder = *holder;
    let Some((entity, character, bearer, mut drive, has_rifle, unsteady)) = body.iter_mut().next()
    else {
        return;
    };
    let sprint = unsteady.map_or(0.0, |unsteady| unsteady.sprint);
    let fit = library.body_of(&character.id).unwrap_or_default();
    if bearer.is_none_or(|bearer| bearer.holder != holder || bearer.body != fit) {
        commands.entity(entity).insert(Bearer {
            holder,
            body: fit.to_owned(),
        });
    }
    // The character panel's review has the rifle layer while it is on.
    if review.is_some_and(|review| review.take.is_some()) {
        return;
    }
    let raised = items.raised(holder).is_some();
    let on_its_way = rifles
        .iter()
        .any(|(held, _)| held.holder == entity && held.weapon.is_some() && held.up > 0.0);
    // A weapon with no foregrip is held as the `_Bare` holds have it;
    // one fitted or taken off in the hands changes the hold over a
    // moment, and a weapon on its way up comes up in its own.
    if let Some((held, Some(shift))) = rifles
        .iter()
        .find(|(held, _)| held.holder == entity && held.up > 0.0)
    {
        let to = f32::from(u8::from(shift.bare));
        let step = time.delta_secs() / BARE_BLEND_S;
        *bare = if held.up < 1.0 {
            to
        } else {
            *bare + (to - *bare).clamp(-step, step)
        };
    }
    let wants = raised || on_its_way;
    if wants != has_rifle {
        if wants {
            commands.entity(entity).insert(WantsRifle);
        } else {
            commands.entity(entity).remove::<WantsRifle>();
        }
    }
    // The holds the weapon is in, and the one with most of it.
    // At a sprint that is the sprint's own (handoff W4b).
    let holds = held_in(wants, aim.blend(), stance.height, posture.lying());
    let mix: Vec<_> = at_a_sprint(holds, sprint)
        .into_iter()
        .filter_map(|(name, share)| Some((motion.find(name)?, share)))
        .collect();
    let mix = with_bare(&motion, &mix, *bare);
    let hold = mix
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(hold, _)| *hold);
    if drive.hold != hold {
        drive.hold = hold;
    }
    if drive.mix != mix {
        drive.mix = mix;
    }
    // Whose the eye is with the weapon up to it.
    let take_view = match movement.sight.base {
        SightBase::StanceEye => 0.0,
        SightBase::TakeEye => 1.0,
    };
    if drive.take_view != take_view {
        drive.take_view = take_view;
    }
}

/// The player's body as the view needs it.
type Viewed<'a> = (Entity, &'a Transform, Option<&'a mut AimView>);

/// Tells the body where the player looks from, for a weapon at the eye
/// to be placed on it, and narrows the view through raised sights. The
/// eye has just been found for the frame (`camera::find_eye`).
pub(super) fn view(
    mut commands: Commands,
    tuning: Res<AimTuning>,
    mode: Res<CameraMode>,
    mut player: Single<(&mut Eye, &AimBlend, &Stance, &Posture, &TriggerHand), With<Player>>,
    mut body: Query<Viewed, With<PlayerBody>>,
    rifles: Query<(&HeldRifle, Option<&SightLine>)>,
) {
    let (eye, aim, stance, posture, trigger) = &mut *player;
    let Some((entity, placed, view)) = body.iter_mut().next() else {
        return;
    };
    let blend = aim.blend();
    // Through raised sights the view is narrower; along the rail it is
    // not.
    let sights = rifles
        .iter()
        .filter(|(held, _)| held.holder == entity && held.up >= 1.0)
        .find_map(|(_, line)| line.map(|line| line.sights))
        .unwrap_or(0.0);
    let narrow = 1.0 - (1.0 - tuning.fov) * blend * sights;
    if eye.narrow != narrow {
        eye.narrow = narrow;
    }
    // The view in the body's own space: the body is the player's child,
    // as the eye is from the point under the player's feet.
    let own = placed.compute_affine().inverse();
    let next = AimView {
        eye: own.transform_point3(eye.point),
        turn: placed.rotation.inverse() * eye.turn,
        blend,
        // From the eyes the ready hold is placed from the view; seen
        // from outside it is the take's.
        low: if *mode == CameraMode::FirstPerson {
            1.0 - posture.lying()
        } else {
            0.0
        },
        crouch: stance.height,
        point: ease(trigger.point),
    };
    match view {
        Some(mut view) => {
            if *view != next {
                *view = next;
            }
        }
        None => {
            commands.entity(entity).insert(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        fitting::{Builds, assemble},
        instance::Location,
    };

    const WHO: Holder = Holder(0);

    /// Handoff 12c, step 9. A weapon on its way has a take: each slot
    /// its own, each way; the takes are in the set, end in the low
    /// ready and are not ones with the butt in the shoulder; and the
    /// messages of the change of weapons start them, the one of the
    /// weapon that comes up last where one is put away for another.
    #[test]
    fn a_weapon_on_its_way_has_a_take() {
        let motion = RifleMotion::from_repository();
        let ready = motion.find("Ready");
        let mut seen = Vec::new();
        for slot in WeaponSlot::ALL {
            for to_hands in [true, false] {
                let name = way_take(slot, to_hands);
                let take = motion.get(motion.find(name).unwrap());
                assert_eq!(
                    take.over.as_deref().and_then(|over| motion.find(over)),
                    ready
                );
                assert!(!take.shouldered() && !take.looping, "{name}");
                // No longer than a second: the hands are not kept.
                assert!(take.duration <= 1.0, "{name}: {}", take.duration);
                seen.push(name);
            }
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 4);

        let mut app = App::new();
        app.insert_resource(motion.clone())
            .add_message::<WeaponRaised>()
            .add_message::<WeaponSlung>()
            .add_systems(Update, play_way);
        app.world_mut().spawn((Player, WHO));
        let body = app
            .world_mut()
            .spawn((PlayerBody, RifleDrive::default()))
            .id();
        let weapon = ItemId(1);
        let played = |app: &mut App| {
            app.update();
            app.world_mut()
                .get_mut::<RifleDrive>(body)
                .unwrap()
                .play
                .take()
                .map(|take| motion.get(take).name.clone())
        };
        assert_eq!(played(&mut app), None);
        app.world_mut().write_message(WeaponRaised {
            holder: WHO,
            weapon,
            slot: WeaponSlot::Back,
        });
        assert_eq!(played(&mut app).as_deref(), Some("FromBack"));
        app.world_mut().write_message(WeaponSlung {
            holder: WHO,
            weapon,
            slot: WeaponSlot::Sling,
        });
        assert_eq!(played(&mut app).as_deref(), Some("Lower"));
        // One away for the other: the one that comes up.
        app.world_mut().write_message(WeaponSlung {
            holder: WHO,
            weapon,
            slot: WeaponSlot::Back,
        });
        app.world_mut().write_message(WeaponRaised {
            holder: WHO,
            weapon,
            slot: WeaponSlot::Sling,
        });
        assert_eq!(played(&mut app).as_deref(), Some("Raise"));
        // Somebody else's weapon is nothing to the player.
        app.world_mut().write_message(WeaponRaised {
            holder: Holder(7),
            weapon,
            slot: WeaponSlot::Sling,
        });
        assert_eq!(played(&mut app), None);
    }

    struct Bench {
        items: Items,
        defs: Definitions,
        builds: Builds,
        hands: WeaponHands,
        tuning: CarryTuning,
    }

    impl Bench {
        fn new() -> Self {
            let defs = Definitions::from_repository();
            Self {
                items: Items::default(),
                builds: Builds::from_repository(&defs),
                defs,
                hands: WeaponHands::default(),
                tuning: CarryTuning::from_repository(),
            }
        }

        fn rifle(&mut self, slot: WeaponSlot) -> ItemId {
            assemble(
                &mut self.items,
                &self.defs,
                &self.builds.0[0],
                Location::Slung(WHO, slot),
            )
        }

        fn frame(&mut self, busy: bool, key: Option<WeaponSlot>, dt: f32) -> Vec<Change> {
            decide(
                &mut self.items,
                &self.defs,
                WHO,
                &mut self.hands,
                &self.tuning,
                (busy, key, dt),
            )
        }

        fn up(&self) -> Option<ItemId> {
            self.items.raised(WHO).map(|(id, _)| id)
        }
    }

    /// Held, the aim is on while the button is down; as a toggle each
    /// press turns it round. Neither aims without a weapon up, in the
    /// air or at a sprint, and a toggle that was stopped stays off.
    #[test]
    fn the_aim_button_holds_or_toggles() {
        let mut latched = false;
        // Held.
        assert!(aim_on(&mut latched, false, (true, true), true, true));
        assert!(aim_on(&mut latched, false, (true, false), true, true));
        assert!(!aim_on(&mut latched, false, (false, false), true, true));
        assert!(!aim_on(&mut latched, false, (true, false), false, true));
        // Sprinting or in the air it is off, and back when that ends
        // with the button still down.
        assert!(!aim_on(&mut latched, false, (true, false), true, false));
        assert!(aim_on(&mut latched, false, (true, false), true, true));
        // A toggle.
        assert!(aim_on(&mut latched, true, (true, true), true, true));
        assert!(aim_on(&mut latched, true, (true, false), true, true));
        assert!(aim_on(&mut latched, true, (false, false), true, true));
        assert!(!aim_on(&mut latched, true, (true, true), true, true));
        assert!(aim_on(&mut latched, true, (true, true), true, true));
        assert!(!aim_on(&mut latched, true, (false, false), true, false));
        assert!(!aim_on(&mut latched, true, (false, false), true, true));
        // Put away, the toggle is off when the weapon comes up again.
        assert!(aim_on(&mut latched, true, (true, true), true, true));
        assert!(!aim_on(&mut latched, true, (false, false), false, true));
        assert!(!aim_on(&mut latched, true, (false, false), true, true));
    }

    /// The charging handle (handoff W5): the take's own events say when
    /// the bolt is back and when it is let go, each is asked of the
    /// action once at any frame rate, and a round is in the chamber
    /// after it.
    /// The view's kick is the camera's alone: at any setting the look
    /// takes the same from a shot and the rifle is placed from the same
    /// view, so the bullets of a burst go the same way; at nothing the
    /// camera does not move at all.
    #[test]
    fn the_view_kick_turns_no_bullet() {
        use crate::player::camera::kick_turn;
        use crate::weapon::recoil::{Recoil, RecoilTuning, Shot};
        let tuning = RecoilTuning::from_repository();
        let shot = Shot {
            impulse: 4.85,
            kick_ms: 1.3,
            climb: 1.0,
        };
        // The way each bullet leaves, degrees up and to the right: the
        // look and the rifle's own rise on it.
        let burst = |setting: f32| {
            let mut recoil = Recoil::new(7);
            let mut look = Vec2::ZERO;
            let (mut left, mut camera) = (Vec::new(), 0.0_f32);
            let dt = 1.0 / 60.0;
            let mut until = 0.0;
            for _ in 0..240 {
                until -= dt;
                if until <= 0.0 && left.len() < 30 {
                    let offset = recoil.offset();
                    left.push(look + Vec2::new(offset.rise, offset.turn));
                    recoil.shot(&tuning, shot);
                    until += 60.0 / 700.0;
                }
                look += recoil.advance(&tuning, dt);
                let (view, roll) = recoil.view();
                let kicked = Kicked {
                    look: Vec2::ZERO,
                    view: view.to_radians(),
                    roll: roll.to_radians(),
                };
                let kick = camera_kick(&kicked, setting, true);
                camera = camera.max(kick_turn(kick).angle_between(Quat::IDENTITY));
            }
            (left, look, camera)
        };
        let (whole, whole_look, whole_camera) = burst(1.0);
        let (none, none_look, none_camera) = burst(0.0);
        assert_eq!(whole.len(), 30);
        assert_eq!((whole, whole_look), (none, none_look));
        assert!(whole_camera.to_degrees() > 0.1, "{whole_camera}");
        assert_eq!(none_camera, 0.0);
        let kicked = Kicked {
            look: Vec2::ZERO,
            view: 0.01,
            roll: 0.005,
        };
        assert_eq!(camera_kick(&kicked, 1.0, false), Vec2::ZERO);
        assert_eq!(camera_kick(&kicked, 0.5, true), Vec2::new(0.005, 0.0025));
    }

    #[test]
    fn the_charge_take_works_the_action() {
        use crate::{
            inventory::instance::Chamber,
            weapon::fire::{self, Ask, Triggers},
        };
        let motion = RifleMotion::from_repository();
        let take = motion.get(motion.find(CYCLE).unwrap());
        let at = |name: &str| {
            take.events
                .iter()
                .find(|event| event.name == name)
                .unwrap()
                .time
        };
        let mut bench = Bench::new();
        let rifle = bench.rifle(WeaponSlot::Sling);
        let magazine = fire::magazine(&bench.items, &bench.defs, rifle).unwrap();
        let ball = bench.defs.find("AMMO_556X45_M855").unwrap();
        bench.items.fill_magazine(magazine, ball, 30);
        let work = ChargeWork::new(&motion, rifle, 1.0).unwrap();
        assert_eq!(
            (work.back_at, work.forward_at, work.ends_at),
            (at(REAR_EVENT), at(FORWARD_EVENT), take.duration)
        );
        assert!(work.back_at < work.forward_at && work.forward_at < work.ends_at);
        let mut triggers = Triggers::default();
        let wear = WearTuning::from_repository();
        let mut kept = Kept::default();
        for hz in [20.0_f32, 60.0, 144.0] {
            let mut work = ChargeWork::new(&motion, rifle, 1.0).unwrap();
            let mut asked = Vec::new();
            let mut frames = 0;
            loop {
                let (now, over) = work.step(1.0 / hz);
                asked.extend(now.iter().map(|ask| (*ask, work.seconds)));
                frames += 1;
                if over {
                    break;
                }
            }
            assert!((frames as f32 / hz - take.duration).abs() <= 1.0 / hz + 1e-4);
            let asks: Vec<Ask> = asked.iter().map(|(ask, _)| *ask).collect();
            assert_eq!(asks, [Ask::PullBack, Ask::LetGo], "{hz}");
            assert!(asked[0].1 - work.back_at < 1.0 / hz + 1e-4);
            assert!(asked[1].1 - work.forward_at < 1.0 / hz + 1e-4);
            let before = bench.items.get(magazine).unwrap().rounds.len();
            for ask in asks {
                let mut worn = Wearing {
                    tuning: &wear,
                    kept: &mut kept,
                    air: Air::default(),
                };
                fire::work(
                    &mut bench.items,
                    &bench.defs,
                    &mut triggers,
                    &mut worn,
                    rifle,
                    ask,
                );
            }
            assert_eq!(bench.items.get(rifle).unwrap().chamber, Chamber::Live(ball));
            assert_eq!(bench.items.get(magazine).unwrap().rounds.len(), before - 1);
        }
    }

    /// The key steps Safe, Semi, Auto and round again; a new weapon is
    /// on Safe. The thumb is on the lever as it turns and back at the
    /// end, and a take plays the hand itself.
    #[test]
    fn the_selector_steps_round() {
        use crate::inventory::{defs::weapon::FireMode, storage::Ground};
        let mut bench = Bench::new();
        let rifle = bench.rifle(WeaponSlot::Sling);
        let mode = |bench: &Bench| fitting::fire_mode(&bench.items, &bench.defs, rifle).unwrap();
        assert_eq!(mode(&bench), FireMode::Safe);
        let mut ground = Ground::default();
        for wanted in [
            FireMode::Semi,
            FireMode::Auto,
            FireMode::Safe,
            FireMode::Semi,
        ] {
            let (state, now, to) = next_mode(&bench.items, &bench.defs, rifle).unwrap();
            assert_ne!(now, to);
            fitting::set_state(
                &mut bench.items,
                &bench.defs,
                &mut ground,
                WHO,
                rifle,
                state,
                to,
            )
            .unwrap();
            assert_eq!(mode(&bench), wanted);
        }

        let mut work = SelectorWork {
            weapon: rifle,
            state: 0,
            to: 2,
            seconds: 0.0,
            turns_at: 0.22,
            ends_at: 0.46,
            take: false,
            done: false,
        };
        assert_eq!(work.thumb(), 0.0);
        work.seconds = 0.22;
        assert!((work.thumb() - 1.0).abs() < 1e-5);
        work.seconds = 0.46;
        assert!(work.thumb() < 1e-5);
        work.take = true;
        work.seconds = 0.22;
        assert_eq!(work.thumb(), 0.0);

        // The take the hand plays off Safe has the moment the lever
        // turns.
        let motion = RifleMotion::from_repository();
        let take = motion.get(motion.find(SAFE_OFF).unwrap());
        assert!(take.events.iter().any(|event| event.name == LEVER_EVENT));
    }

    /// The systems of the weapons take nothing twice: a clash of their
    /// parameters would stop the game as it starts.
    #[test]
    fn the_systems_can_be_run() {
        use crate::player::camera;
        use bevy::ecs::system::IntoSystem;
        let mut world = World::new();
        macro_rules! check {
            ($($system:expr),* $(,)?) => {
                $( IntoSystem::into_system($system).initialize(&mut world); )*
            };
        }
        check!(
            handle,
            aim,
            charge,
            reload::reload,
            trigger,
            recoil,
            sway,
            work_parts,
            select,
            show,
            state::tell,
            view,
            camera::find_eye,
            camera::place_eye,
            camera::follow_fov,
        );
        crate::weapon::held::check_systems(&mut world);
    }

    /// Handoff W3a: at the eye the rear sight is the weapon's eye relief
    /// in front of the eye, and no part of it is nearer than the
    /// camera's near plane, raised or folded.
    #[test]
    fn the_rear_sight_is_outside_the_near_plane() {
        use crate::{
            inventory::model::Spec,
            player::camera::NEAR_PLANE,
            weapon::aim::{AimView, SightLine, aimed},
        };
        let mut bench = Bench::new();
        let rifle = bench.rifle(WeaponSlot::Sling);
        let view = AimView {
            eye: Vec3::ZERO,
            turn: Quat::IDENTITY,
            blend: 1.0,
            low: 0.0,
            crouch: 0.0,
            point: 0.0,
        };
        for raised in [1, 0] {
            let mut spec = Spec::of(&bench.items, &bench.defs, rifle);
            for part in &mut spec.parts {
                if let Some(state) = bench.defs.get(part.def).state("leaf") {
                    part.states[usize::from(state)] = raised;
                }
            }
            let line = SightLine::of(&spec, &bench.defs).unwrap();
            assert_eq!(line.relief, 0.09);
            let at = aimed(Transform::IDENTITY, &line, &view).compute_affine();
            let index = spec
                .parts
                .iter()
                .position(|part| bench.defs.get(part.def).id.ends_with("PRO_LR_REAR"))
                .unwrap();
            let placed = &spec.places(&bench.defs)[index];
            let bounds = bench
                .defs
                .rig_of(bench.defs.get(spec.parts[index].def))
                .zip(placed.pose.as_ref())
                .and_then(|(rig, pose)| rig.bounds(pose, &placed.hidden));
            let Some(bounds) = bounds else {
                eprintln!("skipped: the weapon models are not on disk (git lfs pull)");
                return;
            };
            // The view looks down -Z: how far ahead the nearest of the
            // sight is.
            let seen = bounds.moved(&(at * placed.at));
            let nearest = -seen.max.z;
            println!(
                "rear sight {}: nearest {:.0} mm ahead of the eye (near plane {:.0} mm)",
                if raised == 1 { "raised" } else { "folded" },
                nearest * 1000.0,
                NEAR_PLANE * 1000.0
            );
            assert!(nearest > NEAR_PLANE + 0.01, "{nearest} m");
        }
    }

    /// The state tells every moving part of the weapon, the selector
    /// among them, and the HUD shows the weapon by its name with its
    /// selector and a dash for the rounds nothing counts yet.
    #[test]
    fn the_state_and_the_hud_tell_the_weapon() {
        use crate::{
            inventory::defs::weapon::FireMode,
            ui::hud::weapon::{self as hud, shown},
        };
        let mut bench = Bench::new();
        let rifle = bench.rifle(WeaponSlot::Sling);
        let parts = state::part_states(&bench.items, &bench.defs, rifle);
        // Two sights, the stock's hinge and length, the selector at
        // least.
        assert!(parts.len() >= 5, "{}", parts.len());
        let selector = next_mode(&bench.items, &bench.defs, rifle).unwrap().0;
        assert!(
            parts
                .iter()
                .any(|part| part.part == rifle && part.state == selector && part.value == 0)
        );
        let panel = shown(&bench.items, &bench.defs, rifle).unwrap();
        assert_eq!(panel.name, fitting::name(&bench.items, &bench.defs, rifle));
        assert_eq!(panel.fire_mode, hud::FireMode::Safe);
        assert_eq!(
            panel.fire_modes,
            [
                hud::FireMode::Safe,
                hud::FireMode::Semi,
                hud::FireMode::Auto
            ]
        );
        assert!(!panel.counted && !panel.calibre.is_empty());
        assert_eq!(
            fitting::fire_mode(&bench.items, &bench.defs, rifle),
            Some(FireMode::Safe)
        );
        let state = state::WeaponState {
            weapon: Some((rifle, WeaponSlot::Sling)),
            up: 0.5,
            ..default()
        };
        assert_eq!(state.in_hands(), None);
        let state = state::WeaponState { up: 1.0, ..state };
        assert_eq!(state.in_hands(), Some(rifle));
    }

    /// Handoff W3a, step 6b. Through every state of a weapon and from
    /// each to the next (on its slot, coming up, in the hands ready,
    /// at the eye standing, crouched and prone, going back) the rifle
    /// layer has all of the upper body for as long as the weapon is off
    /// its slot, so the hands are held to the rifle: the right by at
    /// least its steadying share all the way, the left in full whenever
    /// the weapon is in the hands. Before, the layer went as the weapon
    /// started down and the rifle rode a hanging right arm.
    #[test]
    fn both_hands_stay_on_a_held_rifle() {
        use crate::{
            character::animation::rifle::{RifleDrive, RifleLayer, RifleMotion},
            weapon::grip::{RIGHT_WEIGHT, on_the_way_weights},
        };
        let motion = RifleMotion::from_repository();
        let tuning = CarryTuning::from_repository();
        let dt = 1.0 / 60.0;
        let (mut layer, mut drive) = (RifleLayer::default(), RifleDrive::default());
        // (what, the weapon is asked for, aim, crouch, lying, seconds).
        let states = [
            ("on its slot", false, 0.0, 0.0, 0.0, 0.5),
            ("coming up", true, 0.0, 0.0, 0.0, tuning.bring_up_s),
            ("ready", true, 0.0, 0.0, 0.0, 1.0),
            ("to the eye", true, 0.5, 0.0, 0.0, 0.2),
            ("at the eye", true, 1.0, 0.0, 0.0, 1.0),
            ("at the eye, crouched", true, 1.0, 1.0, 0.0, 1.0),
            ("ready, crouched", true, 0.0, 1.0, 0.0, 1.0),
            ("prone", true, 1.0, 0.0, 1.0, 1.0),
            ("ready again", true, 0.0, 0.0, 0.0, 1.0),
            ("going back", false, 0.0, 0.0, 0.0, tuning.put_away_s),
            ("on its slot again", false, 0.0, 0.0, 0.0, 0.5),
            (
                "coming up again",
                true,
                0.0,
                0.0,
                0.0,
                tuning.bring_up_s * 0.5,
            ),
            (
                "going back half way up",
                false,
                0.0,
                0.0,
                0.0,
                tuning.put_away_s,
            ),
        ];
        let mut up = 0.0_f32;
        // What the layer had of the upper body the step before.
        let mut last = 0.0_f32;
        for (what, asked, aim, crouch, lying, seconds) in states {
            let mut held = 0.0;
            for _ in 0..(seconds / dt).ceil() as usize {
                up = if asked {
                    (up + dt / tuning.bring_up_s).min(1.0)
                } else {
                    (up - dt / tuning.put_away_s).max(0.0)
                };
                let off_its_slot = asked || up > 0.0;
                let mix: Vec<_> = held_in(off_its_slot, aim, crouch, lying)
                    .into_iter()
                    .map(|(name, share)| (motion.find(name).unwrap(), share))
                    .collect();
                assert_eq!(mix.is_empty(), !off_its_slot, "{what}");
                drive.hold = mix
                    .iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(hold, _)| *hold);
                drive.mix = mix;
                layer.advance(&motion, &mut drive, dt, dt);
                held = layer.upper + layer.full;
                // Off its slot the layer comes in and never goes: not
                // between holds, and not on the way back down.
                if off_its_slot {
                    assert!(
                        held >= last - 1e-4,
                        "{what}, {up} of the way up: the layer fell from {last} to {held}"
                    );
                    let (right, _) = on_the_way_weights(up);
                    assert!(
                        right >= RIGHT_WEIGHT - 1e-5,
                        "{what}: the right hand has {right}"
                    );
                }
                last = held;
            }
            // In the hands, and on the way back from them, the layer is
            // whole: both hands are held to the rifle in full.
            if asked && seconds >= 1.0 {
                let (_, left) = on_the_way_weights(up);
                assert!(up >= 1.0 && held > 0.99, "{what}: the layer has {held}");
                assert!(left * held > 0.99, "{what}: the left hand has {left}");
            }
            if what == "going back" {
                assert!(
                    up < 0.05 && held > 0.99,
                    "{what}: {up} up, the layer has {held}"
                );
            }
        }
    }

    /// Each part key finds its part on the rifle and steps it; the hand
    /// goes out, stays and comes back with no jump.
    #[test]
    fn the_part_keys_find_their_parts() {
        let mut bench = Bench::new();
        let rifle = bench.rifle(WeaponSlot::Sling);
        let label = |key| {
            let (part, state, to, contact) =
                part_for(&bench.items, &bench.defs, rifle, key).unwrap();
            let def = bench.defs.get(bench.items.get(part).unwrap().def);
            assert!(def.contacts().iter().any(|of| of.name == contact));
            let state = &def.states()[usize::from(state)];
            (state.label.clone(), state.values[usize::from(to)].clone())
        };
        let named = |label: &str, to: &str| (label.to_owned(), to.to_owned());
        assert_eq!(label(PartKey::FoldStock), named("Stock hinge", "Folded"));
        assert_eq!(
            label(PartKey::StockLength),
            named("Stock length", "Extended")
        );

        assert_eq!(part_share(0.0, 0.3, 0.25), 0.0);
        assert_eq!(part_share(0.3, 0.3, 0.25), 1.0);
        assert_eq!(part_share(0.5, 0.3, 0.25), 1.0);
        assert!(part_share(0.85, 0.3, 0.25) < 1e-6);
        let mut last = 0.0;
        for step in 0..=170 {
            let now = part_share(step as f32 * 0.005, 0.3, 0.25);
            assert!((now - last).abs() < 0.03);
            last = now;
        }
    }

    /// A slot's key brings its weapon up and puts it away again; the
    /// other slot's key changes weapons, the first one down before the
    /// second comes up, and never two at once.
    #[test]
    fn the_keys_bring_up_and_put_away() {
        let mut bench = Bench::new();
        let sling = bench.rifle(WeaponSlot::Sling);
        let back = bench.rifle(WeaponSlot::Back);
        assert_eq!(bench.frame(false, None, 0.016), []);
        assert_eq!(
            bench.frame(false, Some(WeaponSlot::Sling), 0.016),
            [Change::Raised(sling, WeaponSlot::Sling)]
        );
        assert_eq!(bench.up(), Some(sling));
        // Up, it is still the sling's: the slot is not free for another.
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), Some(sling));
        assert!(bench.items.carried(sling, WHO));
        // The other key: this one goes down, and only then that one
        // comes up.
        assert_eq!(
            bench.frame(false, Some(WeaponSlot::Back), 0.016),
            [Change::Slung(sling, WeaponSlot::Sling, false)]
        );
        assert_eq!(bench.up(), None);
        assert_eq!(bench.frame(false, None, 0.3), []);
        assert_eq!(
            bench.frame(false, None, 0.3),
            [Change::Raised(back, WeaponSlot::Back)]
        );
        // Its own key puts it away, and nothing comes up after it.
        assert_eq!(
            bench.frame(false, Some(WeaponSlot::Back), 0.016),
            [Change::Slung(back, WeaponSlot::Back, false)]
        );
        for _ in 0..10 {
            assert_eq!(bench.frame(false, None, 0.3), []);
        }
        assert_eq!(bench.up(), None);
        // An empty slot has nothing to bring up.
        let mut bare = Bench::new();
        assert_eq!(
            bare.frame(false, Some(WeaponSlot::Back), 0.016),
            [Change::Refused(Reject::NoWeapon)]
        );
    }

    /// A weapon that lacks a part it needs hangs in its slot and does
    /// not come up, and the reason names the part.
    #[test]
    fn an_incomplete_weapon_is_not_raised() {
        let mut bench = Bench::new();
        let rifle = bench.rifle(WeaponSlot::Sling);
        let barrel = bench
            .items
            .iter()
            .find(|item| bench.defs.get(item.def).id.starts_with("MOD_BARREL"))
            .map(|item| item.id)
            .unwrap();
        // Whole, it comes up; the barrel taken off it while it is up, it
        // goes back.
        assert_eq!(
            bench.frame(false, Some(WeaponSlot::Sling), 0.016),
            [Change::Raised(rifle, WeaponSlot::Sling)]
        );
        // The muzzle device comes off with the barrel it is on.
        fitting::remove(&mut bench.items, barrel).unwrap();
        assert!(fitting::incomplete(&bench.items, &bench.defs, rifle));
        assert_eq!(
            bench.frame(false, None, 0.016),
            [
                Change::Slung(rifle, WeaponSlot::Sling, true),
                Change::Refused(Reject::Incomplete)
            ]
        );
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), Some(rifle));
        assert_eq!(bench.frame(false, None, 1.0), []);
        assert_eq!(
            bench.frame(false, Some(WeaponSlot::Sling), 0.016),
            [Change::Refused(Reject::Incomplete)]
        );
        assert_eq!(bench.up(), None);
        let why = why_incomplete(&bench.items, &bench.defs, rifle);
        assert!(why.starts_with("Weapon incomplete: no "), "{why}");
        assert!(why.contains("barrel"), "{why}");
    }

    /// Something else for the hands slings the weapon and it comes up
    /// again afterwards; a key pressed meanwhile is refused; a weapon the
    /// player put away stays away.
    #[test]
    fn busy_hands_sling_the_weapon_and_take_it_up_again() {
        let mut bench = Bench::new();
        let rifle = bench.rifle(WeaponSlot::Sling);
        bench.frame(false, Some(WeaponSlot::Sling), 0.016);
        assert_eq!(
            bench.frame(true, None, 0.016),
            [Change::Slung(rifle, WeaponSlot::Sling, true)]
        );
        assert_eq!(
            bench.frame(true, Some(WeaponSlot::Sling), 0.016),
            [Change::Refused(Reject::HandsBusy)]
        );
        assert_eq!(bench.frame(true, None, 5.0), []);
        assert_eq!(bench.up(), None);
        assert_eq!(
            bench.frame(false, None, 0.016),
            [Change::Raised(rifle, WeaponSlot::Sling)]
        );
        // Put away by the player, then busy and free again: it stays.
        bench.frame(false, Some(WeaponSlot::Sling), 0.016);
        assert_eq!(bench.frame(true, None, 1.0), []);
        assert_eq!(bench.frame(false, None, 1.0), []);
        assert_eq!(bench.up(), None);
        // Every job of the hands is one of the busy ones.
        let free = (Carrying::default(), Interact::default(), Using::default());
        assert!(!hands_busy(&free.0, &free.1, &free.2, false));
        assert!(hands_busy(&free.0, &free.1, &free.2, true));
        let carrying = Carrying(Some(super::super::carry::Carried {
            item: rifle,
            weight_kg: 1.0,
        }));
        assert!(hands_busy(&carrying, &free.1, &free.2, false));
        // Each two-hand job alone is enough, and none of them is none.
        assert!(!Jobs::default().busy());
        let each = [
            Jobs {
                carrying: true,
                ..default()
            },
            Jobs {
                picking_up: true,
                ..default()
            },
            Jobs {
                working: true,
                ..default()
            },
            Jobs {
                using: true,
                ..default()
            },
            Jobs {
                seated: true,
                ..default()
            },
        ];
        for job in each {
            assert!(job.busy(), "{job:?}");
            // And with it the weapon comes down and stays down.
            let mut bench = Bench::new();
            let rifle = bench.rifle(WeaponSlot::Back);
            bench.frame(false, Some(WeaponSlot::Back), 0.016);
            assert_eq!(bench.up(), Some(rifle));
            bench.frame(job.busy(), None, 0.016);
            assert_eq!(bench.up(), None);
            assert_eq!(
                bench.frame(job.busy(), Some(WeaponSlot::Back), 0.016),
                [Change::Refused(Reject::HandsBusy)]
            );
        }
    }
}
