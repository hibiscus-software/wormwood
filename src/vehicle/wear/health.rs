/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle can do as it is: the engine's torque, starting and
//! misfires, the starter, the tyres and the lamps, each from the
//! condition of what it depends on. `PartsState` carries these to the
//! powertrain and the wheels; with everything new and warm every figure
//! is exactly what it was before there was wear.

use super::{
    super::{
        Parts,
        definition::{
            VehicleDef,
            parts::Role,
            powertrain::FuelKind,
            wear::{Choke, Heat, WearDef, Words, fallen},
        },
        parts::charge_share,
    },
    WearState, share,
    step::Sample,
};

/// What the health depends on besides the parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// Coolant and air, °C.
    pub engine_c: f32,
    pub air_c: f32,
    /// The choke, 0 to 1.
    pub choke: f32,
}

/// What the engine and its starter can do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Health {
    /// It can fire at all: not seized, not worn out, plugs that spark.
    pub runs: bool,
    /// It can be started: it has not just stopped from heat.
    pub starts: bool,
    /// The share of its torque it gives.
    pub power: f32,
    /// The share of its turns that miss at full load, and the share of
    /// that at none.
    pub miss: f32,
    pub miss_idle: f32,
    /// How many times as long it takes to fire, and how often it then
    /// does.
    pub start: f32,
    pub start_chance: f32,
    /// What is added to its idle speed, rpm.
    pub idle_shift: f32,
    /// A dead cylinder shakes it: 0 or 1.
    pub shake: f32,
    /// The share of the starter's torque and of its speed the battery
    /// gives; no torque where it only clicks.
    pub starter: f32,
    pub starter_speed: f32,
    pub clicks: bool,
    /// How much richer than it should be the mixture is, 0 to 1.
    pub rich: f32,
    /// The share of its capacity the battery holds.
    pub capacity: f32,
    /// What the oil pressure is multiplied by.
    pub oil_pressure: f32,
    /// What salts the turns that miss.
    pub salt: u32,
}

impl Health {
    /// A vehicle without wear: everything as new, the starter by the
    /// battery's charge alone.
    pub fn sound(charge: Option<f32>) -> Self {
        Self {
            runs: true,
            starts: true,
            power: 1.0,
            miss: 0.0,
            miss_idle: 1.0,
            start: 1.0,
            start_chance: 1.0,
            idle_shift: 0.0,
            shake: 0.0,
            starter: charge.map_or(0.0, charge_share),
            starter_speed: 1.0,
            clicks: false,
            rich: 0.0,
            capacity: 1.0,
            oil_pressure: 1.0,
            salt: 0,
        }
    }

    /// The share of its turns that miss at this throttle.
    pub fn misses(&self, throttle: f32) -> f32 {
        self.miss * (self.miss_idle + (1.0 - self.miss_idle) * throttle.clamp(0.0, 1.0))
    }
}

/// A tyre as the wheels' step reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tyre {
    /// The share of its grip it has on any ground: all of it, or a
    /// flat's.
    pub grip: f32,
    /// The share of its grip worn tread costs it on wet and loose
    /// ground.
    pub cut: f32,
    /// The least it rolls with, as a share of its load: nothing, or a
    /// flat's.
    pub rolling: f32,
    /// How much lower its corner sits, metres.
    pub drop: f32,
}

impl Default for Tyre {
    fn default() -> Self {
        Self {
            grip: 1.0,
            cut: 0.0,
            rolling: 0.0,
            drop: 0.0,
        }
    }
}

impl Tyre {
    /// What its grip is multiplied by where the ground is `loose` (0 dry
    /// tarmac, 1 anything loose or wet through).
    pub fn scale(&self, loose: f32) -> f32 {
        self.grip * (1.0 - self.cut * loose.clamp(0.0, 1.0))
    }
}

/// How cold an engine is, 0 (warm) to 1.
pub fn cold(heat: &Heat, engine_c: f32) -> f32 {
    fallen(engine_c, heat.warm_c, heat.cold_c)
}

/// How far out an engine wants its choke, 0 to 1.
pub fn wants(heat: &Heat, choke: &Choke, engine_c: f32, run_for: f32) -> f32 {
    cold(heat, engine_c) * (1.0 - run_for / choke.stumble_s).clamp(0.0, 1.0)
}

