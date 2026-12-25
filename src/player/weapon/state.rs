/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the player's weapon is doing, for whoever needs to know (the
//! HUD, the Weapon tab, W4's trigger, the stage 13 camera): written
//! once a frame after the hands, the aim, the parts and the selector
//! have had their say.

use bevy::prelude::*;

use super::super::{LocomotionState, Player, Posture, Stance, body::PlayerBody};
use crate::{
    inventory::{
        Definitions, Items,
        defs::weapon::FireMode,
        fitting,
        instance::{Holder, ItemId, WeaponSlot},
    },
    weapon::{
        aim::{AimBlend, holds},
        held::HeldRifle,
        muzzle::{Bore, MuzzleBlock},
    },
};

/// One moving part of the weapon in the hands as it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartState {
    /// The part, and which of its states (its place in the part's
    /// definition).
    pub part: ItemId,
    pub state: u8,
    pub value: u8,
}

/// The player's weapon, this frame.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct WeaponState {
    /// The weapon that is up, or on its way up or down, and the slot it
    /// is of.
    pub weapon: Option<(ItemId, WeaponSlot)>,
    /// How far up to the hands it is: 0 in its slot, 1 in the hands.
    pub up: f32,
    /// The hold that has most of the body (`weapon::aim::READY` and the
    /// rest); none without a weapon in the hands.
    pub hold: Option<&'static str>,
    /// How far it is from the ready to the eye, 0 to 1, eased.
    pub aim: f32,
    /// Something is so far into the muzzle's way that it cannot be
    /// aimed.
    pub muzzle_blocked: bool,
    /// Where its selector is.
    pub fire_mode: Option<FireMode>,
    /// Its moving parts: the sights, the stock, the selector and the
    /// rest.
    pub parts: Vec<PartState>,
    /// Where the rifle is, in the space of the player's body, as it was
    /// last placed (`weapon::held::place`, after the pose, so the frame
    /// before): for whoever brings the body to the rifle (handoff 12c).
    /// Nothing while no weapon is off its slot.
    pub placed: Option<Transform>,
    /// Where the butt pad's `shoulder` contact then is, in the same
    /// space: where the shoulder is to meet the stock. Nothing without
    /// a stock.
    pub shoulder: Option<Vec3>,
}

impl WeaponState {
    /// The weapon is in the hands, all the way.
    pub fn in_hands(&self) -> Option<ItemId> {
        self.weapon.filter(|_| self.up >= 1.0).map(|(id, _)| id)
    }
}

/// The states of every part of a weapon.
pub fn part_states(items: &Items, defs: &Definitions, weapon: ItemId) -> Vec<PartState> {
    fitting::parts(items, defs, weapon)
        .into_iter()
        .filter_map(|part| Some((part, items.get(part)?)))
        .flat_map(|(part, item)| {
            item.states
                .iter()
                .enumerate()
                .map(move |(state, value)| PartState {
                    part,
                    state: state as u8,
                    value: *value,
                })
        })
        .collect()
}

type Told<'a> = (
    &'a Holder,
    &'a AimBlend,
    &'a Stance,
    &'a Posture,
    &'a mut WeaponState,
    &'a mut LocomotionState,
);

/// Writes [`WeaponState`], and the weapon's part of [`LocomotionState`].
pub(in crate::player) fn tell(
    (items, defs): (Res<Items>, Res<Definitions>),
    mut player: Single<Told, With<Player>>,
    body: Query<(Entity, Option<&MuzzleBlock>), With<PlayerBody>>,
    rifles: Query<&HeldRifle>,
    placed: Query<(&HeldRifle, &Transform, Option<&Bore>)>,
) {
    let (holder, aim, stance, posture, state, locomotion) = &mut *player;
    let body = body.iter().next();
    // The one in the hands, or else the one that is on its way down.
    let shown = body.and_then(|(body, _)| {
        rifles
            .iter()
            .filter(|held| held.holder == body && held.up > 0.0)
            .filter_map(|held| Some((held.weapon?, held.up)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    });
    let raised = items.raised(**holder);
    let weapon = raised.or(shown.map(|(weapon, _)| weapon));
    let up = match (weapon, shown) {
        (Some(weapon), Some((moving, up))) if weapon == moving => up,
        _ => 0.0,
    };
    let blend = if raised.is_some() { aim.blend() } else { 0.0 };
    let hold = raised.and_then(|_| {
        holds(blend, stance.height, posture.lying())
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(name, _)| name)
    });
    let blocked =
        raised.is_some() && body.is_some_and(|(_, block)| block.is_some_and(|b| b.blocked));
    let mode = weapon.and_then(|(id, _)| fitting::fire_mode(&items, &defs, id));

    if items.is_changed() || state.weapon != weapon {
        let parts = weapon.map_or_else(Vec::new, |(id, _)| part_states(&items, &defs, id));
        if state.parts != parts {
            state.parts = parts;
        }
    }
    if state.weapon != weapon {
        state.weapon = weapon;
    }
    if state.up != up {
        state.up = up;
    }
    if state.hold != hold {
        state.hold = hold;
    }
    if state.aim != blend {
        state.aim = blend;
    }
    if state.muzzle_blocked != blocked {
        state.muzzle_blocked = blocked;
    }
    if state.fire_mode != mode {
        state.fire_mode = mode;
    }
    // The rifle that is most in the hands, where it was last placed.
    let (at, shoulder) = body
        .and_then(|(body, _)| {
            placed
                .iter()
                .filter(|(held, ..)| held.holder == body && held.up > 0.0)
                .max_by(|a, b| a.0.up.total_cmp(&b.0.up))
        })
        .map_or((None, None), |(_, at, bore)| {
            let shoulder = bore.and_then(|bore| bore.shoulder);
            (Some(*at), shoulder.map(|point| at.transform_point(point)))
        });
    if state.placed != at {
        state.placed = at;
    }
    if state.shoulder != shoulder {
        state.shoulder = shoulder;
    }
    locomotion.weapon_up = up;
    locomotion.weapon_aim = blend;
}
