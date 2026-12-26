/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! One step of a vehicle's wear, as plain functions of numbers: heat,
//! coolant, oil, the engine's condition, the plugs, the battery, leaks
//! and the tyres. It is deterministic from the parts and the [`Sample`];
//! where chance comes in (a puncture) it is drawn from the vehicle's
//! own seeded generator, so a run repeats.
//!
//! Every wear rate is multiplied by the definition's `wear_scale`. What
//! follows from a cause (boiling, a leak, a knock) is not wear and is
//! not scaled.

use super::{
    super::{
        Parts,
        definition::{
            VehicleDef,
            parts::Role,
            powertrain::Cooling,
            wear::{Heat, WearDef, fallen},
        },
        powertrain::engine,
    },
    Event, Leak, Zone,
    health::{self, Seen},
    share,
};
use crate::world::terrain::Surface;

/// Coolant gets no hotter than this, °C.
const HOTTEST: f32 = 130.0;
/// The most turns of the crank looked through for misses in one step.
const TURNS: u32 = 64;
/// An engine is turning above this, rpm.
const TURNING: f32 = 50.0;
/// A reservoir is empty within this, litres.
const DROP: f32 = 1e-4;

/// A road wheel over one step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rolled {
    /// How fast it rolls over the ground, m/s; nothing off the ground.
    pub speed: f32,
    /// Its slip: the ratio and the slip angle's tangent together.
    pub slip: f32,
    pub surface: Option<Surface>,
    /// How hard an edge struck it: its load, in times what it carries
    /// at rest, by how far what it met leans from the ground the
    /// vehicle stands on (the sine) and by the road speed, m/s. Flat
    /// ground, however hard it lands on it, is no knock, and neither is
    /// a kerb climbed at a walk.
    pub knock: f32,
}

/// What a step reads of the vehicle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub running: bool,
    /// The starter is asked for.
    pub starter: bool,
    pub rpm: f32,
    /// The throttle in effect, 0 to 1.
    pub load: f32,
    /// The engine's power as a share of its peak.
    pub power: f32,
    /// Road speed, m/s.
    pub speed: f32,
    pub choke: f32,
    pub air_c: f32,
    pub hood_open: bool,
    /// How steeply it stands, degrees, fore and aft or sideways.
    pub slope: f32,
    /// The tank the selector is on.
    pub tank: usize,
    /// The crank's whole turns so far.
    pub turns: u32,
    pub wheels: Vec<Rolled>,
}

/// What a step keeps from one to the next that is not the vehicle's
/// state: it is not worth saving and changes all the time.
#[derive(bevy::prelude::Component, Clone, Debug, Default, PartialEq)]
pub struct WearRun {
    /// Seconds this vehicle has been stepped.
    pub clock: f64,
    /// Wear that is owed and not yet taken: a step's worth is too
    /// little to take from a condition one at a time. The engine, the
    /// oil (litres), the plugs and each tyre (the last three of 100).
    owed_engine: f64,
    owed_oil: f64,
    owed_plugs: f64,
    owed_tyres: Vec<f64>,
    /// The fuel pick-up draws air now.
    pub starved: bool,
    /// Seconds until the idle wanders again.
    wander_in: f32,
    last_turn: u32,
    starter_was: bool,
    /// Each wheel was being knocked a step ago: one blow is counted
    /// once.
    knocked: Vec<bool>,
    /// What was last told of: steam, and coolant, oil and fuel leaking.
    told: [bool; 4],
}

/// The least wear taken from the engine's condition at once, from a
/// part's (of 100) and from the oil (litres).
const ENGINE_GRAIN: f64 = 1e-4;
const PART_GRAIN: f64 = 1e-2;
const OIL_GRAIN: f64 = 1e-3;

/// Adds `lost` to what is owed, and takes what is owed from `value`
/// once it comes to a grain.
fn spend(owed: &mut f64, value: &mut f32, lost: f32, grain: f64) {
    *owed += f64::from(lost);
    if *owed >= grain && *value > 0.0 {
        *value = (*value - *owed as f32).max(0.0);
        *owed = 0.0;
    }
}

