/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Wear and failure (handoff V7). The jeep's parts wear with use and
//! fail for a cause: an engine without coolant overheats, one without
//! oil seizes, a tired battery cranks slowly, worn plugs misfire, a
//! radiator leaks, tyres puncture and hard knocks damage what is behind
//! them.
//!
//! [`Wear`] is the state that is not a part's own condition: the engine
//! block's condition, leaks, broken lamps and the generator the chances
//! are drawn from. It is part of the vehicle's `Parts`. A fitted part's
//! condition is its slot's (0 to 100, as the inventory has it).
//!
//! - `step`: one step of all of it, as plain functions of numbers
//!   ([`step::tick`]); the same step ages a jeep by a scripted drive
//!   (`age`).
//! - `health`: what the engine, the starter and the tyres can do as
//!   they are, which the powertrain and the wheels read through
//!   `PartsState`.
//! - `impact`: what the body hits.
//!
//! Nothing here draws or sounds: [`WearState`] and the messages below
//! are for handoffs V9 (sound) and V10 (smoke and steam).

pub mod age;
pub mod health;
pub mod impact;
pub mod step;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

use super::{
    Drivetrain, Panels, Parts, RunningGear, Vehicle, VehicleControls,
    definition::{Definitions, VehicleDef},
    parts::work::Job,
};
use crate::weather::WeatherState;

pub use impact::Zone;
pub use step::WearRun;

/// A condition as the definition's `wear` has it, 0 to 1, of a slot's
/// 0 to 100.
pub fn share(condition: f32) -> f32 {
    (condition / 100.0).clamp(0.0, 1.0)
}

/// What of a vehicle's wear is not a part's own condition.
#[derive(Clone, Debug, PartialEq)]
pub struct Wear {
    /// The engine block's condition, 0 to 1. It is not a part that
    /// comes off.
    pub engine: f32,
    pub seized: bool,
    /// Engine kits put into a seized engine: it takes two.
    pub kits: u8,
    /// It stopped from heat and does not start until it has cooled.
    pub cooked: bool,
    /// Seconds kept turning at the heat that stops it, and seconds run
    /// without oil (weighted by the load).
    pub hot_for: f32,
    pub dry_for: f32,
    /// Seconds since it fired; nothing while it is stopped.
    pub run_for: f32,
    /// The sump leaks this fast, litres a second.
    pub oil_leak: f32,
    /// Each tank is holed.
    pub fuel_leak: [bool; 2],
    /// Each headlamp is broken: left, right.
    pub lamps_broken: [bool; 2],
    /// What the chances were first drawn from, and where the generator
    /// is now.
    pub seed: u64,
    pub(super) rng: u64,
    /// How far the idle has wandered, rpm.
    pub wander: f32,
    /// The battery is in a deep discharge that has been counted.
    pub(super) deep: bool,
}

impl Default for Wear {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Wear {
    /// A vehicle as new.
    pub fn new(seed: u64) -> Self {
        Self {
            engine: 1.0,
            seized: false,
            kits: 0,
            cooked: false,
            hot_for: 0.0,
            dry_for: 0.0,
            run_for: 0.0,
            oil_leak: 0.0,
            fuel_leak: [false; 2],
            lamps_broken: [false; 2],
            seed,
            rng: seed,
            wander: 0.0,
            deep: false,
        }
    }

    /// Starts the chances again from `seed`.
    pub fn reseed(&mut self, seed: u64) {
        self.seed = seed;
        self.rng = seed;
    }

    /// The next chance, 0 to 1 (never 1). The same seed gives the same
    /// run of them.
    pub fn chance(&mut self) -> f32 {
        // SplitMix64.
        self.rng = self.rng.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }

    /// What salts the turns that miss, so that two vehicles do not miss
    /// the same ones.
    pub fn salt(&self) -> u32 {
        (self.seed as u32) ^ ((self.seed >> 32) as u32)
    }
}

/// What wear and failure show of a vehicle, for the handoffs that draw
/// and sound it (V9, V10). Written here and nowhere else.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct WearState {
    /// Exhaust smoke, 0 to 1: a worn engine burning oil, a rich mixture.
    pub smoke: f32,
    /// Steam from the radiator, 0 to 1.
    pub steam: f32,
    /// How unevenly it idles, 0 to 1.
    pub roughness: f32,
    /// The starter's speed as a share of a strong battery's; nothing
    /// while it is not turning.
    pub starter_speed: f32,
    pub overheating: bool,
    pub seized: bool,
    pub coolant_leak: bool,
    pub oil_leak: bool,
    pub fuel_leak: bool,
}

