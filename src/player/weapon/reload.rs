/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player's reloads, checks and clearing of a double feed (handoff
//! W4b): the keys are read, a job is planned (`weapon::reload`), and
//! each frame what the job does is done to the inventory, played on
//! the body's rifle layer and told to the rest of the game.
//!
//! A job is begun only where the trigger could be pressed (the same
//! refusals: a weapon all the way up, no screen open, no sprint, the
//! left hand on the rifle), and while it runs the trigger, the aim, the
//! charging handle, the stock's keys and the selector wait. A sprint, or
//! the weapon put away, cuts it short where it is: the rounds and the
//! magazines are where the last thing done left them, and the body
//! goes to the hold of what it does next.

use bevy::{ecs::system::SystemParam, prelude::*};

use super::{
    super::{Locomotion, Player, body::PlayerBody, vitals::using::UseSaid},
    ChargeHands, PartHands, SelectorHands, WeaponHands,
};
use crate::{
    character::animation::rifle::{PlayAs, RifleDrive, RifleMotion},
    core::{AmmoReadout, Settings},
    input::{Actions, PointerFree},
    inventory::{
        Definitions, Items,
        instance::{Holder, ItemId},
        storage::{Ground, View},
    },
    weapon::{
        faults::ChamberLooked,
        fire::{self, Triggers, WorkAction},
        heat::Air,
        reload::{
            self, HandlingTuning, Hands, MagazineDropped, MagazineIn, MagazineOut, PouchDrawn,
            PouchStowed, ReloadHands, Told, Wanted,
        },
        wear::{Kept, WearTuning, Wearing},
    },
};

/// Everything that is told of a job.
#[derive(SystemParam)]
pub struct Telling<'w> {
    out: MessageWriter<'w, MagazineOut>,
    seated: MessageWriter<'w, MagazineIn>,
    dropped: MessageWriter<'w, MagazineDropped>,
    stowed: MessageWriter<'w, PouchStowed>,
    drawn: MessageWriter<'w, PouchDrawn>,
    work: MessageWriter<'w, WorkAction>,
    looked: MessageWriter<'w, ChamberLooked>,
    said: MessageWriter<'w, UseSaid>,
}

impl Telling<'_> {
    /// Passes on what a job told, but for the takes, which are the
    /// body's.
    fn tell(&mut self, holder: Holder, weapon: ItemId, told: Told) {
        match told {
            Told::Play { .. } => {}
            Told::Out(magazine) => {
                self.out.write(MagazineOut {
                    holder,
                    weapon,
                    magazine,
                });
            }
            Told::In(magazine) => {
                self.seated.write(MagazineIn {
                    holder,
                    weapon,
                    magazine,
                });
            }
            Told::Dropped(magazine) => {
                self.dropped.write(MagazineDropped {
                    holder,
                    weapon,
                    magazine,
                });
            }
            Told::Stowed(magazine) => {
                self.stowed.write(PouchStowed { holder, magazine });
            }
            Told::Drawn(magazine) => {
                self.drawn.write(PouchDrawn { holder, magazine });
            }
            Told::Ask(ask) => {
                self.work.write(WorkAction { weapon, ask });
            }
            Told::Looked => {
                self.looked.write(ChamberLooked { weapon });
            }
            Told::Stopped(text) => {
                self.said.write(UseSaid {
                    text,
                    refused: true,
                });
            }
        }
    }
}

/// What the reload keys ask for this frame.
pub fn wanted(actions: &Actions) -> Option<Wanted> {
    let keys = &actions.weapon;
    [
        (keys.reload, Wanted::Reload),
        (keys.fast_reload, Wanted::FastReload),
        (keys.check_magazine, Wanted::CheckMagazine),
        (keys.check_chamber, Wanted::CheckChamber),
    ]
    .into_iter()
    .find_map(|(pressed, wanted)| pressed.then_some(wanted))
}

/// Whether a holder knows what has stopped a weapon: told everything
/// by the readout, or having looked into the chamber.
pub fn knows(readout: AmmoReadout, looked: bool) -> bool {
    readout == AmmoReadout::Exact || looked
}

/// The clock, the keys, the settings and whether a screen is open.
type Reading<'w> = (
    Res<'w, Time>,
    Res<'w, Actions>,
    Option<Res<'w, Settings>>,
    Res<'w, PointerFree>,
);

type Reloading<'a> = (
    &'a Holder,
    &'a WeaponHands,
    &'a mut ReloadHands,
    &'a mut Ground,
    &'a PartHands,
    &'a SelectorHands,
    &'a ChargeHands,
    &'a Locomotion,
);

