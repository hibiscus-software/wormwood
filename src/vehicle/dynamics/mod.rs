/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How a vehicle stands and moves (handoff V2): one rigid body, no wheel
//! bodies and no joints. Each wheel is a short cylinder cast down the
//! body's own vertical from the top of its travel; where it lands gives
//! the suspension's travel, and spring, damper and tyre forces are put on
//! the body at the contact (`step`).
//!
//! - `suspension`: springs, dampers, bump stops and the rigid axle.
//! - `tyre`: grip against slip, the friction circle and wheel spin.
//! - `steering`: Ackermann angles and the steering's rate.
//! - `step`: the physics step, in Avian's `PhysicsSchedule`.
//!
//! What drives it is [`VehicleControls`]; what it does is in
//! [`RunningGear`]. The wheels are turned by the powertrain
//! (`super::powertrain`, handoff V3), which the step steps with them.
//! Nothing here reads a key: the debug drive (`super::debug::drive`)
//! writes the controls until handoff V5's player does.

pub mod steering;
mod step;
pub mod suspension;
pub mod tyre;

use std::time::Duration;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::world::terrain::Surface;

use super::{
    Vehicle,
    definition::{Definitions, VehicleDef, powertrain::Gear},
    pose::{AxlePose, VehiclePose},
};

/// What the driver asks of a vehicle: the pedals, the wheel, the levers,
/// the key and the switches. Levers and switches are where the driver
/// holds them; whether a gear goes in is the powertrain's to say
/// (`EngineState` has what is in).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleControls {
    /// 0 to 1 of the pedal.
    pub throttle: f32,
    /// -1 (full right lock) to 1 (full left).
    pub steer: f32,
    /// 0 to 1 of the pedal.
    pub brake: f32,
    /// 0 (up) to 1 (down) of the pedal. The automatic clutch
    /// (`powertrain::AutoClutch`) works the clutch itself and does not
    /// look at it.
    pub clutch: f32,
    pub handbrake: bool,
    /// The gear the lever is held in or against.
    pub gear: Gear,
    /// The transfer case's range lever.
    pub low_range: bool,
    /// The front axle's lever: engaged.
    pub front_drive: bool,
    /// The key is on.
    pub ignition: bool,
    /// The starter is held.
    pub starter: bool,
    /// The hand throttle: the least throttle the engine gets, 0 to 1.
    pub hand_throttle: f32,
    /// The choke, 0 to 1. Kept and not yet used (handoff V7).
    pub choke: f32,
    /// The fuel selector: 0 the left tank, 1 the right.
    pub tank: usize,
    pub lights: bool,
    pub high_beam: bool,
    /// The wipers' switch.
    pub wipers: bool,
    /// The indicator stalk, and the hazard switch.
    pub indicator: Turn,
    pub hazard: bool,
    /// The horn button is held.
    pub horn: bool,
}

/// Where the indicator stalk is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turn {
    #[default]
    Off,
    Left,
    Right,
}

/// One wheel, as of the last physics step.
#[derive(Clone, Copy, Debug)]
pub struct WheelState {
    /// Whether the wheel is on its hub. Without it the corner stands on
    /// the brake drum (handoffs V6 and V7 take wheels off).
    pub fitted: bool,
    /// rad/s, positive rolling forward.
    pub spin: f32,
    /// Radians rolled forward.
    pub angle: f32,
    /// Radians about the body's vertical, positive to the left.
    pub steer: f32,
    /// Metres risen from rest; negative is drooped.
    pub travel: f32,
    /// Metres settled into soft ground.
    pub sink: f32,
    /// What its tyre's grip is multiplied by as it is, where it stands:
    /// worn tread on wet or loose ground, a flat (handoff V7). 1 for a
    /// sound tyre.
    pub grip: f32,
    pub grounded: bool,
    /// Newtons on the ground.
    pub load: f32,
    pub slip_ratio: f32,
    /// Radians.
    pub slip_angle: f32,
    /// Held still by the brakes.
    pub locked: bool,
    /// The wheel's centre, the contact and the ground's normal there, in
    /// the world.
    pub centre: Vec3,
    pub point: Vec3,
    pub normal: Vec3,
    /// The force the ground puts on the vehicle there, newtons.
    pub force: Vec3,
    /// What it stands on; `None` on something that does not say.
    pub surface: Option<Surface>,
    /// 0 (dry) to 1 (soaked).
    pub wetness: f32,
    /// Seconds it has found nothing to stand on with the terrain above
    /// it: a wheel that has gone through the ground.
    pub under_ground: f32,
    /// Where the tyre is holding the ground, while it holds.
    anchor: Option<Vec3>,
    /// Standing with the tyre holding the ground: the force it was held
    /// with along the wheel's heading, N, and the hold's share.
    stood: Option<(f32, f32)>,
    /// The travel a step ago, if the wheel was on the ground then.
    last_travel: Option<f32>,
    /// The sideways force a step ago, along the body's right.
    side_force: f32,
}