/// The coolant after `dt`: warmed by the engine's work, cooled by the
/// air past the engine and, above the thermostat's temperature, by the
/// radiator, as far as it has water, is whole and has air through it.
#[allow(clippy::too_many_arguments)]
pub fn heat(
    cooling: &Cooling,
    heat: &Heat,
    temperature: f32,
    (running, power, speed): (bool, f32, f32),
    (air_c, hood_open): (f32, bool),
    (coolant, radiator): (f32, f32),
    dt: f32,
) -> f32 {
    let warmed = if running {
        (cooling.warm_idle + cooling.warm_power * power.clamp(0.0, 1.0))
            * (1.0 + heat.dry_heat * (1.0 - coolant))
    } else {
        0.0
    };
    let still = cooling.shed * if hood_open { heat.hood_open } else { 1.0 };
    let airflow = (heat.fan + speed.abs() / heat.ram_speed).min(1.0);
    let whole = 1.0 - (1.0 - heat.radiator_worst) * (1.0 - radiator);
    let over_air = temperature - air_c;
    let over_thermostat = (temperature - cooling.thermostat_c).max(0.0);
    let shed = over_air * (still + cooling.shed_speed * speed.abs())
        + over_thermostat * cooling.radiator * coolant * whole * airflow;
    (temperature + (warmed - shed) * dt).min(HOTTEST)
}

/// Litres of oil an engine of this condition burns in an hour at `rpm`.
pub fn oil_burn(wear: &WearDef, condition: f32, rpm: f32) -> f32 {
    let worn = 1.0 + (wear.oil.burn_worn - 1.0) * fallen(condition, 1.0, wear.engine.low_at);
    wear.oil.burn_lph * (rpm / wear.oil.burn_rpm).max(0.0) * worn
}

/// Condition an engine loses in an hour of running as it is.
pub fn engine_rate(
    wear: &WearDef,
    (overheat_c, oil_low): (f32, bool),
    (engine_c, rpm, load): (f32, f32, f32),
) -> f32 {
    let (rates, heat) = (&wear.engine, &wear.heat);
    let mut rate = rates.per_hour;
    if rpm > rates.fast_rpm {
        rate *= rates.fast;
    }
    if engine_c > heat.boil_c {
        rate *= rates.boiling;
    } else if engine_c > overheat_c {
        rate *= rates.hot;
    }
    if oil_low {
        rate *= wear.oil.low_wear;
    }
    if health::cold(heat, engine_c) > 0.5 && (rpm > rates.hard_rpm || load > rates.hard_load) {
        rate *= rates.cold_hard;
    }
    rate
}

/// Condition a set of plugs loses in an hour of running.
pub fn plug_rate(wear: &WearDef, engine: f32, rich: f32) -> f32 {
    let plugs = &wear.plugs;
    plugs.per_hour
        * (1.0 + (plugs.rich - 1.0) * rich)
        * (1.0 + (plugs.worn_engine - 1.0) * (1.0 - engine))
}

/// The chance of a puncture in a kilometre for a tyre of this condition
/// on this ground.
pub fn puncture_chance(wear: &WearDef, condition: f32, surface: Option<Surface>) -> f32 {
    let tyres = &wear.tyres;
    let worn = 1.0 - condition;
    let rough = match surface {
        Some(Surface::Gravel) => tyres.rough.0,
        Some(Surface::Grass) => tyres.rough.1,
        Some(Surface::Mud) => tyres.rough.2,
        _ => 1.0,
    };
    tyres.puncture_per_km * (1.0 + tyres.puncture_worn * worn * worn) * rough
}

/// The engine seizes.
pub fn seize(parts: &mut Parts, events: &mut Vec<Event>) {
    if !parts.wear.seized {
        parts.wear.seized = true;
        parts.wear.engine = 0.0;
        parts.wear.kits = 0;
        events.push(Event::Seized);
    }
}

