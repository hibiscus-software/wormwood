/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the player is told of a stoppage (handoff W6), in the HUD's
//! feed: the UI guide has no place of its own for it. How much is told
//! follows the ammunition readout (`Settings.interface.ammo_readout`):
//! `Exact` names the stoppage at once; `Checked` says only that the
//! weapon has stopped, and names it once the chamber has been looked
//! into (`weapon::faults::ChamberLooked`).

use bevy::prelude::*;

use super::super::{Player, vitals::using::UseSaid};
use crate::{
    core::{AmmoReadout, Settings},
    inventory::{
        Items,
        instance::{Holder, ItemId, Location},
    },
    weapon::{
        action::Malfunction,
        faults::{self, ChamberLooked, StoppageCleared, WeaponStopped, WeaponUnfit},
        fire::Triggers,
        wear::{Kept, Role},
    },
};

/// What is said of a weapon that has stopped: its stoppage by name to
/// one who is told everything or has looked, and no more than that it
/// has stopped to anyone else.
pub fn stopped(kind: Malfunction, readout: AmmoReadout, looked: bool) -> &'static str {
    if looked || readout == AmmoReadout::Exact {
        faults::label(kind)
    } else {
        "Stopped"
    }
}

/// What is said of a weapon too worn to fire.
pub fn unfit(part: Role) -> &'static str {
    match part {
        Role::Upper => "Upper receiver worn out",
        _ => "Barrel worn out",
    }
}

/// The messages a stoppage is told by.
type Heard<'w, 's> = (
    MessageReader<'w, 's, WeaponStopped>,
    MessageReader<'w, 's, StoppageCleared>,
    MessageReader<'w, 's, WeaponUnfit>,
    MessageReader<'w, 's, ChamberLooked>,
);

/// Says in the feed what has happened to the weapon in the player's
/// hands.
pub(in crate::player) fn say(
    (mut stops, mut clears, mut unfits, mut looks): Heard,
    (items, triggers, kept): (Res<Items>, Res<Triggers>, Res<Kept>),
    settings: Option<Res<Settings>>,
    holder: Single<&Holder, With<Player>>,
    mut said: MessageWriter<UseSaid>,
) {
    let readout = settings.map_or(AmmoReadout::Exact, |settings| {
        settings.interface.ammo_readout
    });
    let mine = |weapon: ItemId| {
        matches!(
            items.get(weapon).map(|item| item.loc),
            Some(Location::Raised(who, _)) if who == **holder
        )
    };
    let looked = |weapon: ItemId| kept.get(weapon).is_some_and(|worn| worn.looked);
    let mut say = |text: &str, refused: bool| {
        said.write(UseSaid {
            text: text.to_owned(),
            refused,
        });
    };
    for stop in stops.read().filter(|stop| mine(stop.weapon)) {
        // Newly stopped, nobody has looked yet.
        let looked = stop.again && looked(stop.weapon);
        say(stopped(stop.kind, readout, looked), true);
    }
    for look in looks.read().filter(|look| mine(look.weapon)) {
        if let Some(kind) = triggers.stopped(look.weapon) {
            say(faults::label(kind), true);
        }
    }
    for unfit_for in unfits.read().filter(|unfit| mine(unfit.weapon)) {
        say(unfit(unfit_for.part), true);
    }
    for _ in clears.read().filter(|clear| mine(clear.weapon)) {
        say("Stoppage cleared", false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Exact` names a stoppage at once; `Checked` only once the
    /// chamber has been looked into.
    #[test]
    fn a_stoppage_is_named_to_one_who_knows() {
        for kind in Malfunction::ALL {
            let name = faults::label(kind);
            assert_eq!(stopped(kind, AmmoReadout::Exact, false), name);
            assert_eq!(stopped(kind, AmmoReadout::Checked, false), "Stopped");
            assert_eq!(stopped(kind, AmmoReadout::Checked, true), name);
            assert_ne!(name, "Stopped");
        }
        assert_ne!(unfit(Role::Barrel), unfit(Role::Upper));
    }
}
