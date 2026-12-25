/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vehicle panel's rows for wear and failure (handoff V7): the
//! scale, the clock and the seed, each condition and the coolant's
//! temperature by hand, a button for each failure and an hour of
//! driving at a press. The panel (`panel`) owns the keys and the text;
//! what a row does and says is here.

use std::fmt::Write as _;

use avian3d::prelude::*;
use bevy::prelude::*;

use super::panel::Said;
use crate::{
    vehicle::{
        Definitions, Drivetrain, Parts, Vehicle, VehicleDef,
        definition::parts::Role,
        wear::{
            EngineSeized, Event, ImpactTaken, LampBroken, LeakStarted, LeakStopped, Misfire,
            RepairEnded, RepairStarted, StarterClick, SteamStarted, SteamStopped, TyreFlat,
            TyrePunctured, Wear, WearClock, WearRun,
            age::{self, Day},
            step, tell,
        },
    },
    weather::WeatherState,
};

/// The rows, in their order.
pub(super) const SCALE: usize = 0;
const CLOCK: usize = 1;
const SEED: usize = 2;
const ENGINE: usize = 3;
const PART: usize = 4;
const HEAT: usize = 5;
const FAIL: usize = 6;
const AGE: usize = 7;
pub(super) const ROWS: usize = 8;

/// How many times over the clock can run.
const CLOCKS: [f32; 4] = [1.0, 10.0, 60.0, 600.0];

/// The failures the button makes.
const FAILS: [&str; 12] = [
    "slow puncture (the Part row's wheel)",
    "burst (the Part row's wheel)",
    "radiator leak",
    "oil leak",
    "fuel leak, left tank",
    "overheat",
    "seize the engine",
    "break the headlamps",
    "foul the plugs",
    "tired battery",
    "flatten the battery",
    "mend everything",
];

/// Which failure and which clock the rows are on.
#[derive(Resource, Default)]
pub(super) struct WearPanel {
    fail: usize,
    clock: usize,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<WearPanel>().add_systems(Update, listen);
}

fn cycle(now: usize, by: f32, count: usize) -> usize {
    (now as i32 + by as i32).rem_euclid(count as i32) as usize
}