/// How much too lean and too rich the mixture is with the choke where
/// it is: a cold engine wants the choke for its first `stumble_s` of
/// running, and not after.
pub fn mixture(heat: &Heat, choke: &Choke, engine_c: f32, run_for: f32, pulled: f32) -> (f32, f32) {
    let wants = wants(heat, choke, engine_c, run_for);
    let pulled = pulled.clamp(0.0, 1.0);
    ((wants - pulled).max(0.0), (pulled - wants).max(0.0))
}

/// The share of its torque the heat leaves an engine.
pub fn heat_power(heat: &Heat, overheat_c: f32, engine_c: f32) -> f32 {
    if engine_c >= heat.stop_c {
        0.0
    } else if engine_c > heat.boil_c {
        heat.boil_power
    } else if engine_c > overheat_c {
        heat.hot_power
    } else {
        1.0
    }
}

/// The share of its torque an engine of this condition gives.
pub fn worn_power(wear: &WearDef, condition: f32) -> f32 {
    1.0 - (1.0 - wear.engine.torque_low) * fallen(condition, 1.0, wear.engine.low_at)
}

/// What a battery cranks with: by its charge, its condition and the
/// cold. 1 is a new, full battery on a mild day.
pub fn cranking(wear: &WearDef, charge: f32, condition: f32, air_c: f32) -> f32 {
    let battery = &wear.battery;
    let cold = 1.0 - battery.per_c * (battery.full_c - air_c).max(0.0);
    charge_share(charge) * condition.powf(battery.crank_exponent) * cold.clamp(0.0, 1.0)
}

/// Litres a second a radiator of this condition leaks.
pub fn radiator_leak(wear: &WearDef, condition: f32) -> f32 {
    let radiator = &wear.radiator;
    radiator.leak_most * fallen(condition, radiator.leak_from, radiator.leak_at)
}

/// The condition of what is in the slot of this role, 0 to 1; new where
/// the vehicle has no such slot, nothing where the slot is empty.
pub fn slot_share(def: &VehicleDef, parts: &Parts, role: Role) -> Option<f32> {
    let Some(fittings) = &def.fittings else {
        return Some(1.0);
    };
    // Where several slots have the role the worst of them counts, and
    // one of them empty is the part missing.
    fittings.roles(role).try_fold(1.0_f32, |worst, slot| {
        parts
            .slots
            .get(slot)
            .and_then(Option::as_ref)
            .map(|fit| worst.min(share(fit.condition)))
    })
}

/// The engine's health.
pub fn engine(def: &VehicleDef, parts: &Parts, seen: &Seen) -> Health {
    let battery = slot_share(def, parts, Role::Battery).map(|_| parts.charge.clamp(0.0, 1.0));
    let (Some(wear), Some(fittings)) = (&def.wear, &def.fittings) else {
        return Health::sound(battery);
    };
    let state = &parts.wear;
    let plugs = slot_share(def, parts, Role::Plugs).unwrap_or(0.0);
    let train = def.chassis.as_ref().map(|chassis| &chassis.powertrain);
    // A diesel has no choke to be wrong.
    let (lean, rich) = if train.is_some_and(|train| train.fuel_kind == FuelKind::Diesel) {
        (0.0, 0.0)
    } else {
        mixture(
            &wear.heat,
            &wear.choke,
            seen.engine_c,
            state.run_for,
            seen.choke,
        )
    };
    // And is slow to fire in the cold.
    let cold_start = train
        .and_then(|train| train.cold_start)
        .filter(|cold| seen.engine_c < cold.below_c)
        .map_or(1.0, |cold| cold.times);
    let weak = plugs < wear.plugs.weak_below;
    let power = worn_power(wear, state.engine)
        * heat_power(&wear.heat, fittings.fluids.overheat_c, seen.engine_c)
        * if weak {
            wear.plugs.three_cylinders
        } else {
            1.0
        }
        * (1.0 - wear.choke.lean_power * lean);
    let fouled = fallen(plugs, wear.plugs.misfire_from, wear.plugs.weak_below);
    let strength = match slot_share(def, parts, Role::Battery) {
        Some(condition) => cranking(wear, parts.charge, condition, seen.air_c),
        None => 0.0,
    };
    let clicks = strength < wear.battery.click_below;
    let above = fallen(strength, 1.0, wear.battery.click_below);
    Health {
        runs: !state.seized && state.engine >= wear.engine.dead_below && plugs > 0.0,
        starts: !state.cooked,
        power,
        miss: (wear.plugs.misfire_most * fouled + wear.choke.lean_miss * lean).min(1.0),
        miss_idle: wear.plugs.misfire_idle,
        start: (1.0 + wear.choke.lean_start * lean)
            * (1.0 + wear.engine.start_worn * (1.0 - state.engine))
            * (1.0 + wear.plugs.start_slow * fallen(plugs, wear.plugs.misfire_from, 0.0))
            * cold_start,
        start_chance: if weak { wear.plugs.start_chance } else { 1.0 },
        idle_shift: wear.choke.rich_idle_rpm * rich + state.wander,
        shake: if weak { 1.0 } else { 0.0 },
        starter: if clicks || state.seized {
            0.0
        } else {
            1.0 - (1.0 - wear.battery.torque_least) * above
        },
        starter_speed: strength.clamp(0.0, 1.0),
        clicks: clicks && battery.is_some(),
        rich,
        capacity: match slot_share(def, parts, Role::Battery) {
            Some(condition) => 1.0 - (1.0 - wear.battery.capacity_worst) * (1.0 - condition),
            None => 1.0,
        },
        oil_pressure: (1.0 - wear.oil.thin_per_c * (seen.engine_c - wear.oil.thin_c).max(0.0))
            .max(0.0)
            * (1.0 - (1.0 - wear.oil.worn_pressure) * (1.0 - state.engine)),
        salt: state.salt(),
    }
}

