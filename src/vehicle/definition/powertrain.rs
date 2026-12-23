/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The engine and what it turns, as a vehicle's data file has them
//! (`chassis.powertrain`, handoff V3): engine, clutch, gearbox, transfer
//! case, fuel, cooling and electrics; and the dashboard that shows them
//! (`chassis.dash`). `super::super::powertrain` runs them.

use serde::Deserialize;

/// A gear of the main gearbox.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Gear {
    Reverse,
    #[default]
    Neutral,
    First,
    Second,
    Third,
    Fourth,
}

impl Gear {
    pub const ALL: [Gear; 6] = [
        Gear::Reverse,
        Gear::Neutral,
        Gear::First,
        Gear::Second,
        Gear::Third,
        Gear::Fourth,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Gear::Reverse => "R",
            Gear::Neutral => "N",
            Gear::First => "1",
            Gear::Second => "2",
            Gear::Third => "3",
            Gear::Fourth => "4",
        }
    }

    /// First, if this is below it.
    pub fn max_first(self) -> Gear {
        match self {
            Gear::Reverse | Gear::Neutral => Gear::First,
            gear => gear,
        }
    }

    /// The gear a step up (1) or down (-1) the lever's row: reverse,
    /// neutral, first to fourth.
    pub fn stepped(self, by: i32) -> Gear {
        let at = Self::ALL.iter().position(|gear| *gear == self).unwrap_or(1) as i32;
        Self::ALL[(at + by).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Engine {
    pub idle_rpm: f32,
    /// Where the fuel is cut, softly: over `limit_band_rpm` centred here.
    pub limit_rpm: f32,
    pub limit_band_rpm: f32,
    /// A running engine dragged below this stops.
    pub stall_rpm: f32,
    /// Full-throttle torque (N m) against rpm, rising in rpm. Below the
    /// first entry it falls in a straight line to nothing at a standstill;
    /// above the last it stays.
    pub torque_curve: Vec<(f32, f32)>,
    /// The share of that curve the engine gives as it is fitted, with
    /// its fan, generator, air cleaner and exhaust (the published curve
    /// is of the bare engine).
    pub torque_scale: f32,
    /// What the engine takes to turn with the throttle closed: N m, and
    /// N m for each rpm.
    pub friction: f32,
    pub friction_per_rpm: f32,
    /// With the flywheel, kg m².
    pub inertia: f32,
    /// The most throttle the idle circuit adds by itself, and how hard it
    /// answers: throttle for the engine's speed falling by all of idle.
    pub idle_authority: f32,
    pub idle_gain: f32,
    /// How hard the torque shakes as the engine is lugged from idle down
    /// to stalling, N m.
    pub lug_shudder: f32,
    /// What it takes to turn a stopped engine over its compression, N m:
    /// what holds a vehicle parked in gear.
    pub compression: f32,
    /// The starter: torque at a standstill on a full battery, and the
    /// speed at which it gives none.
    pub starter_torque: f32,
    pub starter_rpm: f32,
    /// The engine fires once it has turned above `catch_rpm` for this
    /// long: warm (at the thermostat's temperature) and cold (at 0 °C).
    pub catch_rpm: f32,
    pub catch_warm_s: f32,
    pub catch_cold_s: f32,
    /// A sharp lift of the throttle above this speed may backfire: this
    /// often, of such lifts.
    pub backfire_rpm: f32,
    pub backfire_chance: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Clutch {
    /// What it holds fully engaged, N m.
    pub capacity: f32,
    /// The automatic clutch helper: seconds to take up after a shift.
    pub engage_time: f32,
    /// Pulling away, it starts to bite at `bite_rpm` and is home at
    /// `home_rpm`, so the engine is never pulled down below the first.
    pub bite_rpm: f32,
    pub home_rpm: f32,
    /// It lets go below this when the vehicle is braked to a stop.
    pub release_rpm: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Gearbox {
    pub first: f32,
    pub second: f32,
    pub third: f32,
    pub fourth: f32,
    pub reverse: f32,
    /// Without the clutch a gear goes in only with the engine within this
    /// of the speed the gear wants, rpm.
    pub match_rpm: f32,
    /// First and reverse have no synchromesh: above this road speed (m/s)
    /// they do not go in at all.
    pub crash_speed: f32,
    /// Seconds a driver's hand takes to move the lever from one gear to
    /// the next: what the scripted driver of the acceleration check
    /// takes, with no drive meanwhile.
    pub shift_time: f32,
}

impl Gearbox {
    /// Engine turns for one of the gearbox's output; negative in reverse,
    /// zero in neutral.
    pub fn ratio(&self, gear: Gear) -> f32 {
        match gear {
            Gear::Reverse => -self.reverse,
            Gear::Neutral => 0.0,
            Gear::First => self.first,
            Gear::Second => self.second,
            Gear::Third => self.third,
            Gear::Fourth => self.fourth,
        }
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Transfer {
    pub high: f32,
    pub low: f32,
    /// Axle and hub reduction together.
    pub final_drive: f32,
    /// The share of the engine's torque that reaches the wheels.
    pub efficiency: f32,
    /// Low range goes in only below this road speed, m/s.
    pub low_below: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Fuel {
    /// Litres each of the two tanks holds.
    pub tank_l: f32,
    /// Litres an hour at idle, and litres for each kilowatt hour the
    /// engine gives at the flywheel on top of it.
    pub idle_lph: f32,
    pub per_kwh: f32,
    /// What the carburettor's bowl holds, litres: how long the engine
    /// runs on after the tank is dry.
    pub bowl_l: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Cooling {
    /// Where the thermostat holds the coolant, °C.
    pub thermostat_c: f32,
    /// Warming, °C a second: at idle, and added at full power.
    pub warm_idle: f32,
    pub warm_power: f32,
    /// The share of its excess over the air that the engine sheds each
    /// second standing still, and added for each m/s of road speed.
    pub shed: f32,
    pub shed_speed: f32,
    /// The radiator, once the thermostat opens: the share of the excess
    /// over the thermostat's temperature shed each second.
    pub radiator: f32,
    /// The air, °C, until the weather gives it.
    pub air_c: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Electrics {
    pub battery_ah: f32,
    /// Amperes drawn: by the starter, by the ignition with the key on, by
    /// the lights, and added by high beam.
    pub starter_a: f32,
    pub ignition_a: f32,
    pub lights_a: f32,
    pub high_beam_a: f32,
    /// By the wipers, the indicators while they are lit, the horn and the
    /// brake lamps.
    pub wipers_a: f32,
    pub indicators_a: f32,
    pub horn_a: f32,
    pub brake_lamps_a: f32,
    /// The generator gives up to this, from `generator_rpm` up.
    pub generator_a: f32,
    pub generator_rpm: f32,
    /// The most a flat battery takes in charge, amperes.
    pub charge_a: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Powertrain {
    pub engine: Engine,
    pub clutch: Clutch,
    pub gearbox: Gearbox,
    pub transfer: Transfer,
    pub fuel: Fuel,
    pub cooling: Cooling,
    pub electrics: Electrics,
}

/// A needle: the part that is it, and its angle (degrees, of the part) at
/// two readings of what it shows.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Needle {
    pub part: String,
    pub low: f32,
    pub low_angle: f32,
    pub high: f32,
    pub high_angle: f32,
}

impl Needle {
    /// The angle for a reading, held to the dial's ends.
    pub fn angle(&self, reading: f32) -> f32 {
        let share = ((reading - self.low) / (self.high - self.low)).clamp(0.0, 1.0);
        self.low_angle + (self.high_angle - self.low_angle) * share
    }
}

/// A part turned to one of two angles (degrees): a lever, or a pedal
/// between let go and pressed.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Throw {
    pub part: String,
    pub off: f32,
    pub on: f32,
}

/// How the gear lever leans in one gear, degrees: fore and aft, and
/// across the gate.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Lean {
    pub fore: f32,
    pub across: f32,
}

/// The gear lever leans two ways, so its node is two parts: the first
/// listed leans it fore and aft, the second across the gate.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct GearLever {
    pub part: String,
    pub neutral: Lean,
    pub first: Lean,
    pub second: Lean,
    pub third: Lean,
    pub fourth: Lean,
    pub reverse: Lean,
}

impl GearLever {
    pub fn pose(&self, gear: Gear) -> Lean {
        match gear {
            Gear::Reverse => self.reverse,
            Gear::Neutral => self.neutral,
            Gear::First => self.first,
            Gear::Second => self.second,
            Gear::Third => self.third,
            Gear::Fourth => self.fourth,
        }
    }
}

/// The dashboard and the driver's controls, as far as they show what the
/// powertrain is doing.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Dash {
    /// km/h.
    pub speed: Needle,
    /// Amperes into (positive) or out of the battery.
    pub amp: Needle,
    /// kgf/cm².
    pub oil: Needle,
    /// °C.
    pub temp: Needle,
    /// The selected tank, 0 (empty) to 1.
    pub fuel: Needle,
    /// Seconds a needle takes to cover most of a change.
    pub needle_time: f32,
    /// The lamps: the node whose lens lights, and the material of the
    /// lens under it.
    pub oil_lamp: Lamp,
    pub high_beam: Lamp,
    /// The oil lamp is lit below this pressure, kgf/cm².
    pub oil_lamp_below: f32,
    pub gear: GearLever,
    /// Front axle: free, engaged.
    pub transfer_front: Throw,
    /// Range: high, low.
    pub transfer_range: Throw,
    pub handbrake: Throw,
    pub pedal_clutch: Throw,
    pub pedal_brake: Throw,
    pub pedal_throttle: Throw,
    /// Seconds a lever takes to move.
    pub lever_time: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Lamp {
    /// The node the lens is drawn under.
    pub node: String,
    /// The name of the lens's material in the model.
    pub material: String,
    /// What it glows with when lit: linear red, green, blue.
    pub glow: (f32, f32, f32),
}

impl Powertrain {
    pub fn check(&self) -> Result<(), String> {
        let engine = &self.engine;
        if engine.torque_curve.len() < 2
            || !engine.torque_curve.is_sorted_by(|a, b| a.0 < b.0)
            || engine.torque_curve.iter().any(|&(rpm, _)| rpm <= 0.0)
        {
            return Err("the torque curve needs two or more entries of rising rpm".into());
        }
        if engine.inertia <= 0.0 || engine.idle_rpm <= engine.stall_rpm {
            return Err("the engine needs an inertia and an idle above its stalling speed".into());
        }
        if engine.limit_rpm <= engine.idle_rpm || engine.limit_band_rpm <= 0.0 {
            return Err("the engine's limit must be above its idle".into());
        }
        if self.clutch.capacity <= 0.0 || self.clutch.home_rpm <= self.clutch.bite_rpm {
            return Err("the clutch needs a capacity, and to be home above where it bites".into());
        }
        let gearbox = &self.gearbox;
        let ratios = [
            gearbox.first,
            gearbox.second,
            gearbox.third,
            gearbox.fourth,
            gearbox.reverse,
        ];
        if ratios.iter().any(|ratio| *ratio <= 0.0) {
            return Err("every gear needs a ratio above zero".into());
        }
        let transfer = &self.transfer;
        if transfer.high <= 0.0 || transfer.low <= 0.0 || transfer.final_drive <= 0.0 {
            return Err("the transfer case and final drive need ratios above zero".into());
        }
        if !(0.0..=1.0).contains(&transfer.efficiency) || transfer.efficiency == 0.0 {
            return Err("driveline efficiency is above 0 and no more than 1".into());
        }
        if self.fuel.tank_l <= 0.0 || self.fuel.bowl_l <= 0.0 {
            return Err("the tanks and the carburettor's bowl hold something".into());
        }
        if self.electrics.battery_ah <= 0.0 {
            return Err("the battery needs a capacity".into());
        }
        Ok(())
    }
}
