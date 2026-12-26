/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a weapon sounds like (weapon handoff W7).
//!
//! Everything here is driven by `assets/data/weapon_audio.ron`, keyed by
//! the weapon's and the part's item id; a weapon without an entry is
//! silent. It reads the weapons' messages and state and changes nothing
//! of them.
//!
//! - [`shot`]: the shot by where it is heard from: its close set, the
//!   tail by the trees round the shooter, the far versions, the wash
//!   under a long burst, and the delay of all of it.
//! - [`bullets`]: the crack of a bullet going by, the sound of what it
//!   strikes, and a spent case landing.
//! - [`handling`]: every hand action on the weapon and its ammunition,
//!   and the stoppages.
//! - [`heat`]: hot metal ticking.
//! - [`book`]: what has been asked for and what of it plays: the delay,
//!   the takes, and who gives way when there are too many.
//! - [`voices`]: the book's orders played through bevy_seedling.
//! - [`debug`]: the Weapon tab's Audio section.
//!
//! What the vehicles' sound had already is used as it is: the sound
//! bank, the takes and their variation (`audio::engine`), and the cab
//! between a sound and the listener (`audio::vehicle::cabin`).
//!
//! See `docs/decisions/0054-weapon-audio.md`.

pub mod book;
pub mod bullets;
pub mod data;
mod debug;
pub mod handling;
pub mod heat;
pub mod shot;
#[cfg(test)]
mod tests;
pub mod voices;

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::{
    inventory::{
        Definitions, Items,
        instance::{Holder, ItemId, Location},
        world::{HolderPose, WorldItem},
    },
    weapon::held::HeldRifle,
};

use super::vehicle::VehicleSoundSystems;

pub use data::WeaponAudio;

/// Everything that asks for a weapon's sound, in `Update` after the
/// vehicles have said how far the listener is inside each cab.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WeaponSoundSystems;

/// Where a weapon is, for a sound that is made at it.
#[derive(SystemParam)]
pub struct Whereabouts<'w, 's> {
    items: Res<'w, Items>,
    rifles: Query<'w, 's, (&'static HeldRifle, &'static GlobalTransform)>,
    lying: Query<'w, 's, (&'static WorldItem, &'static GlobalTransform)>,
    holders: Query<'w, 's, (&'static Holder, &'static HolderPose)>,
}

impl Whereabouts<'_, '_> {
    /// Where a weapon (or what a part is fitted to) is, and the way it
    /// points if it is shown: in somebody's hands or on them, or lying
    /// in the world. Nothing for one in a pack.
    pub fn placed(&self, weapon: ItemId) -> Option<(Vec3, Option<Vec3>)> {
        let whole = self.items.whole(weapon);
        let shown =
            |place: &GlobalTransform| (place.translation(), Some(place.forward().as_vec3()));
        if let Some((_, place)) = self
            .rifles
            .iter()
            .find(|(held, _)| held.weapon.is_some_and(|(id, _)| id == whole))
        {
            return Some(shown(place));
        }
        match self.items.get(whole)?.loc {
            Location::World => self
                .lying
                .iter()
                .find(|(item, _)| item.0 == whole)
                .map(|(_, place)| shown(place)),
            Location::Worn(holder)
            | Location::Hands(holder)
            | Location::Slung(holder, _)
            | Location::Raised(holder, _) => self
                .holders
                .iter()
                .find(|(who, _)| **who == holder)
                .map(|(_, pose)| (pose.chest, None)),
            Location::Cell(..) | Location::Fitted { .. } => None,
        }
    }

    pub fn of(&self, weapon: ItemId) -> Option<Vec3> {
        self.placed(weapon).map(|(at, _)| at)
    }
}

pub(super) fn build(app: &mut App) {
    build_asks(app);
    voices::build(app);
    debug::build(app);
}

/// What is asked for, without the playing of it: what the tests run.
pub(super) fn build_asks(app: &mut App) {
    app.insert_resource(WeaponAudio::load())
        .init_resource::<book::Book>()
        .init_resource::<shot::Runs>()
        .configure_sets(
            Update,
            WeaponSoundSystems
                .after(VehicleSoundSystems)
                .run_if(resource_exists::<Items>)
                .run_if(resource_exists::<Definitions>),
        )
        .add_systems(
            Update,
            (
                shot::shots,
                shot::washes,
                bullets::passes,
                bullets::strikes,
                bullets::cases,
                handling::said,
                handling::rounds,
                handling::magazines,
                handling::parts,
                heat::tick,
            )
                .chain()
                .in_set(WeaponSoundSystems),
        );
}