impl Default for WheelState {
    fn default() -> Self {
        Self {
            fitted: true,
            spin: 0.0,
            angle: 0.0,
            steer: 0.0,
            travel: 0.0,
            sink: 0.0,
            grip: 1.0,
            grounded: false,
            load: 0.0,
            slip_ratio: 0.0,
            slip_angle: 0.0,
            locked: false,
            centre: Vec3::ZERO,
            point: Vec3::ZERO,
            normal: Vec3::Y,
            force: Vec3::ZERO,
            surface: None,
            wetness: 0.0,
            under_ground: 0.0,
            anchor: None,
            stood: None,
            last_travel: None,
            side_force: 0.0,
        }
    }
}

/// A vehicle's wheels and what the body is doing, as of the last step.
#[derive(Component, Clone, Debug)]
pub struct RunningGear {
    /// The steering, -1 (right lock) to 1 (left): it follows the
    /// controls at the steering's rate.
    pub steer: f32,
    /// One for each of the definition's wheels.
    pub wheels: Vec<WheelState>,
    /// Forward speed, m/s.
    pub speed: f32,
    /// Acceleration in g: x to the right, y up, z back.
    pub accel_g: Vec3,
    /// Radians: roll positive with the right side down, pitch positive
    /// nose up.
    pub roll: f32,
    pub pitch: f32,
    /// The cast shapes: the tyre and the bare drum.
    tyre: Collider,
    drum: Collider,
    last_velocity: Vec3,
    /// How long the jack was when it was put under, metres.
    jack_rest: Option<f32>,
    /// The controls the body last moved under: a change wakes it.
    woke_with: VehicleControls,
}

impl RunningGear {
    pub fn new(def: &VehicleDef) -> Self {
        let drum = def
            .chassis
            .as_ref()
            .map_or(def.wheels.radius, |chassis| chassis.tyres.drum_radius);
        Self {
            steer: 0.0,
            wheels: vec![WheelState::default(); def.wheels.nodes.len()],
            speed: 0.0,
            accel_g: Vec3::ZERO,
            roll: 0.0,
            pitch: 0.0,
            tyre: Collider::cylinder(def.wheels.radius, def.wheels.width),
            drum: Collider::cylinder(drum, def.wheels.width),
            last_velocity: Vec3::ZERO,
            jack_rest: None,
            woke_with: VehicleControls::default(),
        }
    }
}

/// What the vehicle step cost, summed since it was last cleared.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct StepCost {
    pub time: Duration,
    /// Vehicles stepped.
    pub vehicles: u32,
    /// Runs of the system.
    pub steps: u32,
}