/// A press on one of the rows, for the nearest vehicle. `turn` is -1, 0
/// or 1; `slot` is the part the panel's part row is on.
pub(super) fn press(
    world: &mut World,
    vehicle: Entity,
    row: usize,
    (turn, accept): (f32, bool),
    slot: usize,
) {
    let Some(id) = world.get::<Vehicle>(vehicle).map(|vehicle| vehicle.def) else {
        return;
    };
    match row {
        SCALE if turn != 0.0 => {
            let mut defs = world.resource_mut::<Definitions>();
            if let Some(wear) = defs.get_mut(id).wear.as_mut() {
                wear.wear_scale = ((wear.wear_scale / 0.5).round() + turn).max(0.0) * 0.5;
            }
            return;
        }
        CLOCK if turn != 0.0 => {
            let mut panel = world.resource_mut::<WearPanel>();
            panel.clock = cycle(panel.clock, turn, CLOCKS.len());
            let times = CLOCKS[panel.clock];
            world.resource_mut::<WearClock>().0 = times;
            return;
        }
        HEAT if turn != 0.0 => {
            if let Some(mut drivetrain) = world.get_mut::<Drivetrain>(vehicle) {
                drivetrain.temperature = (drivetrain.temperature + 5.0 * turn).clamp(-30.0, 130.0);
            }
            return;
        }
        FAIL if turn != 0.0 => {
            let mut panel = world.resource_mut::<WearPanel>();
            panel.fail = cycle(panel.fail, turn, FAILS.len());
            return;
        }
        _ => {}
    }
    let def = world.resource::<Definitions>().get(id).clone();
    let (Some(fittings), Some(wear)) = (&def.fittings, &def.wear) else {
        return;
    };
    let fail = world.resource::<WearPanel>().fail;
    let air_c = world
        .get_resource::<WeatherState>()
        .map_or(8.0, |air| air.temperature);
    let Some(mut parts) = world.get::<Parts>(vehicle).cloned() else {
        return;
    };
    let mut events = Vec::new();
    let set = |parts: &mut Parts, role: Role, condition: f32| {
        if let Some(fit) = fittings
            .role(role)
            .and_then(|slot| parts.slots[slot].as_mut())
        {
            fit.condition = condition;
        }
    };
    match row {
        SEED if turn != 0.0 => {
            let seed = parts.wear.seed.wrapping_add_signed(turn as i64);
            parts.wear.reseed(seed);
        }
        ENGINE if turn != 0.0 => {
            let steps = (parts.wear.engine / 0.05).round() + turn;
            parts.wear.engine = (steps * 0.05).clamp(0.0, 1.0);
            if turn > 0.0 {
                (parts.wear.seized, parts.wear.kits) = (false, 0);
            }
        }
        PART if turn != 0.0 => {
            if let Some(fit) = parts.slots.get_mut(slot).and_then(Option::as_mut) {
                let steps = (fit.condition / 5.0).round() + turn;
                fit.condition = (steps * 5.0).clamp(0.0, 100.0);
            }
        }
        FAIL if accept => match fail {
            0 | 1 => {
                // The wheel the Part row is on; the front left otherwise.
                let wheel = match fittings.slots.get(slot).map(|slot| slot.role) {
                    Some(Role::Wheel(wheel)) => wheel,
                    _ => 0,
                };
                step::puncture(&def, &mut parts, wheel, fail == 0, &mut events);
            }
            2 => set(&mut parts, Role::Radiator, 30.0),
            3 => parts.wear.oil_leak = wear.impacts.oil_leak_lps,
            4 => parts.wear.fuel_leak[0] = true,
            5 => {
                if let Some(mut drivetrain) = world.get_mut::<Drivetrain>(vehicle) {
                    drivetrain.temperature = wear.heat.boil_c + 1.0;
                }
            }
            6 => step::seize(&mut parts, &mut events),
            7 => {
                for (lamp, broken) in parts.wear.lamps_broken.iter_mut().enumerate() {
                    if !*broken {
                        *broken = true;
                        events.push(Event::LampBroken(lamp));
                    }
                }
            }
            8 => set(&mut parts, Role::Plugs, 15.0),
            9 => set(&mut parts, Role::Battery, 10.0),
            10 => parts.charge = 0.05,
            _ => {
                parts.wear = Wear::new(parts.wear.seed);
                for fit in parts.slots.iter_mut().flatten() {
                    (fit.condition, fit.puncture) = (100.0, None);
                }
            }
        },
        AGE if accept => {
            let mut run = world.get::<WearRun>(vehicle).cloned().unwrap_or_default();
            let mut temperature = world
                .get::<Drivetrain>(vehicle)
                .map_or(air_c, |drivetrain| drivetrain.temperature);
            let day = Day { air_c, choke: 0.0 };
            age::drive(
                &def,
                &mut parts,
                &mut run,
                &mut temperature,
                &age::MIXED,
                &day,
                (3600.0, 0.5),
                &mut events,
            );
            // It is parked again after its hour: the engine as it was.
            parts.wear.run_for = 0.0;
            if let Some(mut drivetrain) = world.get_mut::<Drivetrain>(vehicle) {
                drivetrain.temperature = temperature;
            }
        }
        _ => return,
    }
    if let Some(mut now) = world.get_mut::<Parts>(vehicle) {
        *now = parts;
    }
    tell(world, vehicle, &events);
    world
        .commands()
        .queue_handled(WakeBody(vehicle), bevy::ecs::error::ignore);
    world.flush();
}

/// What a row says.
pub(super) fn line(
    row: usize,
    def: &VehicleDef,
    parts: &Parts,
    panel: &WearPanel,
    slot: usize,
) -> String {
    let mut out = String::new();
    let _ = match row {
        SCALE => write!(
            out,
            "Wear scale      {:.1}",
            def.wear.as_ref().map_or(0.0, |wear| wear.wear_scale)
        ),
        CLOCK => write!(out, "Wear clock      x{:.0}", CLOCKS[panel.clock]),
        SEED => write!(out, "Wear seed       {}", parts.wear.seed),
        ENGINE => write!(
            out,
            "Engine cond.    {:.2}{}",
            parts.wear.engine,
            if parts.wear.seized { " seized" } else { "" }
        ),
        PART => {
            let id = def
                .fittings
                .as_ref()
                .and_then(|fittings| fittings.slots.get(slot))
                .map_or("", |slot| slot.id.as_str());
            match parts.slots.get(slot).and_then(Option::as_ref) {
                Some(fit) => write!(
                    out,
                    "Part cond.      {id} {:.0}%{}",
                    fit.condition,
                    match fit.puncture {
                        Some(left) if left > 0.0 => " leaking",
                        Some(_) => " flat",
                        None => "",
                    }
                ),
                None => write!(out, "Part cond.      {id} off"),
            }
        }
        HEAT => write!(out, "Coolant temp    < 5 C cooler | hotter >"),
        FAIL => write!(out, "Fail (Enter)    {}", FAILS[panel.fail]),
        AGE => write!(out, "Age it an hour of mixed roads (Enter)"),
        _ => Ok(()),
    };
    out
}

