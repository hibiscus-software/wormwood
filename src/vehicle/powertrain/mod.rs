/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The engine and what it turns (handoff V3): an engine, a clutch, a
//! gearbox with reverse, a two-range transfer case and the handbrake on
//! its output. The front axle is engaged by a lever, or driven all the
//! time through a centre differential the same lever locks (handoff VT1).
//!
//! - `engine`: the engine as functions of numbers.
//! - `line`: the crank, the couplings and the wheels stepped as one.
//! - `helper`: the automatic clutch.
//! - `supplies`: fuel, coolant, battery and what is published.
//!
//! What comes in is [`VehicleControls`] (pedals, levers, key), the
//! [`AutoClutch`] switch and the vehicle's `PartsState`. What goes out, for the
//! handoffs that follow, is [`EngineState`] and the messages below, and
//! nothing else. [`Drivetrain`] is the working state: the vehicle's
//! physics step (`dynamics::step`) steps it with the wheels, and only the
//! debug panel reads it besides.

pub mod engine;
pub mod helper;
pub mod line;
mod supplies;

pub use supplies::SupplySystems;

use bevy::{ecs::system::SystemParam, prelude::*};

use self::{
    engine::Firing,
    helper::{Helper, Seen},
    line::{Beside, Crank, Line, Ran},
};
use super::{
    VehicleControls,
    definition::{
        chassis::{Chassis, Driven},
        powertrain::Gear,
    },
    parts::PartsState,
};

pub use supplies::EngineState;

/// A running engine may be below its stalling speed for this long after
/// it fires, seconds: it fires at the starter's speed.
const CATCH_GRACE: f32 = 0.5;
/// A refused gear grinds this often while the lever is held against it,
/// seconds.
const GRIND_EVERY: f32 = 0.3;
/// The clutch counts as let go below this, for a gear to go in.
const CLUTCH_OPEN: f32 = 0.1;
/// The brake pedal from which the helper counts the vehicle as held on
/// its brakes.
const HELD_ON_THE_BRAKE: f32 = 0.3;
/// The bowl's fuel reaches every turn of the engine above this share of
/// it; below, turns miss.
const BOWL_LOW: f32 = 0.3;
/// A throttle let go by more than this within [`LIFT_TIME`] seconds is a
/// sharp lift.
const LIFT: f32 = 0.5;
const LIFT_TIME: f32 = 0.15;

/// Whether the automatic clutch helper works the clutch. Off, the clutch
/// follows the pedal exactly and the engine can be stalled. On, it cannot
/// be: an engine with fuel that is dragged below its stalling speed has
/// its clutch thrown out and keeps turning ([`Drivetrain::finish`]).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoClutch(pub bool);

/// The engine fired.
#[derive(Message, Clone, Copy, Debug)]
pub struct EngineStarted {
    pub vehicle: Entity,
}

/// The engine was switched off.
#[derive(Message, Clone, Copy, Debug)]
pub struct EngineStopped {
    pub vehicle: Entity,
}

/// The engine was dragged below its stalling speed, or ran dry.
#[derive(Message, Clone, Copy, Debug)]
pub struct EngineStalled {
    pub vehicle: Entity,
}

/// A gear went in or out, or the transfer case changed.
#[derive(Message, Clone, Copy, Debug)]
pub struct GearChanged {
    pub vehicle: Entity,
    pub gear: Gear,
    pub low_range: bool,
    pub four_wheel_drive: bool,
}

/// A gear was pushed at and did not go in. Sent again every 0.3 s for as
/// long as the lever is held against it.
#[derive(Message, Clone, Copy, Debug)]
pub struct GearGrind {
    pub vehicle: Entity,
    /// The gear asked for.
    pub gear: Gear,
}

/// The exhaust banged on a sharp lift of the throttle.
#[derive(Message, Clone, Copy, Debug)]
pub struct Backfire {
    pub vehicle: Entity,
}

