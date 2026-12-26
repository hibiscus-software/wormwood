/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vehicle's messages as sound.
//!
//! Each message asks the [`Mix`] for the one-shot the vehicle's data
//! gives it, at the place it is about, or switches a held loop on or
//! off. Three things have no message when they begin and are seen in
//! the vehicle's state instead: a panel beginning to move (its messages
//! are sent when it arrives, which is too late for a slam that must meet
//! the end of the travel), a seat being taken, and each sweep of the
//! wipers.

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::vehicle::{
    Cab, Definitions, Occupants, Panels, Vehicle,
    controls::{
        HandbrakeReleased, HandbrakeSet, HornStarted, HornStopped, IgnitionTurned, IndicatorTick,
        SwitchClicked, TransferShifted, WiperPass,
    },
    definition::{
        audio::{About, Cue, Held, When},
        parts::{Reservoir, Role},
    },
    parts::{
        JackLowered, JackRaised, PartFitted, PartRemoved, PartWorkEnded, PartWorkStarted,
        PourStarted, PourStopped, SiphonStarted, SiphonStopped, WheelOnHub, work::Job,
    },
    powertrain::{Backfire, EngineStalled, EngineStarted, EngineStopped, GearChanged, GearGrind},
    wear::{
        EngineSeized, ImpactTaken, LampBroken, LeakStarted, Misfire, RepairEnded, RepairStarted,
        StarterClick, SteamStarted, SteamStopped, TyreFlat, TyrePunctured,
    },
};

use super::{Ear, Holding, Mix, Scene, Sounding, debug::Desk, engine::amp};

/// Every message the vehicle's sound reads. They are the vehicle's own;
/// registering one twice does nothing.
pub(super) fn register(app: &mut App) {
    app.add_message::<StarterClick>()
        .add_message::<EngineStarted>()
        .add_message::<EngineStopped>()
        .add_message::<EngineStalled>()
        .add_message::<EngineSeized>()
        .add_message::<Backfire>()
        .add_message::<Misfire>()
        .add_message::<GearChanged>()
        .add_message::<GearGrind>()
        .add_message::<TransferShifted>()
        .add_message::<HandbrakeSet>()
        .add_message::<HandbrakeReleased>()
        .add_message::<SwitchClicked>()
        .add_message::<IndicatorTick>()
        .add_message::<WiperPass>()
        .add_message::<IgnitionTurned>()
        .add_message::<HornStarted>()
        .add_message::<HornStopped>()
        .add_message::<ImpactTaken>()
        .add_message::<TyrePunctured>()
        .add_message::<TyreFlat>()
        .add_message::<LampBroken>()
        .add_message::<LeakStarted>()
        .add_message::<SteamStarted>()
        .add_message::<SteamStopped>()
        .add_message::<WheelOnHub>()
        .add_message::<PartFitted>()
        .add_message::<PartRemoved>()
        .add_message::<PartWorkStarted>()
        .add_message::<PartWorkEnded>()
        .add_message::<RepairStarted>()
        .add_message::<RepairEnded>()
        .add_message::<PourStarted>()
        .add_message::<PourStopped>()
        .add_message::<SiphonStarted>()
        .add_message::<SiphonStopped>()
        .add_message::<JackRaised>()
        .add_message::<JackLowered>();
}

/// What a message's sound is made with.
#[derive(SystemParam)]
pub(super) struct Say<'w, 's> {
    defs: Res<'w, Definitions>,
    ear: Res<'w, Ear>,
    mix: ResMut<'w, Mix>,
    vehicles: Query<
        'w,
        's,
        (
            &'static Vehicle,
            &'static GlobalTransform,
            &'static mut Sounding,
        ),
    >,
}

impl Say<'_, '_> {
    /// Does `f` with the vehicle as a sound is placed on it; nothing for
    /// a vehicle that does not sound.
    fn with(&mut self, vehicle: Entity, f: impl FnOnce(&Scene, &mut Mix, &mut Sounding)) {
        let Ok((of, place, mut sounding)) = self.vehicles.get_mut(vehicle) else {
            return;
        };
        let def = self.defs.get(of.def);
        let Some(audio) = &def.audio else {
            return;
        };
        let scene = Scene {
            entity: vehicle,
            def,
            audio,
            place,
            ear: self.ear.0,
            inside: sounding.inside,
            open: sounding.open,
        };
        f(&scene, &mut self.mix, &mut sounding);
    }

    /// The cue's one-shot, `gain` times as loud as the data has it.
    fn cue(&mut self, vehicle: Entity, cue: Cue, about: About, gain: f32) {
        self.with(vehicle, |scene, mix, _| {
            if let Some(shot) = scene.audio.cues.get(&cue) {
                scene.shot(mix, shot, about, gain, None);
            }
        });
    }

