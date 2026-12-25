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
//! The body shows it ([`show`]): it bears the holder's weapons
//! (`weapon::held`), and its rifle layer is in the holds the weapon in
//! its hands asks for (`weapon::aim::holds`).

use bevy::prelude::*;

use super::{
    CharacterState, Locomotion, Player, Posture, Stance, body::PlayerBody, carry::Carrying,
    interact::Interact, seat::Seated, vitals::using::UseSaid, vitals::using::Using,
};
use crate::{
    character::{
        animation::rifle::{RifleDrive, RifleMotion, WantsRifle},
        debug::rifle::RifleReview,
        model::{Character, CharacterLibrary},
    },
    core::Settings,
    input::Actions,
    inventory::{
        Definitions, Items, fitting,
        instance::{Holder, ItemId, WeaponSlot},
        placement::Reject,
    },
    weapon::{
        AimEnded, AimStarted, WeaponRaised, WeaponSlung,
        aim::{AimBlend, AimTuning, holds},
        carry::{CarryTuning, ease},
        held::{Bearer, HeldRifle},
    },
};

/// What the player's hands are to do with the weapons, between frames.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
#[require(AimBlend)]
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
    carrying.0.is_some()
        || interact.pick_up.is_some()
        || interact.work.is_some()
        || using.0.is_some()
        || seated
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

type Aimer<'a> = (
    &'a Holder,
    &'a WeaponHands,
    &'a mut AimBlend,
    &'a Locomotion,
    &'a CharacterState,
    &'a Posture,
);

/// Reads the aim button and moves the aim on.
pub(super) fn aim(
    time: Res<Time>,
    (actions, settings): (Res<Actions>, Res<Settings>),
    (tuning, defs, items): (Res<AimTuning>, Res<Definitions>, Res<Items>),
    mut player: Single<Aimer, With<Player>>,
    mut latched: Local<bool>,
    (mut started, mut ended): (MessageWriter<AimStarted>, MessageWriter<AimEnded>),
) {
    let (holder, hands, blend, locomotion, state, posture) = &mut *player;
    let weapon = items.raised(**holder).map(|(id, _)| id);
    let up = weapon.is_some() && hands.settle <= 0.0;
    let free = state.grounded && !locomotion.sprinting && **posture != Posture::Airborne;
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

/// How far down the body is lying: 1 prone, 0 on its feet.
fn lying(posture: Posture) -> f32 {
    match posture {
        Posture::Prone => 1.0,
        Posture::ToProne { progress, .. } => ease(progress),
        Posture::FromProne { progress, .. } => 1.0 - ease(progress),
        Posture::Upright | Posture::Airborne => 0.0,
    }
}

/// The player's body and what of it the weapons need.
type Body<'a> = (
    Entity,
    &'a Character,
    Option<&'a Bearer>,
    &'a mut RifleDrive,
    Has<WantsRifle>,
);

/// Has the player's body bear the player's weapons and hold the one
/// that is up.
pub(super) fn show(
    mut commands: Commands,
    (items, motion, library): (Res<Items>, Res<RifleMotion>, Res<CharacterLibrary>),
    review: Option<Res<RifleReview>>,
    player: Single<(&Holder, &AimBlend, &Stance, &Posture), With<Player>>,
    mut body: Query<Body, With<PlayerBody>>,
    rifles: Query<&HeldRifle>,
) {
    let (holder, aim, stance, posture) = *player;
    let holder = *holder;
    let Some((entity, character, bearer, mut drive, has_rifle)) = body.iter_mut().next() else {
        return;
    };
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
        .any(|held| held.holder == entity && held.weapon.is_some() && held.up > 0.0);
    let wants = raised || on_its_way;
    if wants != has_rifle {
        if wants {
            commands.entity(entity).insert(WantsRifle);
        } else {
            commands.entity(entity).remove::<WantsRifle>();
        }
    }
    // The holds the weapon is in, and the one with most of it.
    let mut mix: Vec<_> = if raised {
        holds(aim.blend(), stance.height, lying(*posture))
            .into_iter()
            .filter(|(_, share)| *share > 0.0)
            .filter_map(|(name, share)| Some((motion.find(name)?, share)))
            .collect()
    } else {
        Vec::new()
    };
    let hold = mix
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(hold, _)| *hold);
    // In one hold alone the layer needs no mix.
    if mix.len() == 1 {
        mix.clear();
    }
    if drive.hold != hold {
        drive.hold = hold;
    }
    if drive.mix != mix {
        drive.mix = mix;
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

    /// Lying down takes the whole body's take in as the body goes down
    /// and gives it back as it gets up.
    #[test]
    fn lying_follows_the_posture() {
        assert_eq!(lying(Posture::Upright), 0.0);
        assert_eq!(lying(Posture::Airborne), 0.0);
        assert_eq!(lying(Posture::Prone), 1.0);
        let down = |progress| {
            lying(Posture::ToProne {
                progress,
                from_crouch: false,
            })
        };
        let up = |progress| {
            lying(Posture::FromProne {
                progress,
                to_crouch: false,
                to: 0.0,
            })
        };
        assert_eq!((down(0.0), down(1.0)), (0.0, 1.0));
        assert_eq!((up(0.0), up(1.0)), (1.0, 0.0));
        assert!((down(0.5) - 0.5).abs() < 1e-6 && (up(0.5) - 0.5).abs() < 1e-6);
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
    }
}