/// Each road wheel's tyre.
pub fn tyres(def: &VehicleDef, parts: &Parts) -> Vec<Tyre> {
    (0..def.wheels.nodes.len())
        .map(|wheel| {
            let fit = def
                .fittings
                .as_ref()
                .and_then(|fittings| fittings.role(Role::Wheel(wheel)))
                .and_then(|slot| parts.slots.get(slot))
                .and_then(Option::as_ref);
            match (&def.wear, fit) {
                (Some(wear), Some(fit)) => {
                    let flat = fit.flat();
                    Tyre {
                        grip: if flat { wear.tyres.flat_grip } else { 1.0 },
                        cut: wear.tyres.tread_cut
                            * fallen(
                                share(fit.condition),
                                wear.tyres.tread_from,
                                wear.tyres.tread_gone,
                            ),
                        rolling: if flat { wear.tyres.flat_rolling } else { 0.0 },
                        drop: if flat { wear.tyres.flat_drop } else { 0.0 },
                    }
                }
                _ => Tyre::default(),
            }
        })
        .collect()
}

/// What the wear shows, for sound and smoke.
pub fn shown(def: &VehicleDef, parts: &Parts, sample: &Sample, engine_c: f32) -> WearState {
    let (Some(wear), Some(fittings)) = (&def.wear, &def.fittings) else {
        return WearState::default();
    };
    let state = &parts.wear;
    let seen = Seen {
        engine_c,
        air_c: sample.air_c,
        choke: sample.choke,
    };
    let health = engine(def, parts, &seen);
    let overheat = fittings.fluids.overheat_c;
    let radiator = slot_share(def, parts, Role::Radiator);
    let worn = 1.0 - state.engine;
    WearState {
        smoke: if sample.running {
            (1.25 * worn + 0.3 * health.rich).clamp(0.0, 1.0)
        } else {
            0.0
        },
        steam: ((engine_c - overheat) / (wear.heat.stop_c - overheat)).clamp(0.0, 1.0),
        roughness: if sample.running {
            (worn + 0.5 * health.shake + health.misses(sample.load)).clamp(0.0, 1.0)
        } else {
            0.0
        },
        starter_speed: if sample.starter && health.starter > 0.0 {
            health.starter_speed
        } else {
            0.0
        },
        overheating: engine_c > overheat,
        seized: state.seized,
        coolant_leak: parts.coolant > 0.0
            && radiator.is_some_and(|condition| radiator_leak(wear, condition) > 0.0),
        oil_leak: state.oil_leak > 0.0 && parts.oil > 0.0,
        fuel_leak: state.fuel_leak.iter().any(|leak| *leak),
    }
}

/// The word for a condition, 0 to 1.
pub fn word(words: &Words, condition: f32) -> &'static str {
    if condition >= words.good {
        "Good"
    } else if condition >= words.worn {
        "Worn"
    } else if condition > 0.0 {
        "Poor"
    } else {
        "Failed"
    }
}

/// The word for an item's condition, 0 to 100, where no vehicle's
/// numbers are to hand: Good from 70, Worn from 40.
pub fn item_word(condition: f32) -> &'static str {
    word(
        &Words {
            good: 0.7,
            worn: 0.4,
        },
        share(condition),
    )
}