    /// Switches a held loop on or off.
    fn hold(&mut self, vehicle: Entity, held: Held, about: About, on: bool) {
        self.with(vehicle, |scene, _, sounding| {
            sounding.holding.retain(|holding| holding.held != held);
            if on && let Some(sound) = scene.audio.held.get(&held) {
                sounding.holding.push(Holding {
                    held,
                    local: scene.def.sound_place(&sound.at, about),
                });
            }
        });
    }
}

fn wheel(wheel: usize) -> About {
    About {
        wheel: Some(wheel),
        ..default()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn powertrain_said(
    mut say: Say,
    mut clicks: MessageReader<StarterClick>,
    mut started: MessageReader<EngineStarted>,
    mut stopped: MessageReader<EngineStopped>,
    mut stalled: MessageReader<EngineStalled>,
    mut seized: MessageReader<EngineSeized>,
    mut backfires: MessageReader<Backfire>,
    mut misfires: MessageReader<Misfire>,
    mut gears: MessageReader<GearChanged>,
    mut grinds: MessageReader<GearGrind>,
) {
    let about = About::default();
    for said in clicks.read() {
        say.cue(said.vehicle, Cue::StarterClick, about, 1.0);
    }
    for said in started.read() {
        say.with(said.vehicle, |_, _, sounding| {
            sounding.stalled = false;
            sounding.since_start = 0.0;
        });
        say.cue(said.vehicle, Cue::EngineStarted, about, 1.0);
    }
    for said in stopped.read() {
        say.cue(said.vehicle, Cue::EngineStopped, about, 1.0);
    }
    let dead = stalled
        .read()
        .map(|said| said.vehicle)
        .chain(seized.read().map(|said| said.vehicle));
    for vehicle in dead.collect::<Vec<_>>() {
        say.with(vehicle, |_, _, sounding| sounding.stalled = true);
        say.cue(vehicle, Cue::EngineStalled, about, 1.0);
    }
    for said in backfires.read() {
        say.cue(said.vehicle, Cue::Backfire, about, 1.0);
    }
    for said in misfires.read() {
        // The loops dip for the turns that missed, and it pops, but not
        // at every one of a run of them.
        say.with(said.vehicle, |scene, mix, sounding| {
            let engine = &scene.audio.engine;
            sounding.misfire_left = engine.misfire_s * said.turns.max(1) as f32;
            if sounding.since_pop >= scene.audio.misfire_every_s
                && let Some(shot) = scene.audio.cues.get(&Cue::Misfire)
            {
                sounding.since_pop = 0.0;
                scene.shot(mix, shot, about, 1.0, None);
            }
        });
    }
    for said in gears.read() {
        // The message is also sent for the transfer case, which has its
        // own.
        let mut changed = false;
        say.with(said.vehicle, |_, _, sounding| {
            changed = sounding.gear != said.gear;
            sounding.gear = said.gear;
        });
        if changed {
            say.cue(said.vehicle, Cue::GearChanged, about, 1.0);
        }
    }
    for said in grinds.read() {
        say.cue(said.vehicle, Cue::GearGrind, about, 1.0);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn cab_said(
    mut say: Say,
    mut transfers: MessageReader<TransferShifted>,
    mut set: MessageReader<HandbrakeSet>,
    mut released: MessageReader<HandbrakeReleased>,
    mut switches: MessageReader<SwitchClicked>,
    mut ticks: MessageReader<IndicatorTick>,
    mut keys: MessageReader<IgnitionTurned>,
    mut horns: MessageReader<HornStarted>,
    mut quiet: MessageReader<HornStopped>,
) {
    let about = About::default();
    for said in transfers.read() {
        say.cue(said.vehicle, Cue::TransferShifted, about, 1.0);
    }
    for said in set.read() {
        say.cue(said.vehicle, Cue::HandbrakeSet, about, 1.0);
    }
    for said in released.read() {
        say.cue(said.vehicle, Cue::HandbrakeReleased, about, 1.0);
    }
    for said in switches.read() {
        say.cue(said.vehicle, Cue::SwitchClicked, about, 1.0);
    }
    for said in ticks.read() {
        let cue = if said.lit {
            Cue::IndicatorOn
        } else {
            Cue::IndicatorOff
        };
        say.cue(said.vehicle, cue, about, 1.0);
    }
    for said in keys.read() {
        say.cue(said.vehicle, Cue::KeyTurned, about, 1.0);
    }
    for said in horns.read() {
        say.hold(said.vehicle, Held::Horn, about, true);
    }
    for said in quiet.read() {
        say.hold(said.vehicle, Held::Horn, about, false);
    }
}

/// How loud an impact is for its closing speed, km/h.
pub fn impact_gain(quietest_db: f32, (least, most): (f32, f32), kmh: f32) -> f32 {
    let share = ((kmh - least) / (most - least).max(1e-3)).clamp(0.0, 1.0);
    amp(quietest_db * (1.0 - share))
}

pub(super) fn body_said(
    mut say: Say,
    mut impacts: MessageReader<ImpactTaken>,
    mut punctures: MessageReader<TyrePunctured>,
    mut hubs: MessageReader<WheelOnHub>,
    mut fitted: MessageReader<PartFitted>,
    mut removed: MessageReader<PartRemoved>,
) {
    for said in impacts.read() {
        say.with(said.vehicle, |scene, mix, _| {
            let audio = scene.audio;
            if let Some(shot) = audio.cues.get(&Cue::Impact) {
                let gain = impact_gain(audio.impact_gain_db, audio.impact_kmh, said.strength);
                scene.shot(mix, shot, About::default(), gain, None);
            }
        });
    }
    for said in punctures.read() {
        // A slow puncture is not heard; a flat is heard in the tyre's
        // loop (`rolling`).
        if !said.slow {
            say.cue(said.vehicle, Cue::TyreBurst, wheel(said.wheel), 1.0);
        }
    }
    for said in hubs.read() {
        say.cue(said.vehicle, Cue::WheelOnHub, wheel(said.wheel), 1.0);
    }
    let slots = fitted
        .read()
        .map(|said| (said.vehicle, said.slot))
        .chain(removed.read().map(|said| (said.vehicle, said.slot)));
    for (vehicle, slot) in slots.collect::<Vec<_>>() {
        say.with(vehicle, |scene, mix, _| {
            let id = scene
                .def
                .fittings
                .as_ref()
                .and_then(|fittings| fittings.slots.get(slot))
                .map(|slot| slot.id.as_str());
            let sound = scene
                .audio
                .fitted
                .iter()
                .find(|fitted| Some(fitted.slot.as_str()) == id);
            if let Some(fitted) = sound {
                let about = About {
                    slot: Some(slot),
                    ..default()
                };
                scene.shot(mix, &fitted.shot, about, 1.0, None);
            }
        });
    }
}

/// The loop a job is heard as, and what it is about.
pub fn job_sound(def: &crate::vehicle::VehicleDef, job: Job) -> (Held, About) {
    let slot_of = |role: Role| {
        def.fittings
            .as_ref()
            .and_then(|fittings| fittings.slots.iter().position(|slot| slot.role == role))
    };
    let at_slot = |slot: usize| About {
        slot: Some(slot),
        ..default()
    };
    let into = |reservoir: Reservoir| About {
        reservoir: Some(reservoir),
        ..default()
    };
    match job {
        Job::Fit(slot) | Job::Remove(slot) => {
            let role = def
                .fittings
                .as_ref()
                .and_then(|fittings| fittings.slots.get(slot))
                .map(|slot| slot.role);
            let held = match role {
                Some(Role::Wheel(_) | Role::Spare) => Held::WheelNuts,
                _ => Held::Wrench,
            };
            (held, at_slot(slot))
        }
        Job::Jack { wheel: at, .. } => (Held::Jack, wheel(at)),
        Job::Pour(Reservoir::Fuel(tank)) => (Held::PourFuel, into(Reservoir::Fuel(tank))),
        Job::Pour(reservoir) => (Held::PourWater, into(reservoir)),
        Job::Drain => (Held::PourWater, into(Reservoir::Coolant)),
        Job::Siphon(tank) => (Held::Siphon, into(Reservoir::Fuel(tank))),
        Job::RepairEngine => (
            Held::Wrench,
            slot_of(Role::Plugs).map(at_slot).unwrap_or_default(),
        ),
        Job::PatchTyre(slot) => (Held::Wrench, at_slot(slot)),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn work_said(
    mut say: Say,
    mut work: MessageReader<PartWorkStarted>,
    mut worked: MessageReader<PartWorkEnded>,
    mut repairs: MessageReader<RepairStarted>,
    mut repaired: MessageReader<RepairEnded>,
    mut pours: MessageReader<PourStarted>,
    mut poured: MessageReader<PourStopped>,
    mut siphons: MessageReader<SiphonStarted>,
    mut siphoned: MessageReader<SiphonStopped>,
) {
    let jobs = work
        .read()
        .map(|said| (said.vehicle, said.job, true))
        .chain(repairs.read().map(|said| (said.vehicle, said.job, true)))
        .chain(pours.read().map(|said| (said.vehicle, said.job, true)))
        .chain(
            siphons
                .read()
                .map(|said| (said.vehicle, Job::Siphon(said.tank), true)),
        )
        .chain(worked.read().map(|said| (said.vehicle, said.job, false)))
        .chain(repaired.read().map(|said| (said.vehicle, said.job, false)))
        .chain(poured.read().map(|said| (said.vehicle, said.job, false)))
        .chain(
            siphoned
                .read()
                .map(|said| (said.vehicle, Job::Siphon(said.tank), false)),
        );
    for (vehicle, job, on) in jobs.collect::<Vec<_>>() {
        let mut sound = None;
        say.with(vehicle, |scene, _, _| {
            sound = Some(job_sound(scene.def, job))
        });
        if let Some((held, about)) = sound {
            say.hold(vehicle, held, about, on);
        }
    }
}

type Watched<'a> = (
    Entity,
    &'a Vehicle,
    &'a GlobalTransform,
    &'a mut Sounding,
    Option<&'a Panels>,
    Option<&'a Occupants>,
    Option<&'a Cab>,
);

/// What is seen and not told: a panel beginning to move, a seat taken,
/// a sweep of the wipers beginning. And the debug panel's buttons.
pub(super) fn watch(
    defs: Res<Definitions>,
    ear: Res<Ear>,
    mut mix: ResMut<Mix>,
    mut desk: ResMut<Desk>,
    mut vehicles: Query<Watched>,
) {
    let fire = std::mem::take(&mut desk.fire);
    for (entity, vehicle, place, mut sounding, panels, seats, cab) in &mut vehicles {
        let def = defs.get(vehicle.def);
        let Some(audio) = &def.audio else {
            continue;
        };
        let scene = Scene {
            entity,
            def,
            audio,
            place,
            ear: ear.0,
            inside: sounding.inside,
            open: sounding.open,
        };
        let fresh = sounding.fresh;
        sounding.fresh = false;

        if let Some(panels) = panels {
            sounding.panels.resize(panels.0.len(), false);
            for (index, state) in panels.0.iter().enumerate() {
                let was = std::mem::replace(&mut sounding.panels[index], state.open);
                if fresh || was == state.open {
                    continue;
                }
                let Some(panel) = def.panels.get(index) else {
                    continue;
                };
                let Some(sound) = audio.panels.iter().find(|sound| sound.panel == panel.id) else {
                    continue;
                };
                let way = if state.open {
                    &sound.open
                } else {
                    &sound.close
                };
                if let Some((shot, when)) = way {
                    let fraction = state.fraction();
                    let to_go = if state.open { 1.0 - fraction } else { fraction };
                    let lands_in = (*when == When::Lands).then_some(panel.seconds * to_go);
                    let about = About {
                        panel: Some(index),
                        ..default()
                    };
                    scene.shot(&mut mix, shot, about, 1.0, lands_in);
                }
            }
        }

        if let Some(seats) = seats {
            sounding.seats.resize(seats.0.len(), false);
            for (index, seat) in seats.0.iter().enumerate() {
                let was = std::mem::replace(&mut sounding.seats[index], seat.is_some());
                if !fresh
                    && !was
                    && seat.is_some()
                    && let Some(shot) = audio.cues.get(&Cue::SeatTaken)
                {
                    let about = About {
                        seat: Some(index),
                        ..default()
                    };
                    scene.shot(&mut mix, shot, about, 1.0, None);
                }
            }
        }

        if let Some(cab) = cab {
            // A sweep begins as the arms leave their rest and as they
            // turn at the far end.
            let (before, now) = (sounding.wiper_phase, cab.wiper_phase);
            sounding.wiper_phase = now;
            let begins =
                now > 0.0 && (before <= 0.0 || now < before || (before < 0.5) != (now < 0.5));
            if !fresh
                && begins
                && let Some(shot) = audio.cues.get(&Cue::WiperSweep)
            {
                scene.shot(&mut mix, shot, About::default(), 1.0, None);
            }
        }

        for (_, label) in fire.iter().filter(|(of, _)| *of == entity) {
            let shots = audio.shots();
            let Some((_, shot)) = shots.iter().find(|(name, _)| name == label) else {
                continue;
            };
            let subject = label.split(' ').next().unwrap_or_default();
            let about = About {
                wheel: Some(0),
                seat: Some(0),
                reservoir: Some(Reservoir::Coolant),
                panel: def.panels.iter().position(|panel| panel.id == subject),
                slot: def
                    .fittings
                    .as_ref()
                    .and_then(|fittings| fittings.slots.iter().position(|slot| slot.id == subject)),
            };
            scene.shot(&mut mix, shot, about, 1.0, None);
        }
    }
}