/// Reads the reload keys and the two checks' keys, and works the job
/// that is going on.
pub(in crate::player) fn reload(
    (time, actions, settings, pointer): Reading,
    (motion, tuning, defs): (Res<RifleMotion>, Res<HandlingTuning>, Res<Definitions>),
    (mut items, mut triggers): (ResMut<Items>, ResMut<Triggers>),
    (wear, mut kept): (Res<WearTuning>, ResMut<Kept>),
    mut player: Single<Reloading, With<Player>>,
    mut body: Query<&mut RifleDrive, With<PlayerBody>>,
    mut telling: Telling,
) {
    let (holder, hands, work, ground, parts, selector, charge, locomotion) = &mut *player;
    let holder = **holder;
    let weapon = items
        .raised(holder)
        .map(|(id, _)| id)
        .filter(|_| hands.settle <= 0.0);
    let mut drive = body.iter_mut().next();

    // Cut short by a sprint, or by the weapon going away.
    if work
        .0
        .as_ref()
        .is_some_and(|job| Some(job.weapon) != weapon || locomotion.sprinting)
        && let Some(mut job) = work.0.take()
    {
        let mut of = Hands {
            items: &mut items,
            defs: &defs,
            ground,
            holder,
        };
        // A handle that is held back is let go here and now: a weapon
        // that is no longer up is asked nothing.
        for told in job.cancel(&mut of) {
            if let Told::Ask(ask) = told {
                let mut worn = Wearing {
                    tuning: &wear,
                    kept: &mut kept,
                    air: Air::default(),
                };
                fire::work(&mut items, &defs, &mut triggers, &mut worn, job.weapon, ask);
            }
        }
        if let Some(drive) = drive.as_mut() {
            drive.stop = Some(tuning.cut_s);
        }
    }
    let Some(weapon) = weapon else {
        return;
    };

    let hands_free = parts.0.is_none()
        && selector.0.is_none()
        && charge.0.is_none()
        && !locomotion.sprinting
        // No screen is open (as the trigger, handoff W5).
        && !pointer.0
        && drive.is_some();
    if let (Some(wanted), None, true) = (wanted(&actions), &work.0, hands_free) {
        let readout = settings.as_ref().map_or(AmmoReadout::Exact, |settings| {
            settings.interface.ammo_readout
        });
        let looked = kept.get(weapon).is_some_and(|worn| worn.looked);
        let view = View {
            items: &items,
            defs: &defs,
            ground,
            holder,
        };
        let asked = (wanted, knows(readout, looked));
        match reload::plan(&motion, &tuning, &view, &triggers, weapon, asked) {
            Ok(job) => work.0 = Some(job),
            Err(refused) => {
                telling.said.write(UseSaid {
                    text: refused.text().to_owned(),
                    refused: true,
                });
            }
        }
    }

    let Some(job) = work.0.as_mut() else {
        return;
    };
    let due = job.step(time.delta_secs());
    if !due.is_empty() {
        let mut of = Hands {
            items: &mut items,
            defs: &defs,
            ground,
            holder,
        };
        for what in due {
            for told in job.act(&mut of, what) {
                if let (
                    Told::Play {
                        take,
                        rate,
                        from,
                        blend,
                    },
                    Some(drive),
                ) = (&told, drive.as_mut())
                {
                    drive.play = Some(*take);
                    drive.play_as = PlayAs {
                        rate: *rate,
                        from: *from,
                        blend: *blend,
                    };
                }
                telling.tell(holder, weapon, told);
            }
            if job.broken {
                break;
            }
        }
    }
    if job.over() {
        let broken = job.broken;
        let mut of = Hands {
            items: &mut items,
            defs: &defs,
            ground,
            holder,
        };
        for told in job.cancel(&mut of) {
            telling.tell(holder, weapon, told);
        }
        if broken && let Some(drive) = drive.as_mut() {
            drive.stop = Some(tuning.cut_s);
        }
        work.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{player::weapon::stoppage::stopped, weapon::action::Malfunction};

    /// One key, one job; with two down at once the reload is the one.
    #[test]
    fn the_keys_ask_for_their_jobs() {
        let mut actions = Actions::default();
        assert_eq!(wanted(&actions), None);
        actions.weapon.check_chamber = true;
        assert_eq!(wanted(&actions), Some(Wanted::CheckChamber));
        actions.weapon.check_magazine = true;
        assert_eq!(wanted(&actions), Some(Wanted::CheckMagazine));
        actions.weapon.fast_reload = true;
        assert_eq!(wanted(&actions), Some(Wanted::FastReload));
        actions.weapon.reload = true;
        assert_eq!(wanted(&actions), Some(Wanted::Reload));
    }

    /// On `Checked` a stoppage has no name and the reload key does not
    /// clear it until the chamber has been looked into; on `Exact` it
    /// is known at once.
    #[test]
    fn a_look_into_the_chamber_names_the_stoppage() {
        for kind in Malfunction::ALL {
            let checked = AmmoReadout::Checked;
            assert!(!knows(checked, false));
            assert_eq!(stopped(kind, checked, false), "Stopped");
            assert!(knows(checked, true));
            assert_ne!(stopped(kind, checked, true), "Stopped");
            assert!(knows(AmmoReadout::Exact, false));
        }
    }
}