/// Holes a tyre: slowly (flat in the time drawn) or at once.
pub fn puncture(
    def: &VehicleDef,
    parts: &mut Parts,
    wheel: usize,
    slow: bool,
    events: &mut Vec<Event>,
) {
    let (Some(wear), Some(fittings)) = (&def.wear, &def.fittings) else {
        return;
    };
    let Some(slot) = fittings.role(Role::Wheel(wheel)) else {
        return;
    };
    let drawn = parts.wear.chance();
    let Some(fit) = parts.slots.get_mut(slot).and_then(Option::as_mut) else {
        return;
    };
    if fit.flat() {
        return;
    }
    let (least, most) = wear.tyres.slow_s;
    fit.puncture = Some(if slow {
        least + (most - least) * drawn
    } else {
        0.0
    });
    events.push(Event::Punctured { wheel, slow });
    if !slow {
        events.push(Event::Flat(wheel));
    }
}

/// One step of a vehicle's wear. `temperature` is its coolant's, °C.
pub fn tick(
    def: &VehicleDef,
    parts: &mut Parts,
    run: &mut WearRun,
    temperature: &mut f32,
    sample: &Sample,
    dt: f32,
    events: &mut Vec<Event>,
) {
    let (Some(wear), Some(fittings), Some(chassis)) = (&def.wear, &def.fittings, &def.chassis)
    else {
        return;
    };
    let fluids = &fittings.fluids;
    let scale = wear.wear_scale.max(0.0);
    let hours = dt / 3600.0;
    run.clock += f64::from(dt);

    // The engine's own clock: how long it has run since it fired.
    parts.wear.run_for = if sample.running {
        parts.wear.run_for + dt
    } else {
        0.0
    };

    // Heat.
    let radiator = health::slot_share(def, parts, Role::Radiator);
    let coolant = match radiator {
        Some(_) => (parts.coolant / fluids.coolant_l).clamp(0.0, 1.0),
        None => 0.0,
    };
    *temperature = heat(
        &chassis.powertrain.cooling,
        &wear.heat,
        *temperature,
        (sample.running, sample.power, sample.speed),
        (sample.air_c, sample.hood_open),
        (coolant, radiator.unwrap_or(0.0)),
        dt,
    );
    let engine_c = *temperature;
    if engine_c >= wear.heat.stop_c {
        parts.wear.cooked = true;
    } else if engine_c < wear.heat.restart_c {
        parts.wear.cooked = false;
    }

    // Coolant: boiled off, and out through a radiator that leaks.
    let leak = radiator.map_or(0.0, |condition| health::radiator_leak(wear, condition));
    let boil = if engine_c > wear.heat.boil_c {
        wear.heat.boil_lps
    } else {
        0.0
    };
    if parts.coolant > 0.0 && leak + boil > 0.0 {
        parts.coolant = (parts.coolant - (leak + boil) * dt).max(0.0);
    }

    // Oil: burnt, and out through a holed sump.
    let seen = Seen {
        engine_c,
        air_c: sample.air_c,
        choke: sample.choke,
    };
    let condition = parts.wear.engine;
    let burnt = if sample.running {
        oil_burn(wear, condition, sample.rpm) * hours * scale
    } else {
        0.0
    };
    spend(&mut run.owed_oil, &mut parts.oil, burnt, OIL_GRAIN);
    let leaked = parts.wear.oil_leak * dt;
    if parts.oil > 0.0 && leaked > 0.0 {
        parts.oil = (parts.oil - leaked).max(0.0);
    }

    // Fuel out of a holed tank, down to the hole.
    let tank_l = chassis.powertrain.fuel.tank_l;
    for tank in 0..2 {
        if !parts.wear.fuel_leak[tank] {
            continue;
        }
        let to = wear.impacts.fuel_leak_to * tank_l;
        parts.fuel[tank] =
            (parts.fuel[tank] - wear.impacts.fuel_leak_lps * dt).max(to.min(parts.fuel[tank]));
        if parts.fuel[tank] <= to {
            parts.wear.fuel_leak[tank] = false;
        }
    }

    // The fuel's reserve: on a slope the pick-up draws air in turns.
    let fuel = &wear.fuel;
    let low = parts.fuel[sample.tank.min(1)] < fuel.reserve_l;
    let phase = run.clock % f64::from(fuel.surge_off_s + fuel.surge_on_s);
    run.starved = low && sample.slope > fuel.surge_slope && phase < f64::from(fuel.surge_off_s);

    // The engine's condition.
    let dry = parts.oil <= DROP;
    if sample.running && scale > 0.0 {
        let oil_low = parts.oil / fluids.oil_l < fluids.oil_low;
        let rate = engine_rate(
            wear,
            (fluids.overheat_c, oil_low),
            (engine_c, sample.rpm, sample.load),
        );
        let mut lost = rate * hours;
        if dry {
            // Without oil: by the load, from `dry_idle` times as slowly
            // at none.
            let pace =
                1.0 / (1.0 + (wear.oil.dry_idle - 1.0) * (1.0 - sample.load.clamp(0.0, 1.0)));
            parts.wear.dry_for += pace * dt * scale;
            lost += wear.oil.dry_wear * pace * dt;
        }
        spend(
            &mut run.owed_engine,
            &mut parts.wear.engine,
            lost * scale,
            ENGINE_GRAIN,
        );
        if parts.wear.dry_for >= wear.oil.dry_s {
            seize(parts, events);
        }
    }
    // Kept turning at the heat that stops it, by whatever turns it.
    if sample.rpm > TURNING && engine_c >= wear.heat.stop_c - wear.heat.seize_band_c {
        parts.wear.hot_for += dt * scale;
        if parts.wear.hot_for >= wear.heat.seize_s {
            seize(parts, events);
        }
    }
    if !dry && parts.wear.dry_for != 0.0 {
        parts.wear.dry_for = 0.0;
    }
    if engine_c < wear.heat.boil_c && parts.wear.hot_for != 0.0 {
        parts.wear.hot_for = 0.0;
    }

    // The plugs.
    let health = health::engine(def, parts, &seen);
    if sample.running
        && scale > 0.0
        && let Some(fit) = fittings
            .role(Role::Plugs)
            .and_then(|slot| parts.slots[slot].as_mut())
    {
        let lost = plug_rate(wear, condition, health.rich) * hours * scale;
        let was = fit.condition;
        spend(
            &mut run.owed_plugs,
            &mut fit.condition,
            100.0 * lost,
            PART_GRAIN,
        );
        // The other banks' sets wear as the first does.
        let spent = was - fit.condition;
        if spent != 0.0 {
            for slot in fittings.roles(Role::Plugs).skip(1) {
                if let Some(fit) = parts.slots[slot].as_mut() {
                    fit.condition = (fit.condition - spent).max(0.0);
                }
            }
        }
    }

    // The battery: each deep discharge costs it.
    let battery = &wear.battery;
    if parts.charge < battery.deep_below {
        if !parts.wear.deep {
            parts.wear.deep = true;
            for slot in fittings.roles(Role::Battery) {
                if let Some(fit) = parts.slots[slot].as_mut() {
                    fit.condition = (fit.condition - 100.0 * battery.deep_cost * scale).max(0.0);
                }
            }
        }
    } else if parts.wear.deep && parts.charge > battery.deep_below + 0.1 {
        parts.wear.deep = false;
    }

    // The idle of a worn engine wanders.
    let worn = 1.0 - parts.wear.engine;
    if sample.running && worn > 0.0 {
        run.wander_in -= dt;
        if run.wander_in <= 0.0 {
            run.wander_in = wear.engine.idle_wander_s;
            let way = 2.0 * parts.wear.chance() - 1.0;
            parts.wear.wander = way * wear.engine.idle_wander_rpm * worn;
        }
    } else if parts.wear.wander != 0.0 {
        parts.wear.wander = 0.0;
    }

    // The tyres.
    run.knocked.resize(sample.wheels.len(), false);
    run.owed_tyres.resize(sample.wheels.len(), 0.0);
    for (wheel, rolled) in sample.wheels.iter().enumerate() {
        let tyres = &wear.tyres;
        let struck = rolled.knock > tyres.knock_from;
        let knock = if struck && !run.knocked[wheel] {
            rolled.knock
        } else {
            0.0
        };
        run.knocked[wheel] = struck;
        let Some(slot) = fittings.role(Role::Wheel(wheel)) else {
            continue;
        };
        let Some(fit) = parts.slots[slot].as_ref() else {
            continue;
        };
        let (worth, holed) = (share(fit.condition), fit.puncture);
        let km = rolled.speed * dt / 1000.0;
        let mut lost = 0.0;
        if km > 0.0 {
            lost +=
                tyres.per_km * (1.0 + tyres.slide_wear * rolled.slip.clamp(0.0, 2.0)) * km * scale;
            // A flat rolled on faster than a walk is cut up by its rim.
            if fit.flat() && rolled.speed > tyres.walk_speed {
                lost += tyres.flat_per_km * km * scale;
            }
        }
        // Struck by a kerb or a rock.
        if knock > 0.0 {
            lost += tyres.knock_cost * (knock - tyres.knock_from);
            events.push(Event::Impact(Zone::Wheel(wheel), knock));
        }
        if lost > 0.0
            && let Some(fit) = parts.slots[slot].as_mut()
        {
            spend(
                &mut run.owed_tyres[wheel],
                &mut fit.condition,
                100.0 * lost,
                PART_GRAIN,
            );
        }
        match holed {
            // A slow puncture goes down.
            Some(left) if left > 0.0 => {
                let left = (left - dt).max(0.0);
                if let Some(fit) = parts.slots[slot].as_mut() {
                    fit.puncture = Some(left);
                }
                if left == 0.0 {
                    events.push(Event::Flat(wheel));
                }
            }
            Some(_) => {}
            // The harder the blow the likelier it bursts; from
            // `knock_burst` it does.
            None if knock > 0.0 => {
                let chance = (knock - tyres.knock_from) / (tyres.knock_burst - tyres.knock_from);
                if parts.wear.chance() < chance {
                    puncture(def, parts, wheel, false, events);
                }
            }
            None if km > 0.0 && scale > 0.0 => {
                let chance = puncture_chance(wear, worth, rolled.surface) * km * scale;
                if parts.wear.chance() < chance {
                    puncture(def, parts, wheel, true, events);
                }
            }
            None => {}
        }
    }

    // What is told of once.
    if sample.starter && !run.starter_was && health.clicks {
        events.push(Event::StarterClick);
    }
    run.starter_was = sample.starter;
    let turned = sample.turns.wrapping_sub(run.last_turn).min(TURNS);
    if sample.running && turned > 0 {
        let share = 1.0 - health.misses(sample.load);
        let missed = (0..turned)
            .filter(|back| {
                let turn = sample.turns.wrapping_sub(*back);
                !engine::fires(turn.wrapping_add(health.salt), share)
            })
            .count() as u32;
        if missed > 0 {
            events.push(Event::Misfire(missed));
        }
    }
    run.last_turn = sample.turns;
    let now = [
        engine_c > fluids.overheat_c,
        leak > 0.0 && parts.coolant > 0.0,
        parts.wear.oil_leak > 0.0 && parts.oil > 0.0,
        parts.wear.fuel_leak.iter().any(|leak| *leak),
    ];
    for (at, (was, is)) in run.told.iter().zip(now).enumerate() {
        if *was != is {
            events.push(match at {
                0 => Event::Steam(is),
                1 => Event::Leak(Leak::Coolant, is),
                2 => Event::Leak(Leak::Oil, is),
                _ => Event::Leak(Leak::Fuel, is),
            });
        }
    }
    run.told = now;
}