/// The writers of the powertrain's messages.
#[derive(SystemParam)]
pub struct Told<'w> {
    started: MessageWriter<'w, EngineStarted>,
    stopped: MessageWriter<'w, EngineStopped>,
    stalled: MessageWriter<'w, EngineStalled>,
    changed: MessageWriter<'w, GearChanged>,
    grind: MessageWriter<'w, GearGrind>,
    backfire: MessageWriter<'w, Backfire>,
}

/// Torques along the driveline over the last physics step, N m, for the
/// debug panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Torques {
    /// At the flywheel.
    pub engine: f32,
    /// Through the clutch.
    pub clutch: f32,
    /// Out of the gearbox.
    pub gearbox: f32,
    /// Out of the transfer case, to both propeller shafts together.
    pub transfer: f32,
    /// At each axle's crown wheel, after the final drive and the losses:
    /// one for each of the chassis's axles, front first.
    pub axles: Vec<f32>,
    /// At each wheel.
    pub wheels: Vec<f32>,
}

/// The powertrain's working state.
#[derive(Component, Clone, Debug)]
pub struct Drivetrain {
    pub crank: Crank,
    /// The engine burns fuel.
    pub running: bool,
    /// The starter turns it.
    pub cranking: bool,
    /// Seconds turned above the catching speed with the starter.
    turned_for: f32,
    /// The start as it stands, for the prompt and the debug panel.
    pub starting: Starting,
    /// Seconds since it fired.
    since_catch: f32,
    pub gear: Gear,
    pub low_range: bool,
    pub four_wheel_drive: bool,
    /// The clutch, 0 (let go) to 1 (home).
    pub clutch: f32,
    /// It passes no less than is asked of it: the engine and the gearbox
    /// turn as one.
    pub clutch_locked: bool,
    pub helper: Helper,
    /// The helper worked the clutch this step.
    helped: bool,
    /// The engine can make power as it is: the helper does not keep one
    /// alive that cannot.
    able: bool,
    /// Seconds until a refused gear grinds again.
    grind_in: f32,
    /// The throttle a moment ago, to see a sharp lift.
    throttle_was: f32,
    lifted: bool,
    /// Litres in the carburettor's bowl.
    pub bowl: f32,
    /// Coolant, °C.
    pub temperature: f32,
    /// The throttle in effect (idle circuit and limiter included) and the
    /// share of full torque at this speed.
    pub throttle: f32,
    /// The engine against the gearbox's input, rpm.
    pub slip_rpm: f32,
    pub torques: Torques,
    /// Litres an hour, amperes into the battery, kgf/cm² of oil.
    pub fuel_lph: f32,
    pub amps: f32,
    pub oil: f32,
}

/// How a start is going (handoff VT1c): what the starter has of its
/// torque, how long the engine has turned fast enough to fire and how
/// long it must.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Starting {
    /// The share of its torque the starter has: nothing with the key
    /// off, the starter not asked for, or a battery that only clicks.
    pub starter: f32,
    /// Seconds turned above the catching speed, and seconds needed.
    pub turned: f32,
    pub needed: f32,
}

impl Drivetrain {
    pub fn new(chassis: &Chassis, wheels: usize) -> Self {
        let train = &chassis.powertrain;
        Self {
            crank: Crank::default(),
            running: false,
            cranking: false,
            turned_for: 0.0,
            starting: Starting::default(),
            since_catch: 0.0,
            gear: Gear::Neutral,
            low_range: false,
            four_wheel_drive: false,
            clutch: 1.0,
            clutch_locked: false,
            helper: Helper::Home,
            helped: false,
            able: true,
            grind_in: 0.0,
            throttle_was: 0.0,
            lifted: false,
            bowl: train.fuel.bowl_l,
            temperature: train.cooling.air_c,
            throttle: 0.0,
            slip_rpm: 0.0,
            torques: Torques {
                wheels: vec![0.0; wheels],
                axles: vec![0.0; chassis.axles.len()],
                ..Default::default()
            },
            fuel_lph: 0.0,
            amps: 0.0,
            oil: 0.0,
        }
    }