/// A turn of the engine missed (one message a step at the most, with
/// how many did).
#[derive(Message, Clone, Copy, Debug)]
pub struct Misfire {
    pub vehicle: Entity,
    pub turns: u32,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SteamStarted {
    pub vehicle: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SteamStopped {
    pub vehicle: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct EngineSeized {
    pub vehicle: Entity,
}

/// The starter was asked for and the battery only clicked its solenoid.
#[derive(Message, Clone, Copy, Debug)]
pub struct StarterClick {
    pub vehicle: Entity,
}

/// A tyre was holed. `slow`: it will be flat in a few minutes; otherwise
/// it is flat now.
#[derive(Message, Clone, Copy, Debug)]
pub struct TyrePunctured {
    pub vehicle: Entity,
    pub wheel: usize,
    pub slow: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct TyreFlat {
    pub vehicle: Entity,
    pub wheel: usize,
}

/// The body hit something: where, and the closing speed, km/h.
#[derive(Message, Clone, Copy, Debug)]
pub struct ImpactTaken {
    pub vehicle: Entity,
    pub zone: Zone,
    pub strength: f32,
}

/// What can leak.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leak {
    Coolant,
    Oil,
    Fuel,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct LeakStarted {
    pub vehicle: Entity,
    pub leak: Leak,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct LeakStopped {
    pub vehicle: Entity,
    pub leak: Leak,
}

/// A headlamp broke: 0 the left, 1 the right.
#[derive(Message, Clone, Copy, Debug)]
pub struct LampBroken {
    pub vehicle: Entity,
    pub lamp: usize,
}

/// A repair with a kit began, and ended: done, or given up.
#[derive(Message, Clone, Copy, Debug)]
pub struct RepairStarted {
    pub vehicle: Entity,
    pub job: Job,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct RepairEnded {
    pub vehicle: Entity,
    pub job: Job,
    pub done: bool,
}

/// What a step of the wear came to, for the messages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Misfire(u32),
    Steam(bool),
    Seized,
    StarterClick,
    Punctured { wheel: usize, slow: bool },
    Flat(usize),
    Leak(Leak, bool),
    LampBroken(usize),
    Impact(Zone, f32),
}

/// Tells the rest of the game what came of a step.
pub(crate) fn tell(world: &mut World, vehicle: Entity, events: &[Event]) {
    for event in events {
        match *event {
            Event::Misfire(turns) => {
                world.write_message(Misfire { vehicle, turns });
            }
            Event::Steam(true) => {
                world.write_message(SteamStarted { vehicle });
            }
            Event::Steam(false) => {
                world.write_message(SteamStopped { vehicle });
            }
            Event::Seized => {
                world.write_message(EngineSeized { vehicle });
            }
            Event::StarterClick => {
                world.write_message(StarterClick { vehicle });
            }
            Event::Punctured { wheel, slow } => {
                world.write_message(TyrePunctured {
                    vehicle,
                    wheel,
                    slow,
                });
            }
            Event::Flat(wheel) => {
                world.write_message(TyreFlat { vehicle, wheel });
            }
            Event::Leak(leak, true) => {
                world.write_message(LeakStarted { vehicle, leak });
            }
            Event::Leak(leak, false) => {
                world.write_message(LeakStopped { vehicle, leak });
            }
            Event::LampBroken(lamp) => {
                world.write_message(LampBroken { vehicle, lamp });
            }
            Event::Impact(zone, strength) => {
                world.write_message(ImpactTaken {
                    vehicle,
                    zone,
                    strength,
                });
            }
        }
    }
}

/// The acceleration of gravity, m/s².
const GRAVITY: f32 = 9.81;

/// The debug panel's clock: every vehicle's wear is stepped this many
/// times over, as if it had been driven that much longer.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WearClock(pub f32);

impl Default for WearClock {
    fn default() -> Self {
        Self(1.0)
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<WearClock>()
        .add_message::<Misfire>()
        .add_message::<SteamStarted>()
        .add_message::<SteamStopped>()
        .add_message::<EngineSeized>()
        .add_message::<StarterClick>()
        .add_message::<TyrePunctured>()
        .add_message::<TyreFlat>()
        .add_message::<ImpactTaken>()
        .add_message::<LeakStarted>()
        .add_message::<LeakStopped>()
        .add_message::<LampBroken>()
        .add_message::<RepairStarted>()
        .add_message::<RepairEnded>()
        .add_systems(FixedUpdate, run.before(super::powertrain::SupplySystems));
    impact::build(app);
}

/// What the step reads of a vehicle.
fn sample(
    def: &VehicleDef,
    controls: &VehicleControls,
    gear: &RunningGear,
    drivetrain: &Drivetrain,
    (air_c, hood_open): (f32, bool),
    up: Vec3,
) -> step::Sample {
    let resting = super::dynamics::wheel_shares(def);
    let peak = def.chassis.as_ref().map_or(1.0, |chassis| {
        chassis
            .powertrain
            .engine
            .torque_curve
            .iter()
            .map(|&(at, torque)| torque * super::powertrain::engine::rad_s(at))
            .fold(1.0, f32::max)
    });
    let power = drivetrain.torques.engine * drivetrain.crank.speed;
    step::Sample {
        running: drivetrain.running,
        starter: controls.starter && controls.ignition,
        rpm: drivetrain.rpm(),
        load: if drivetrain.running {
            drivetrain.throttle
        } else {
            0.0
        },
        power: (power / peak).clamp(0.0, 1.0),
        speed: gear.speed.abs(),
        choke: controls.choke,
        air_c,
        hood_open,
        slope: gear.pitch.abs().max(gear.roll.abs()).to_degrees(),
        tank: controls.tank.min(1),
        turns: drivetrain.crank.turn,
        wheels: gear
            .wheels
            .iter()
            .enumerate()
            .map(|(at, wheel)| {
                let down = wheel.fitted && wheel.grounded;
                step::Rolled {
                    speed: if down {
                        (wheel.spin * def.wheels.radius).abs().min(gear.speed.abs())
                    } else {
                        0.0
                    },
                    slip: if down {
                        wheel.slip_ratio.abs() + wheel.slip_angle.tan().abs()
                    } else {
                        0.0
                    },
                    surface: wheel.surface,
                    knock: if down {
                        let lean = (1.0 - wheel.normal.dot(up).powi(2)).max(0.0).sqrt();
                        wheel.load / (resting[at] * GRAVITY) * lean * gear.speed.abs()
                    } else {
                        0.0
                    },
                }
            })
            .collect(),
    }
}

type Worn<'a> = (
    Entity,
    &'a Vehicle,
    &'a VehicleControls,
    &'a RunningGear,
    &'a mut Drivetrain,
    &'a mut Parts,
    &'a mut WearRun,
    &'a mut WearState,
    Option<&'a Panels>,
    &'a Transform,
);

/// The wear, the fluids, the jack and each part's condition and
/// puncture.
type Digest = (Wear, [f32; 4], f32, Vec<(f32, Option<f32>)>);

/// What of a vehicle's parts a step can change, to tell whether it did.
fn worn(parts: &Parts) -> Digest {
    (
        parts.wear.clone(),
        [parts.fuel[0], parts.fuel[1], parts.coolant, parts.oil],
        parts.charge,
        parts
            .slots
            .iter()
            .flatten()
            .map(|fit| (fit.condition, fit.puncture))
            .collect(),
    )
}

/// Steps every vehicle's wear, asleep or not: a parked jeep cools and a
/// holed radiator empties.
fn run(world: &mut World, mut told: Local<Vec<(Entity, Event)>>) {
    let dt = world.resource::<Time>().delta_secs();
    if dt <= 0.0 {
        return;
    }
    let times = world.resource::<WearClock>().0.max(0.0);
    let air = world
        .get_resource::<WeatherState>()
        .map(|air| air.temperature);
    world.resource_scope(|world, defs: Mut<Definitions>| {
        let mut vehicles = world.query::<Worn>();
        for (
            entity,
            vehicle,
            controls,
            gear,
            mut drivetrain,
            mut parts,
            mut run,
            mut shown,
            panels,
            place,
        ) in vehicles.iter_mut(world)
        {
            let def = defs.get(vehicle.def);
            let (Some(chassis), Some(_)) = (&def.chassis, &def.wear) else {
                continue;
            };
            let hood = def
                .rig
                .fittings
                .status_panel
                .zip(panels)
                .is_some_and(|(panel, panels)| panels.fraction(panel) > 0.5);
            let air_c = air.unwrap_or(chassis.powertrain.cooling.air_c);
            let up = *place.up();
            let seen = sample(def, controls, gear, &drivetrain, (air_c, hood), up);
            let mut events = Vec::new();
            // Only what changes is marked: a parked, cold, sound jeep
            // leaves its parts untouched.
            let before = worn(&parts);
            let mut temperature = drivetrain.temperature;
            let run = run.bypass_change_detection();
            {
                let parts = parts.bypass_change_detection();
                step::tick(def, parts, run, &mut temperature, &seen, dt, &mut events);
                if times > 1.0 {
                    // The clock run fast: the same step again, without
                    // the wheels' knocks, which happen once.
                    let again = step::Sample {
                        wheels: seen
                            .wheels
                            .iter()
                            .map(|wheel| step::Rolled {
                                knock: 0.0,
                                ..*wheel
                            })
                            .collect(),
                        ..seen.clone()
                    };
                    let more = dt * (times - 1.0);
                    step::tick(def, parts, run, &mut temperature, &again, more, &mut events);
                }
            }
            if before != worn(&parts) {
                parts.set_changed();
            }
            if drivetrain.temperature != temperature {
                drivetrain.temperature = temperature;
            }
            let state = health::shown(def, &parts, &seen, temperature);
            if *shown != state {
                *shown = state;
            }
            told.extend(events.into_iter().map(|event| (entity, event)));
        }
    });
    for (vehicle, event) in told.drain(..) {
        tell(world, vehicle, &[event]);
    }
}
