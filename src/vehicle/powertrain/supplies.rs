/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the engine lives on and what it tells the rest of the game: fuel
//! from the selected tank through the carburettor's bowl, the coolant's
//! temperature, the battery; and [`EngineState`], the one thing the
//! handoffs after V3 read. What there is of each is the vehicle's
//! [`Parts`]: the engine burns its fuel and charges its battery here. All of it moves slowly, so it is stepped once a
//! fixed step for every vehicle, asleep or not: a parked jeep cools, and
//! its lights flatten its battery.

use bevy::prelude::*;

use super::{
    super::{
        Cab, RunningGear, Vehicle, VehicleControls,
        definition::{
            Definitions,
            powertrain::{Electrics, Gear},
        },
        parts::{Parts, PartsState},
        wear::WearRun,
    },
    Drivetrain, engine,
};

/// The supplies' step, for what must come before it (the wear).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SupplySystems;

/// The fuel pump fills the bowl this fast while the engine turns, litres
/// a second.
const PUMP: f32 = 0.02;
/// The pump works with the engine turning faster than this, rpm.
const PUMP_ABOVE: f32 = 30.0;
/// A full battery still takes this much, amperes.
const TRICKLE: f32 = 1.0;
/// Coolant gets no hotter than this, °C: past it the engine is only
/// losing what is left of it.
const HOTTEST: f32 = 130.0;

/// What a vehicle's engine and driveline are doing. Read-only for
/// everything but the powertrain: handoffs V5 (controls), V7 (condition),
/// V9 (sound) and V10 (exhaust) read this and the messages, and nothing
/// else.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineState {
    /// The engine burns fuel.
    pub running: bool,
    /// The starter turns it.
    pub cranking: bool,
    pub rpm: f32,
    /// The throttle in effect, 0 to 1: the driver's, the idle circuit's,
    /// the limiter's.
    pub throttle: f32,
    /// The share of the full-throttle torque at this speed that the
    /// engine makes, 0 to 1.
    pub load: f32,
    pub gear: Gear,
    pub low_range: bool,
    pub four_wheel_drive: bool,
    /// The clutch, 0 (let go) to 1 (home).
    pub clutch: f32,
    /// The vehicle's speed forward, m/s.
    pub speed: f32,
    /// Litres in each tank: left, right.
    pub fuel: [f32; 2],
    /// The tank the selector is on.
    pub tank: usize,
    /// Coolant, °C.
    pub temperature: f32,
    /// The battery's charge, 0 to 1, and the current into it, amperes
    /// (negative out of it).
    pub battery: f32,
    pub amps: f32,
    /// kgf/cm².
    pub oil_pressure: f32,
    /// The key is on.
    pub ignition: bool,
    pub high_beam: bool,
}

/// What is switched on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loads {
    pub ignition: bool,
    pub lights: bool,
    pub high_beam: bool,
    pub cranking: bool,
    pub wipers: bool,
    /// The indicator lamps are lit now.
    pub indicators: bool,
    pub horn: bool,
    pub brake_lamps: bool,
}

/// Amperes drawn by what is switched on.
pub fn drawn(electrics: &Electrics, loads: &Loads) -> f32 {
    let mut drawn = 0.0;
    let mut add = |on: bool, amperes: f32| {
        if on {
            drawn += amperes;
        }
    };
    add(loads.ignition, electrics.ignition_a);
    add(loads.lights, electrics.lights_a);
    add(loads.lights && loads.high_beam, electrics.high_beam_a);
    add(loads.cranking, electrics.starter_a);
    add(loads.wipers, electrics.wipers_a);
    add(loads.indicators, electrics.indicators_a);
    add(loads.horn, electrics.horn_a);
    add(loads.brake_lamps, electrics.brake_lamps_a);
    drawn
}

pub(super) fn build(app: &mut App) {
    app.add_systems(FixedUpdate, supply.in_set(SupplySystems));
}

type Supplied<'a> = (
    &'a Vehicle,
    &'a VehicleControls,
    &'a RunningGear,
    &'a mut Drivetrain,
    &'a mut Parts,
    &'a PartsState,
    &'a mut EngineState,
    Option<&'a Cab>,
    Option<&'a WearRun>,
);