    pub fn rpm(&self) -> f32 {
        engine::rpm(self.crank.speed)
    }

    /// The engine at idle, warm, as if it had been started and left: for
    /// the checks, which begin with it running.
    pub fn running(chassis: &Chassis, wheels: usize) -> Self {
        let train = &chassis.powertrain;
        let mut drivetrain = Self::new(chassis, wheels);
        drivetrain.running = true;
        drivetrain.since_catch = CATCH_GRACE;
        drivetrain.crank.speed = engine::rad_s(train.engine.idle_rpm);
        drivetrain.temperature = train.cooling.thermostat_c;
        drivetrain
    }

    /// Engine turns for one of the crown wheels with `gear` in.
    pub fn ratio(&self, chassis: &Chassis, gear: Gear) -> f32 {
        let train = &chassis.powertrain;
        let range = if self.low_range {
            train.transfer.low
        } else {
            train.transfer.high
        };
        train.gearbox.ratio(gear) * range * train.transfer.final_drive
    }

    fn changed(&self, vehicle: Entity) -> GearChanged {
        GearChanged {
            vehicle,
            gear: self.gear,
            low_range: self.low_range,
            four_wheel_drive: self.four_wheel_drive,
        }
    }

    /// Before the wheels are stepped: the key and the starter, the levers
    /// and the clutch. `speed` is the vehicle's, forward, m/s; `crown` the
    /// rear crown wheel's, rad/s. Hands back the driveline for the step
    /// and what is asked of the engine.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        vehicle: Entity,
        chassis: &Chassis,
        controls: &VehicleControls,
        supplies: &PartsState,
        auto: AutoClutch,
        (speed, crown): (f32, f32),
        dt: f32,
        told: &mut Told,
    ) -> (Line, Firing) {
        let train = &chassis.powertrain;
        let (motor, gearbox, transfer) = (&train.engine, &train.gearbox, &train.transfer);
        let rpm = self.rpm();

        // The key and the starter. An engine that cannot run as it is
        // (seized, worn out, its plugs dead) stops as if it had stalled.
        let health = &supplies.engine;
        let sparks = controls.ignition && supplies.sparks() && health.runs;
        if self.running && !sparks {
            self.running = false;
            if controls.ignition && supplies.sparks() {
                told.stalled.write(EngineStalled { vehicle });
            } else {
                told.stopped.write(EngineStopped { vehicle });
            }
        }
        self.able = health.power > 0.0;
        let starter = if controls.starter && controls.ignition {
            supplies.starter()
        } else {
            0.0
        };
        self.cranking = starter > 0.0;
        let fed = self.bowl > 0.0;
        let catches = sparks && fed && health.starts && rpm > motor.catch_rpm;
        let after = engine::catch_time(motor, &train.cooling, self.temperature) * health.start;
        if self.cranking && !self.running && catches {
            self.turned_for += dt;
            if self.turned_for >= after {
                // Weak plugs fire only some of the times they would: the
                // starter has to turn it as long again.
                let turn = self
                    .crank
                    .turn
                    .wrapping_add(health.salt)
                    .wrapping_add(104_729);
                if engine::fires(turn, health.start_chance) {
                    self.running = true;
                    self.since_catch = 0.0;
                    told.started.write(EngineStarted { vehicle });
                } else {
                    self.turned_for = 0.0;
                }
            }
        } else {
            self.turned_for = 0.0;
        }
        self.starting = Starting {
            starter,
            turned: self.turned_for,
            needed: after,
        };

        // The transfer case. Low range needs the front axle engaged and
        // the vehicle near enough standing; the front axle cannot be let
        // go while low range is in. Where the front axle is always driven
        // through a centre differential the lever is its lock, and the
        // range does not wait on it.
        let front_drive = chassis.axles[0].driven;
        let centre = matches!(front_drive, Driven::Centre(_));
        let was = (self.low_range, self.four_wheel_drive);
        if controls.front_drive || !self.low_range || centre {
            self.four_wheel_drive = controls.front_drive;
        }
        let mut refused = None;
        if controls.low_range != self.low_range {
            let slow = speed.abs() < transfer.low_below;
            if slow && (self.four_wheel_drive || !controls.low_range || centre) {
                self.low_range = controls.low_range;
            } else {
                refused = Some(self.gear);
            }
        }
        if was != (self.low_range, self.four_wheel_drive) {
            told.changed.write(self.changed(vehicle));
        }

        // The clutch: the helper's, or the pedal's.
        let mut throttle = controls
            .throttle
            .max(controls.hand_throttle)
            .clamp(0.0, 1.0);
        let shifting = controls.gear != self.gear;
        self.helped = auto.0;
        if auto.0 {
            let seen = Seen {
                clutch: self.clutch,
                engine_rpm: rpm,
                shaft_rpm: engine::rpm(self.ratio(chassis, self.gear) * crown),
                idle_rpm: motor.idle_rpm,
                shifting,
                in_gear: self.gear != Gear::Neutral,
                braking: controls.brake > HELD_ON_THE_BRAKE,
            };
            let (clutch, share) = self.helper.step(&train.clutch, &seen, dt);
            // A foot on the pedal as well only holds it further out.
            self.clutch = clutch.min(1.0 - controls.clutch.clamp(0.0, 1.0));
            throttle *= share;
        } else {
            self.clutch = 1.0 - controls.clutch.clamp(0.0, 1.0);
            self.helper = Helper::Home;
        }

        // The gear lever. With the clutch let go a gear goes straight in;
        // without it only when the engine is near the speed the gear
        // wants. First and reverse have no synchromesh and do not go in on
        // the move at all. A gear that is refused leaves the box in
        // neutral: the lever came out of the old one to try.
        if shifting {
            let wanted = controls.gear;
            let crash = matches!(wanted, Gear::First | Gear::Reverse);
            let matched =
                (rpm - engine::rpm(self.ratio(chassis, wanted) * crown)).abs() < gearbox.match_rpm;
            let goes_in = wanted == Gear::Neutral
                || ((self.clutch < CLUTCH_OPEN || matched)
                    && !(crash && speed.abs() > gearbox.crash_speed));
            if goes_in {
                self.gear = wanted;
                told.changed.write(self.changed(vehicle));
            } else {
                if self.gear != Gear::Neutral {
                    self.gear = Gear::Neutral;
                    told.changed.write(self.changed(vehicle));
                }
                // The helper is still letting go: the gear waits for it
                // and does not grind.
                let too_fast = crash && speed.abs() > gearbox.crash_speed;
                if !auto.0 || too_fast {
                    refused = Some(wanted);
                }
            }
        }
        self.grind_in = (self.grind_in - dt).max(0.0);
        if let Some(gear) = refused
            && self.grind_in == 0.0
        {
            self.grind_in = GRIND_EVERY;
            told.grind.write(GearGrind { vehicle, gear });
        }

        // A sharp lift at speed may bang in the exhaust.
        self.throttle_was += (throttle - self.throttle_was) * (dt / LIFT_TIME).min(1.0);
        let lifted = self.throttle_was - throttle > LIFT;
        if lifted
            && !self.lifted
            && self.running
            && rpm > motor.backfire_rpm
            && engine::fires(self.crank.turn.wrapping_add(7919), motor.backfire_chance)
        {
            told.backfire.write(Backfire { vehicle });
        }
        self.lifted = lifted;

        let front = &chassis.axles[0];
        let mut shaft = chassis.shaft();
        let rear = shaft.next().unwrap_or([front.left, front.right]);
        let line = Line {
            ratio: self.ratio(chassis, self.gear),
            clutch: train.clutch.capacity * self.clutch,
            brake: if controls.handbrake {
                chassis.brakes.handbrake_nm * transfer.final_drive
            } else {
                0.0
            },
            loss: 1.0 - transfer.efficiency,
            tied: self.four_wheel_drive && front_drive != Driven::Never,
            rear,
            front: [front.left, front.right],
            beside: Beside::of(shaft).unwrap_or_default(),
            centre: match front_drive {
                Driven::Centre(share) => share,
                _ => 0.0,
            },
            engine_inertia: motor.inertia,
        };
        let firing = Firing {
            running: self.running,
            throttle,
            fuel: (self.bowl / (BOWL_LOW * train.fuel.bowl_l)).clamp(0.0, 1.0),
            starter,
            starter_speed: health.starter_speed,
            power: health.power,
            spark: 1.0 - health.misses(throttle),
            salt: health.salt,
            idle_shift: health.idle_shift,
            shake: health.shake,
        };
        (line, firing)
    }

    /// After the wheels are stepped: whether the engine still runs, and
    /// what the driveline did.
    pub fn finish(
        &mut self,
        vehicle: Entity,
        chassis: &Chassis,
        line: &Line,
        ran: &Ran,
        dt: f32,
        told: &mut Told,
    ) {
        let train = &chassis.powertrain;
        let motor = &train.engine;
        let rpm = self.rpm();
        self.since_catch += dt;
        if self.running && rpm < motor.stall_rpm && !self.cranking && self.since_catch > CATCH_GRACE
        {
            if self.helped && self.bowl > 0.0 && self.able {
                // The helper's foot is quicker than this: wheels that
                // lock, or a wall, stop the gearbox within a step. The
                // clutch goes out, the engine is left turning at the
                // least it runs at, and the clutch is taken up again as
                // the engine's speed allows.
                self.clutch = 0.0;
                self.helper = Helper::TakeUp(0.0);
                self.crank.speed = self.crank.speed.max(engine::rad_s(motor.stall_rpm));
            } else {
                self.running = false;
                told.stalled.write(EngineStalled { vehicle });
            }
        }
        self.clutch_locked = ran.clutch_locked;
        self.throttle = ran.throttle;
        // The shaft the clutch turns: the driven axles' crown wheels,
        // and through a centre differential the front one by its share.
        let crown = |axle: [usize; 2]| 0.5 * (ran.wheels[axle[0]].spin + ran.wheels[axle[1]].spin);
        let behind = line.shaft().map(crown).sum::<f32>() / line.shaft().count() as f32;
        let shaft = if line.centre > 0.0 {
            line.centre * crown(line.front) + (1.0 - line.centre) * behind
        } else {
            behind
        };
        self.slip_rpm = if line.ratio == 0.0 {
            0.0
        } else {
            rpm - engine::rpm(line.ratio * shaft)
        };
        let range = if self.low_range {
            train.transfer.low
        } else {
            train.transfer.high
        };
        let gearbox = ran.clutch * train.gearbox.ratio(self.gear);
        self.torques.engine = ran.engine;
        self.torques.clutch = ran.clutch;
        self.torques.gearbox = gearbox;
        self.torques.transfer = gearbox * range;
        self.torques.axles.clear();
        self.torques.axles.extend(
            chassis
                .axles
                .iter()
                .map(|axle| ran.wheels[axle.left].driven + ran.wheels[axle.right].driven),
        );
        self.torques.wheels.clear();
        self.torques
            .wheels
            .extend(ran.wheels.iter().map(|wheel| wheel.driven));
    }

    /// What the driveline can hold the crown wheels still with, N m at
    /// the crown wheels: the handbrake, and a stopped engine's compression
    /// through the gears and the clutch.
    pub fn holds(&self, chassis: &Chassis, line: &Line) -> f32 {
        let motor = &chassis.powertrain.engine;
        let parked = !self.running && self.crank.speed == 0.0 && line.ratio != 0.0;
        let through = if parked {
            line.clutch.min(motor.compression) * line.ratio.abs()
        } else {
            0.0
        };
        line.brake + through
    }
}

pub(super) fn build(app: &mut App) {
    app.add_message::<EngineStarted>()
        .add_message::<EngineStopped>()
        .add_message::<EngineStalled>()
        .add_message::<GearChanged>()
        .add_message::<GearGrind>()
        .add_message::<Backfire>();
    supplies::build(app);
}