/// The readers of the wear's messages.
type WearSaid<'w, 's> = (
    MessageReader<'w, 's, Misfire>,
    MessageReader<'w, 's, SteamStarted>,
    MessageReader<'w, 's, SteamStopped>,
    MessageReader<'w, 's, EngineSeized>,
    MessageReader<'w, 's, StarterClick>,
    MessageReader<'w, 's, TyrePunctured>,
    MessageReader<'w, 's, TyreFlat>,
    MessageReader<'w, 's, ImpactTaken>,
    MessageReader<'w, 's, LeakStarted>,
    MessageReader<'w, 's, LeakStopped>,
    MessageReader<'w, 's, LampBroken>,
    MessageReader<'w, 's, RepairStarted>,
    MessageReader<'w, 's, RepairEnded>,
);

/// Keeps what wear and failure say, for the sounds of handoff V9 and
/// the smoke of V10.
fn listen(
    time: Res<Time>,
    mut said: ResMut<Said>,
    (
        mut misfires,
        mut steam,
        mut steam_gone,
        mut seized,
        mut clicks,
        mut punctured,
        mut flat,
        mut impacts,
        mut leaking,
        mut leaked,
        mut lamps,
        mut repairing,
        mut repaired,
    ): WearSaid,
) {
    let mut heard: Vec<String> = Vec::new();
    // Misfires come many a second: one line for the lot.
    let mut missed: Vec<(Entity, u32)> = Vec::new();
    for said in misfires.read() {
        match missed
            .iter_mut()
            .find(|(vehicle, _)| *vehicle == said.vehicle)
        {
            Some((_, turns)) => *turns += said.turns,
            None => missed.push((said.vehicle, said.turns)),
        }
    }
    heard.extend(
        missed
            .into_iter()
            .map(|(vehicle, turns)| format!("{vehicle} misfire: {turns} turns")),
    );
    heard.extend(
        steam
            .read()
            .map(|said| format!("{} steam started", said.vehicle)),
    );
    heard.extend(
        steam_gone
            .read()
            .map(|said| format!("{} steam stopped", said.vehicle)),
    );
    heard.extend(
        seized
            .read()
            .map(|said| format!("{} engine seized", said.vehicle)),
    );
    heard.extend(
        clicks
            .read()
            .map(|said| format!("{} starter click", said.vehicle)),
    );
    heard.extend(punctured.read().map(|said| {
        format!(
            "{} tyre punctured: wheel {}, {}",
            said.vehicle,
            said.wheel,
            if said.slow { "slow" } else { "burst" }
        )
    }));
    heard.extend(
        flat.read()
            .map(|said| format!("{} tyre flat: wheel {}", said.vehicle, said.wheel)),
    );
    heard.extend(impacts.read().map(|said| {
        format!(
            "{} impact: {:?}, {:.0}",
            said.vehicle, said.zone, said.strength
        )
    }));
    heard.extend(
        leaking
            .read()
            .map(|said| format!("{} leak started: {:?}", said.vehicle, said.leak)),
    );
    heard.extend(
        leaked
            .read()
            .map(|said| format!("{} leak stopped: {:?}", said.vehicle, said.leak)),
    );
    heard.extend(
        lamps
            .read()
            .map(|said| format!("{} lamp broken: {}", said.vehicle, said.lamp)),
    );
    heard.extend(
        repairing
            .read()
            .map(|said| format!("{} repair started: {:?}", said.vehicle, said.job)),
    );
    heard.extend(repaired.read().map(|said| {
        format!(
            "{} repair ended: {:?}, {}",
            said.vehicle,
            said.job,
            if said.done { "done" } else { "given up" }
        )
    }));
    said.hear(time.elapsed_secs(), heard);
}
