/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the engine lives on and what it tells the rest of the game: fuel
//! from the selected tank through the carburettor's bowl, the coolant's
//! temperature, the battery; and [`EngineState`], the one thing the
//! handoffs after V3 read. All of it moves slowly, so it is stepped once a
//! fixed step for every vehicle, asleep or not: a parked jeep cools, and
//! its lights flatten its battery.

use bevy::prelude::*;

use super::{
    super::{
        RunningGear, Vehicle, VehicleControls,
        definition::{Definitions, powertrain::Gear},
    },
    Drivetrain, engine,
};

/// The fuel pump fills the bowl this fast while the engine turns, litres
/// a second.
const PUMP: f32 = 0.02;
/// The pump works with the engine turning faster than this, rpm.
const PUMP_ABOVE: f32 = 30.0;
/// A battery below this share of its charge makes no spark.
const SPARK_ABOVE: f32 = 0.02;
/// The starter gets nothing from a battery below the first share of its
/// charge and everything above the second.
const STARTER_CHARGE: (f32, f32) = (0.1, 0.6);
/// A full battery still takes this much, amperes.
const TRICKLE: f32 = 1.0;

/// What the engine needs that this handoff does not make: handoffs V6 and
/// V7 write these (a fuel line, a battery, an ignition that works). The
/// battery's charge is drained and charged here until then.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct EngineSupplies {
    /// Fuel can reach the carburettor.
    pub fuel: bool,
    /// A battery is fitted.
    pub battery: bool,
    /// The ignition makes a spark.
    pub ignition: bool,
    /// The battery's charge, 0 to 1.
    pub charge: f32,
}

impl Default for EngineSupplies {
    fn default() -> Self {
        Self {
            fuel: true,
            battery: true,
            ignition: true,
            charge: 1.0,
        }
    }
}

impl EngineSupplies {
    /// There is a spark with the key on.
    pub fn sparks(&self) -> bool {
        self.battery && self.ignition && self.charge > SPARK_ABOVE
    }

    /// The share of the starter's torque the battery gives.
    pub fn starter(&self) -> f32 {
        if !self.battery {
            return 0.0;
        }
        let (none, all) = STARTER_CHARGE;
        let share = ((self.charge - none) / (all - none)).clamp(0.0, 1.0);
        share * share * (3.0 - 2.0 * share)
    }
}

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

pub(super) fn build(app: &mut App) {
    app.add_systems(FixedUpdate, supply);
}

type Supplied<'a> = (
    &'a Vehicle,
    &'a VehicleControls,
    &'a RunningGear,
    &'a mut Drivetrain,
    &'a mut EngineSupplies,
    &'a mut EngineState,
);

fn supply(time: Res<Time>, defs: Res<Definitions>, mut vehicles: Query<Supplied>) {
    let dt = time.delta_secs();
    for (vehicle, controls, gear, mut drivetrain, mut supplies, mut state) in &mut vehicles {
        let Some(chassis) = &defs.get(vehicle.def).chassis else {
            continue;
        };
        let train = &chassis.powertrain;
        let drivetrain = &mut *drivetrain;
        let rpm = drivetrain.rpm();
        let power = drivetrain.torques.engine * drivetrain.crank.speed;

        // Fuel: burnt out of the bowl, pumped into it from the tank the
        // selector is on while the engine turns.
        drivetrain.fuel_lph = if drivetrain.running {
            engine::fuel_rate(&train.fuel, power)
        } else {
            0.0
        };
        drivetrain.bowl = (drivetrain.bowl - drivetrain.fuel_lph * dt / 3600.0).max(0.0);
        let tank = controls.tank.min(1);
        if supplies.fuel && rpm.abs() > PUMP_ABOVE {
            let pumped = (train.fuel.bowl_l - drivetrain.bowl)
                .min(PUMP * dt)
                .min(drivetrain.tanks[tank])
                .max(0.0);
            drivetrain.tanks[tank] -= pumped;
            drivetrain.bowl += pumped;
        }

        // Coolant: warmed by the engine's work, cooled by the air past it
        // and, above the thermostat's temperature, by the radiator.
        let cooling = &train.cooling;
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
            + over_thermostat * cooling.radiator;
        drivetrain.temperature += (warmed - shed) * dt;

        // The battery: what is switched on draws from it, the generator
        // feeds them and charges it.
        let electrics = &train.electrics;
        let mut drawn = 0.0;
        if controls.ignition {
            drawn += electrics.ignition_a;
        }
        if controls.lights {
            drawn += electrics.lights_a;
            if controls.high_beam {
                drawn += electrics.high_beam_a;
            }
        }
        if drivetrain.cranking {
            drawn += electrics.starter_a;
        }
        let spun = (rpm / electrics.generator_rpm - 0.8) / 0.4;
        let made = electrics.generator_a * spun.clamp(0.0, 1.0);
        let takes = electrics.charge_a * (1.0 - supplies.charge) + TRICKLE;
        drivetrain.amps = if supplies.battery {
            (made - drawn).min(takes)
        } else {
            0.0
        };
        let charge = supplies.charge + drivetrain.amps * dt / 3600.0 / electrics.battery_ah;
        let charge = charge.clamp(0.0, 1.0);
        if supplies.charge != charge {
            supplies.charge = charge;
        }
        drivetrain.oil = engine::oil_pressure(cooling, rpm, drivetrain.temperature);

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
            fuel: drivetrain.tanks,
            tank,
            temperature: drivetrain.temperature,
            battery: supplies.charge,
            amps: drivetrain.amps,
            oil_pressure: drivetrain.oil,
            ignition: controls.ignition && supplies.battery && supplies.charge > SPARK_ABOVE,
            high_beam: controls.lights && controls.high_beam,
        };
        if *state != next {
            *state = next;
        }
    }
}