/// The mass each wheel carries at rest on level ground, kilograms: the
/// split nearest to equal that balances the centre of mass.
pub fn wheel_shares(def: &VehicleDef) -> Vec<f32> {
    // The two axles of a bogie stand on one pivot between them: each
    // side's two wheels carry the same, as if both were at the pivot.
    let mut centres = def.rig.wheel_centres.clone();
    if let Some(chassis) = &def.chassis
        && let Some(bogie) = &chassis.bogie
    {
        let (ahead, behind) = (&chassis.axles[bogie.axles.0], &chassis.axles[bogie.axles.1]);
        for [one, other] in [[ahead.left, behind.left], [ahead.right, behind.right]] {
            let pivot = 0.5 * (centres[one].z + centres[other].z);
            centres[one].z = pivot;
            centres[other].z = pivot;
        }
    }
    let centres = &centres;
    let com = def.centre_of_mass();
    let count = centres.len() as f32;
    // Loads a + b x + c z with the three balances (sum, moment about Z,
    // moment about X) as equations for a, b, c.
    let (mut sx, mut sz, mut sxx, mut sxz, mut szz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for centre in centres {
        sx += centre.x;
        sz += centre.z;
        sxx += centre.x * centre.x;
        sxz += centre.x * centre.z;
        szz += centre.z * centre.z;
    }
    let balance = Mat3::from_cols(
        Vec3::new(count, sx, sz),
        Vec3::new(sx, sxx, sxz),
        Vec3::new(sz, sxz, szz),
    );
    if balance.determinant().abs() < 1e-6 {
        return vec![def.mass_kg / count; centres.len()];
    }
    let abc = balance.inverse() * (def.mass_kg * Vec3::new(1.0, com.x, com.z));
    centres
        .iter()
        .map(|centre| (abc.x + abc.y * centre.x + abc.z * centre.z).max(0.0))
        .collect()
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<StepCost>()
        .add_systems(FixedUpdate, wake_on_controls)
        // Inside the physics step, before anything of Avian's: the forces
        // are those of the positions the step starts from.
        .add_systems(
            PhysicsSchedule,
            step::step.before(PhysicsStepSystems::First),
        )
        .add_systems(Update, pose_running_gear.before(super::lod::LevelSystems));
}

/// A sleeping vehicle wakes when its controls change or ask it to move.
fn wake_on_controls(
    mut commands: Commands,
    mut vehicles: Query<(Entity, &VehicleControls, &mut RunningGear), With<Sleeping>>,
) {
    for (entity, controls, mut gear) in &mut vehicles {
        if *controls != gear.woke_with || controls.throttle != 0.0 || controls.starter {
            gear.woke_with = *controls;
            commands.queue(WakeBody(entity));
        }
    }
}

/// Shows the running gear: steered hubs, spun wheels, axles risen and
/// tilted with their wheels, and the steering wheel turned.
fn pose_running_gear(
    defs: Res<Definitions>,
    fixed: Res<Time<Fixed>>,
    mut vehicles: Query<(&Vehicle, &RunningGear, &mut VehiclePose, Has<Sleeping>)>,
) {
    for (vehicle, gear, mut pose, asleep) in &mut vehicles {
        let def = defs.get(vehicle.def);
        let Some(chassis) = &def.chassis else {
            continue;
        };
        let mut next = pose.clone();
        // The wheels turn on between physics steps.
        let ahead = if asleep {
            0.0
        } else {
            fixed.overstep().as_secs_f32()
        };
        for (at, wheel) in gear.wheels.iter().enumerate() {
            next.steer[at] = wheel.steer.to_degrees();
            next.spin[at] = (wheel.angle + wheel.spin * ahead).rem_euclid(std::f32::consts::TAU);
            next.lift[at] = wheel.travel;
        }
        for (at, axle) in chassis.axles.iter().enumerate() {
            let (left, right) = (&gear.wheels[axle.left], &gear.wheels[axle.right]);
            let track = def.rig.wheel_centres[axle.right].x - def.rig.wheel_centres[axle.left].x;
            next.axles[at] = AxlePose {
                lift: 0.5 * (left.travel + right.travel),
                roll: ((right.travel - left.travel) / track).atan(),
            };
        }
        if let Some(part) = def.rig.steering_wheel {
            next.set_part(def, part, gear.steer * 180.0 * chassis.steering.wheel_turns);
        }
        // The balance beams: each tilts as its side's two wheels stand
        // apart. Turned about its own X, a beam's rear end goes down.
        if let Some(bogie) = &chassis.bogie {
            let (ahead, behind) = (&chassis.axles[bogie.axles.0], &chassis.axles[bogie.axles.1]);
            let sides = [
                (&bogie.beams.0, ahead.left, behind.left),
                (&bogie.beams.1, ahead.right, behind.right),
            ];
            for (beam, front, rear) in sides {
                let apart = gear.wheels[front].travel - gear.wheels[rear].travel;
                let tilt = (0.5 * apart / bogie.arm).clamp(-1.0, 1.0).asin();
                if let Some(part) = def.parts.iter().position(|part| &part.node == beam) {
                    next.set_part(def, part, tilt.to_degrees());
                }
            }
        }
        if *pose != next {
            *pose = next;
        }
    }
}