fn supply(time: Res<Time>, defs: Res<Definitions>, mut vehicles: Query<Supplied>) {
    let dt = time.delta_secs();
    for (vehicle, controls, gear, mut drivetrain, mut parts, fitted, mut state, cab, run) in
        &mut vehicles
    {
        let def = defs.get(vehicle.def);
        let Some(chassis) = &def.chassis else {
            continue;
        };
        let train = &chassis.powertrain;
        let drivetrain = &mut *drivetrain;
        let rpm = drivetrain.rpm();
        let power = drivetrain.torques.engine * drivetrain.crank.speed;

        // Fuel: burnt out of the bowl, pumped into it from the tank the
        // selector is on while the engine turns.
        // Too rich a mixture (the choke out on a warm engine) burns more.
        let rich = def
            .wear
            .as_ref()
            .map_or(1.0, |wear| 1.0 + wear.choke.rich_fuel * fitted.engine.rich);
        drivetrain.fuel_lph = if drivetrain.running {
            engine::fuel_rate(&train.fuel, power) * rich
        } else {
            0.0
        };
        drivetrain.bowl = (drivetrain.bowl - drivetrain.fuel_lph * dt / 3600.0).max(0.0);
        let tank = controls.tank.min(train.tanks - 1);
        // The last of a tank on a slope: the pick-up draws air.
        let starved = run.is_some_and(|run| run.starved);
        if rpm.abs() > PUMP_ABOVE && !starved {
            let pumped = (train.fuel.bowl_l - drivetrain.bowl)
                .min(PUMP * dt)
                .min(parts.fuel[tank])
                .max(0.0);
            if pumped > 0.0 {
                parts.fuel[tank] -= pumped;
                drivetrain.bowl += pumped;
            }
        }

        // Coolant: warmed by the engine's work, cooled by the air past it
        // and, above the thermostat's temperature, by the radiator, as
        // far as there is one with water in it. A vehicle that wears has
        // its heat from the wear's own step (`wear::step::heat`).
        let cooling = &train.cooling;
        if def.wear.is_none() {
            let peak = train
                .engine
                .torque_curve
                .iter()
                .map(|&(at, torque)| torque * engine::rad_s(at))
                .fold(1.0, f32::max);
            let warmed = if drivetrain.running {
                cooling.warm_idle + cooling.warm_power * (power / peak).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let over_air = drivetrain.temperature - cooling.air_c;
            let over_thermostat = (drivetrain.temperature - cooling.thermostat_c).max(0.0);
            let shed = over_air * (cooling.shed + cooling.shed_speed * gear.speed.abs())
                + over_thermostat * cooling.radiator * fitted.coolant;
            drivetrain.temperature = (drivetrain.temperature + (warmed - shed) * dt).min(HOTTEST);
        }

        // The battery: what is switched on draws from it, the generator
        // feeds them and charges it.
        let electrics = &train.electrics;
        let drawn = drawn(
            electrics,
            &Loads {
                ignition: controls.ignition,
                lights: controls.lights,
                high_beam: controls.high_beam,
                cranking: drivetrain.cranking,
                wipers: cab.is_some_and(|cab| cab.wipers_running),
                indicators: cab.is_some_and(|cab| cab.turn_lit.0 || cab.turn_lit.1),
                horn: cab.is_some_and(|cab| cab.horn),
                brake_lamps: cab.is_some_and(|cab| cab.tail == 2),
            },
        );
        let spun = (rpm / electrics.generator_rpm - 0.8) / 0.4;
        let made = electrics.generator_a * spun.clamp(0.0, 1.0);
        let battery = fitted.battery.is_some();
        let takes = electrics.charge_a * (1.0 - parts.charge) + TRICKLE;
        drivetrain.amps = if battery {
            (made - drawn).min(takes)
        } else {
            0.0
        };
        // A tired battery holds less: it empties and fills the sooner.
        let holds = electrics.battery_ah * fitted.engine.capacity;
        let charge = parts.charge + drivetrain.amps * dt / 3600.0 / holds;
        let charge = charge.clamp(0.0, 1.0);
        if battery && parts.charge != charge {
            parts.charge = charge;
        }
        // Short of oil the pump draws air: the pressure falls with what
        // is left below the mark.
        let oil = match &def.fittings {
            Some(fittings) if fitted.oil_low => fitted.oil / fittings.fluids.oil_low,
            _ => 1.0,
        };
        drivetrain.oil = engine::oil_pressure(cooling, rpm, drivetrain.temperature)
            * oil
            * fitted.engine.oil_pressure;

        let next = EngineState {
            running: drivetrain.running,
            cranking: drivetrain.cranking,
            rpm,
            throttle: drivetrain.throttle,
            load: if drivetrain.running {
                drivetrain.throttle
            } else {
                0.0
            },
            gear: drivetrain.gear,
            low_range: drivetrain.low_range,
            four_wheel_drive: drivetrain.four_wheel_drive,
            clutch: drivetrain.clutch,
            speed: gear.speed,
            fuel: parts.fuel,
            tank,
            temperature: drivetrain.temperature,
            battery: fitted.battery.unwrap_or(0.0),
            amps: drivetrain.amps,
            oil_pressure: drivetrain.oil,
            ignition: controls.ignition && fitted.live(),
            high_beam: controls.lights && controls.high_beam,
        };
        if *state != next {
            *state = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    /// Hours a full battery lasts with these on and the engine stopped.
    fn hours(loads: &Loads) -> f32 {
        let electrics = &jeep_def().chassis.as_ref().unwrap().powertrain.electrics;
        electrics.battery_ah / drawn(electrics, loads)
    }

    /// Bright headlights left on flatten a full battery in about three
    /// hours; dipped they last about twice as long, and everything else
    /// that is switched on shortens it.
    #[test]
    fn lights_left_on_flatten_the_battery() {
        let bright = Loads {
            lights: true,
            high_beam: true,
            ..default()
        };
        let dim = Loads {
            high_beam: false,
            ..bright
        };
        assert!((2.5..=3.5).contains(&hours(&bright)), "{}", hours(&bright));
        assert!((5.0..=7.0).contains(&hours(&dim)), "{}", hours(&dim));
        // The high beam switch alone lights nothing.
        let switch_only = Loads {
            high_beam: true,
            ..default()
        };
        let electrics = &jeep_def().chassis.as_ref().unwrap().powertrain.electrics;
        assert_eq!(drawn(electrics, &switch_only), 0.0);
        assert_eq!(drawn(electrics, &Loads::default()), 0.0);
        // Each thing that is on draws its own current on top.
        let mut last = drawn(electrics, &bright);
        for more in [
            Loads {
                wipers: true,
                ..bright
            },
            Loads {
                wipers: true,
                indicators: true,
                ..bright
            },
            Loads {
                wipers: true,
                indicators: true,
                horn: true,
                ..bright
            },
            Loads {
                wipers: true,
                indicators: true,
                horn: true,
                brake_lamps: true,
                ..bright
            },
        ] {
            let now = drawn(electrics, &more);
            assert!(now > last, "{more:?}");
            last = now;
        }
    }
}
