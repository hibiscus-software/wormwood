/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Handling (handoff V6b): how easily the jeep spins. Headless, with the
//! real UAZ-469 data and one 80 kg driver, on a flat plain of one surface.
//! What a player does goes through the keys (`controls::drive`); what
//! needs a steady state first (a circle at a share of the limit) is set
//! up by a scripted driver who then lets the jeep answer one change.
//!
//! `cargo test --release vehicle::tests::handling::measure -- --ignored
//! --nocapture` prints the whole table of
//! `docs/decisions/0044-handling.md`. With `WORMWOOD_HANDLING_LOG` set to
//! a folder, every run also writes its telemetry there as CSV: for the
//! body speed, yaw rate, side-slip and lateral g, and for each wheel
//! load, slip angle, slip ratio, side and forward force.

use std::{fmt::Write as _, time::Duration};

use avian3d::prelude::*;
use bevy::{mesh::MeshPlugin, prelude::*, time::TimeUpdateStrategy};

mod cargo;
mod trucks;

use super::course::{SOAKED, jeep};
use crate::{
    core::Settings,
    input::Actions,
    physics::{FIXED_HZ, GRAVITY, GameLayer},
    vehicle::{
        AutoClutch, Cab, Definitions, Drivetrain, EngineState, Occupants, RunningGear,
        VehicleControls, body,
        controls::{self, AtTheWheel, hands},
        debug::checks,
        definition::{chassis::Chassis, parts::Role, powertrain::Gear},
        dynamics::{self, steering},
        powertrain,
    },
    world::terrain::{Surface, SurfaceTag},
};

/// The plain is a square of this side, metres. The jeep starts 150 m
/// from its near edge, facing the far one.
const PLAIN: f32 = 1000.0;
const DT: f32 = 1.0 / FIXED_HZ as f32;
const KMH: f32 = 1.0 / 3.6;
/// Side-slip beyond this is a spin, degrees.
const SPIN: f32 = 45.0;
/// Turning slower than this (rad/s) and slipping less than this
/// (degrees), the jeep has settled.
const SETTLED_YAW: f32 = 0.05;
const SETTLED_SLIP: f32 = 2.0;

/// What the plain is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plain {
    pub name: &'static str,
    pub surface: Surface,
    pub soaked: bool,
}

pub(super) const TARMAC: Plain = Plain {
    name: "tarmac",
    surface: Surface::Tarmac,
    soaked: false,
};
pub(super) const GRAVEL: Plain = Plain {
    name: "gravel",
    surface: Surface::Gravel,
    soaked: false,
};
pub(super) const GRASS: Plain = Plain {
    name: "dry grass",
    surface: Surface::Grass,
    soaked: false,
};
pub(super) const WET_GRASS: Plain = Plain {
    name: "wet grass",
    surface: Surface::Grass,
    soaked: true,
};
pub(super) const MUD: Plain = Plain {
    name: "mud",
    surface: Surface::Mud,
    soaked: false,
};

/// One wheel in one step.
#[derive(Clone, Copy, Debug, Default)]
struct WheelSample {
    load: f32,
    /// Radians.
    slip_angle: f32,
    slip_ratio: f32,
    /// On the body, to its right and forward, newtons.
    side: f32,
    push: f32,
}

/// The jeep in one step.
#[derive(Clone, Copy, Debug, Default)]
struct Sample {
    time: f32,
    /// Forward, m/s.
    speed: f32,
    /// rad/s, to the left.
    yaw_rate: f32,
    /// The angle between where it points and where it goes, radians.
    slip: f32,
    /// To the right, g.
    side_g: f32,
    /// Where it is on the plain, and its heading to the left of -Z.
    at: Vec2,
    heading: f32,
    /// The steering, 1 full left.
    steer: f32,
    /// The pedals, the gear that is in (0 neutral, -1 reverse) and the
    /// engine's speed.
    throttle: f32,
    brake: f32,
    gear: i32,
    rpm: f32,
    /// Radians, the right side down.
    roll: f32,
    wheels: [WheelSample; 4],
}

impl Sample {
    fn slip_deg(&self) -> f32 {
        self.slip.to_degrees()
    }
}

thread_local! {
    /// How the next rig's plain is tilted, degrees up towards -Z, and
    /// whether its gearbox is the automatic one.
    static SLOPE: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    static MANUAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The next rigs' tyres: each wheel's condition, flat below nothing.
    static TYRES: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new([1.0; 4]) };
    /// Where the next rig's plain and jeep stand, world XZ (handoff M5:
    /// far from the origin). [`Sample::at`] is still from the plain's own
    /// start.
    static FAR: std::cell::Cell<Vec2> = const { std::cell::Cell::new(Vec2::ZERO) };
}

/// What the scripted driver holds.
#[derive(Clone, Copy, Debug, Default)]
struct Script {
    throttle: f32,
    brake: f32,
    steer: f32,
    gear: Gear,
}

struct Rig {
    app: App,
    jeep: Entity,
    plain: Plain,
    time: f32,
    log: Vec<Sample>,
    chassis: Chassis,
    wheelbase: f32,
    track: f32,
    /// The curvature at full lock, 1/m.
    tightest: f32,
    front: [usize; 2],
    rear: [usize; 2],
    /// The gear the scripted driver holds, and the share of the
    /// throttle he keeps on while wheels spin.
    lever: Gear,
    eased: f32,
}

impl Rig {
    /// A jeep at the middle of a plain, facing -Z, its engine running,
    /// in neutral, the driver aboard; the automatic gearbox on. `help`:
    /// the steering help setting.
    fn new(plain: Plain, four: bool, help: bool) -> Self {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            MeshPlugin,
            bevy::world_serialization::WorldSerializationPlugin,
            PhysicsPlugins::default(),
        ))
        .insert_resource(Gravity(Vec3::NEG_Y * GRAVITY))
        .insert_resource(Time::<Fixed>::from_hz(FIXED_HZ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / FIXED_HZ,
        )))
        .insert_resource(Definitions::load());
        if plain.soaked {
            app.insert_resource(SOAKED);
        }
        body::build(&mut app);
        dynamics::build(&mut app);
        powertrain::build(&mut app);
        crate::vehicle::wear::build(&mut app);
        crate::vehicle::parts::build(&mut app);
        crate::vehicle::access::build(&mut app);
        checks::build(&mut app);
        let far = Vec3::new(FAR.get().x, 0.0, FAR.get().y);
        app.world_mut().spawn((
            RigidBody::Static,
            // No bigger: on a slab of several kilometres the wheels'
            // casts are centimetres out from step to step, and the loads
            // jump between nothing and three times their rest.
            Collider::cuboid(PLAIN, 1.0, PLAIN),
            GameLayer::terrain(),
            SurfaceTag(plain.surface),
            {
                let tilt = Quat::from_rotation_x(SLOPE.get().to_radians());
                Transform::from_translation(far + tilt * Vec3::new(0.0, -0.5, 150.0 - 0.5 * PLAIN))
                    .with_rotation(tilt)
            },
        ));
        app.finish();
        app.cleanup();
        // The first update only initialises time.
        app.update();
        controls::build_keys(&mut app);
        let mut settings = Settings::default();
        settings.controls.automatic_gearbox = !MANUAL.get();
        settings.controls.automatic_clutch_always = true;
        settings.controls.steering_help = help;
        app.insert_resource(settings)
            .insert_resource(Actions::default());
        // Standing on the plain as it lies.
        let jeep = jeep(
            &mut app,
            Transform::from_translation(far)
                .with_rotation(Quat::from_rotation_x(SLOPE.get().to_radians())),
        );
        app.update();
        let world = app.world_mut();
        let def = {
            let defs = world.resource::<Definitions>();
            defs.get(defs.find(super::course::VEHICLE.get()).unwrap())
                .clone()
        };
        let chassis = def.chassis.clone().unwrap();
        let driver = world.spawn_empty().id();
        let seat = def.seat("driver").unwrap();
        assert!(
            world
                .get_mut::<Occupants>(jeep)
                .unwrap()
                .take(seat, driver, 80.0)
        );
        world.entity_mut(jeep).insert((
            Drivetrain::running(&chassis, def.wheels.nodes.len()),
            Cab::default(),
            VehicleControls {
                ignition: true,
                front_drive: four,
                ..default()
            },
        ));
        world.resource_mut::<AtTheWheel>().debug = Some(jeep);
        if let Some(fittings) = &def.fittings {
            let mut parts = world.get_mut::<crate::vehicle::Parts>(jeep).unwrap();
            for (wheel, tyre) in TYRES.get().into_iter().enumerate() {
                let slot = fittings.role(Role::Wheel(wheel)).unwrap();
                let fit = parts.slots[slot].as_mut().unwrap();
                if tyre < 0.0 {
                    fit.puncture = Some(0.0);
                } else if tyre < 1.0 {
                    fit.condition = 100.0 * tyre;
                }
            }
        }
        let centres = &def.rig.wheel_centres;
        let (front, rear) = (&chassis.axles[0], &chassis.axles[1]);
        let wheelbase = (centres[rear.left].z - centres[front.left].z).abs();
        let track = (centres[front.right].x - centres[front.left].x).abs();
        let tightest = steering::curvature(&chassis.steering, 1.0, wheelbase, track);
        let (front, rear) = ([front.left, front.right], [rear.left, rear.right]);
        let mut rig = Self {
            app,
            jeep,
            plain,
            time: 0.0,
            log: Vec::new(),
            chassis,
            wheelbase,
            track,
            tightest,
            front,
            rear,
            lever: Gear::Neutral,
            eased: 1.0,
        };
        // Onto its springs (held on the brake on a hill).
        for _ in 0..60 {
            rig.keys(false, SLOPE.get() != 0.0, 0.0);
        }
        rig
    }

    fn sample(&self) -> Sample {
        let world = self.app.world();
        let place = world.get::<Transform>(self.jeep).unwrap();
        let velocity = world.get::<LinearVelocity>(self.jeep).unwrap().0;
        let turning = world.get::<AngularVelocity>(self.jeep).unwrap().0;
        let gear = world.get::<RunningGear>(self.jeep).unwrap();
        let controls = world.get::<VehicleControls>(self.jeep).unwrap();
        let state = world.get::<EngineState>(self.jeep).unwrap();
        let (right, forward) = (*place.right(), *place.forward());
        let (ahead, aside) = (velocity.dot(forward), velocity.dot(right));
        let mut wheels = [WheelSample::default(); 4];
        for (sample, wheel) in wheels.iter_mut().zip(&gear.wheels) {
            *sample = WheelSample {
                load: wheel.load,
                slip_angle: wheel.slip_angle,
                slip_ratio: wheel.slip_ratio,
                side: wheel.force.dot(right),
                push: wheel.force.dot(forward),
            };
        }
        Sample {
            time: self.time,
            speed: ahead,
            yaw_rate: turning.y,
            // Nothing to say of it at a crawl.
            slip: if velocity.length() > 2.0 {
                aside.atan2(ahead)
            } else {
                0.0
            },
            side_g: gear.accel_g.x,
            at: place.translation.xz() - FAR.get(),
            heading: (-forward.x).atan2(-forward.z),
            steer: gear.steer,
            throttle: controls.throttle,
            brake: controls.brake,
            gear: state.gear.number(),
            rpm: state.rpm,
            roll: gear.roll,
            wheels,
        }
    }

    fn step(&mut self) -> Sample {
        self.time += DT;
        self.app.update();
        let sample = self.sample();
        self.log.push(sample);
        sample
    }

    fn last(&self) -> Sample {
        self.log.last().copied().unwrap_or_default()
    }

    /// One step with these keys held: `steer` 1 left, -1 right, 0 none.
    fn keys(&mut self, throttle: bool, brake: bool, steer: f32) -> Sample {
        let world = self.app.world_mut();
        world.resource_mut::<AtTheWheel>().scripted = false;
        let mut actions = world.resource_mut::<Actions>();
        actions.vehicle.throttle = throttle;
        actions.vehicle.brake = brake;
        actions.vehicle.steer = steer;
        self.step()
    }

    /// One step with the scripted driver holding the controls.
    fn script(&mut self, held: Script) -> Sample {
        let world = self.app.world_mut();
        world.resource_mut::<AtTheWheel>().scripted = true;
        let mut controls = world.get_mut::<VehicleControls>(self.jeep).unwrap();
        controls.throttle = held.throttle;
        controls.brake = held.brake;
        controls.steer = held.steer;
        controls.clutch = 0.0;
        controls.gear = held.gear;
        world.get_mut::<AutoClutch>(self.jeep).unwrap().0 = true;
        self.step()
    }

    /// The throttle key as a player holds a speed with it: down below
    /// the speed, up above it.
    fn feather(&self, kmh: f32) -> bool {
        self.last().speed < kmh * KMH
    }

    /// Whether the handbrake's key goes down in the next step.
    fn pull_handbrake(&mut self, pressed: bool) {
        let world = self.app.world_mut();
        world.resource_mut::<Actions>().vehicle.handbrake = pressed;
    }

    /// Moves the front axle's lever.
    fn front_axle(&mut self, engaged: bool) {
        let world = self.app.world_mut();
        world
            .get_mut::<VehicleControls>(self.jeep)
            .unwrap()
            .front_drive = engaged;
    }

    /// By the keys, straight, up to `kmh` and two seconds at it. Where
    /// the rear wheels alone do not get it there in a quarter of a
    /// minute (mud), the front axle is engaged for the run-up and let go
    /// again.
    fn cruise(&mut self, kmh: f32) {
        let four = self
            .app
            .world()
            .get::<VehicleControls>(self.jeep)
            .unwrap()
            .front_drive;
        let began = self.time;
        for _ in 0..(120.0 / DT) as usize {
            if self.last().speed >= kmh * KMH {
                break;
            }
            if self.time - began > 15.0 {
                self.front_axle(true);
            }
            self.keys(true, false, 0.0);
            assert!(
                self.last().at.y > 300.0 - PLAIN,
                "{}: the plain ran out at {:.0} km/h",
                self.plain.name,
                self.last().speed / KMH
            );
        }
        assert!(
            self.last().speed >= kmh * KMH - 0.2,
            "{}: only {:.0} km/h reached",
            self.plain.name,
            self.last().speed / KMH
        );
        self.front_axle(four);
        for _ in 0..(2.0 / DT) as usize {
            self.keys(self.feather(kmh), false, 0.0);
        }
    }

    /// The steering for a path of this curvature, to the left.
    fn steer_for(&self, curvature: f32) -> f32 {
        (curvature / self.tightest).clamp(-1.0, 1.0)
    }

    /// The gear the scripted driver has in at this speed: up through
    /// the gears where the automatic gearbox goes, down well below
    /// that, and first again only at a crawl.
    fn gear_for(&mut self, speed: f32) -> Gear {
        let kmh = speed / KMH;
        self.lever = match self.lever {
            Gear::First if kmh > 22.0 => Gear::Second,
            Gear::Second if kmh > 36.0 => Gear::Third,
            Gear::Third if kmh > 62.0 => Gear::Fourth,
            Gear::Fourth if kmh < 48.0 => Gear::Third,
            Gear::Third if kmh < 26.0 => Gear::Second,
            Gear::Second if kmh < 4.0 => Gear::First,
            Gear::Neutral | Gear::Reverse => Gear::First,
            held => held,
        };
        self.lever
    }

    /// How far it is from the middle of the circle of `radius` it set out
    /// on: to its left, through where it began.
    fn from_centre(&self, radius: f32) -> f32 {
        (self.last().at - Vec2::new(-radius, 0.0)).length()
    }

    /// One step of the scripted driver on that circle, at `target` m/s,
    /// in `gear` or the one that fits the speed.
    fn round(&mut self, radius: f32, target: f32, gear: Option<Gear>) -> Sample {
        let world = self.app.world();
        let place = world.get::<Transform>(self.jeep).unwrap();
        let velocity = world.get::<LinearVelocity>(self.jeep).unwrap().0;
        let forward = *place.forward();
        let from_centre = (place.translation - Vec3::new(-radius, 0.0, 0.0)).with_y(0.0);
        let wide = from_centre.length() - radius;
        let tangent = Vec3::Y.cross(from_centre).normalize_or_zero();
        let going = velocity.with_y(0.0).normalize_or(forward);
        let off_heading = going.cross(tangent).y;
        let speed = velocity.dot(forward);
        let short = target - speed;
        let steer = self.steer_for(1.0 / radius + 0.04 * wide + 0.5 * off_heading);
        let fits = self.gear_for(speed);
        // A driver eases off when the wheels spin.
        let spinning = self
            .last()
            .wheels
            .iter()
            .fold(0.0f32, |most, wheel| most.max(wheel.slip_ratio));
        let eased = (1.0 - 4.0 * (spinning - 0.16)).clamp(0.4, 1.0);
        self.eased += (eased - self.eased) * (DT / 0.25);
        self.script(Script {
            throttle: (0.15 + 3.0 * short).clamp(0.0, 1.0) * self.eased,
            brake: 0.0,
            steer,
            gear: gear.unwrap_or(fits),
        })
    }

    /// The slip angle at which an axle's tyres are at their peak on this
    /// plain, radians.
    fn peak_slip(&self, rear: bool) -> f32 {
        let ground = self.chassis.tyres.grip(self.plain.surface);
        let lat = self.chassis.axles[usize::from(rear)].grip(ground).lat;
        (lat.peak / lat.stiffness).atan()
    }

    /// The mean slip angle of an axle's two wheels, radians, without its
    /// sign.
    fn axle_slip(&self, sample: &Sample, rear: bool) -> f32 {
        let [left, right] = if rear { self.rear } else { self.front };
        (0.5 * (sample.wheels[left].slip_angle + sample.wheels[right].slip_angle)).abs()
    }

    /// Writes the telemetry out, if a folder is named for it.
    fn dump(&self, name: &str) {
        let Ok(folder) = std::env::var("WORMWOOD_HANDLING_LOG") else {
            return;
        };
        let mut text = String::from(
            "time,kmh,yaw_rate,side_slip_deg,side_g,x,z,heading_deg,steer,throttle,brake,gear,rpm",
        );
        for wheel in ["fl", "fr", "rl", "rr"] {
            let _ = write!(
                text,
                ",{wheel}_load,{wheel}_slip_angle_deg,{wheel}_slip_ratio,{wheel}_side,{wheel}_push"
            );
        }
        for sample in &self.log {
            let _ = write!(
                text,
                "\n{:.3},{:.2},{:.4},{:.2},{:.3},{:.2},{:.2},{:.2},{:.4},{:.2},{:.2},{},{:.0}",
                sample.time,
                sample.speed / KMH,
                sample.yaw_rate,
                sample.slip_deg(),
                sample.side_g,
                sample.at.x,
                sample.at.y,
                sample.heading.to_degrees(),
                sample.steer,
                sample.throttle,
                sample.brake,
                sample.gear,
                sample.rpm,
            );
            for wheel in &sample.wheels {
                let _ = write!(
                    text,
                    ",{:.0},{:.2},{:.3},{:.0},{:.0}",
                    wheel.load,
                    wheel.slip_angle.to_degrees(),
                    wheel.slip_ratio,
                    wheel.side,
                    wheel.push
                );
            }
        }
        let file = name.replace([' ', ',', '/'], "_");
        let path = std::path::Path::new(&folder).join(format!("{file}.csv"));
        std::fs::write(&path, text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    }
}

fn drive_name(four: bool) -> &'static str {
    if four { "4WD" } else { "2WD" }
}

/// What the jeep did after something was done to it.
#[derive(Clone, Debug, Default)]
pub(super) struct Outcome {
    /// deg/s.
    pub peak_yaw: f32,
    /// Degrees.
    pub peak_slip: f32,
    /// Seconds from the release to settled; `None` if it never was.
    pub settled: Option<f32>,
    /// Times the yaw swung over to the other side after the release.
    pub overshoots: u32,
    pub spun: bool,
    /// The most it leant, degrees.
    pub peak_roll: f32,
    /// Whatever else the test measured.
    pub more: String,
}

impl Outcome {
    /// From the samples since `from`, with the provocation over at
    /// `released`.
    fn of(log: &[Sample], from: f32, released: f32) -> Self {
        let mut outcome = Self::default();
        let (mut unsettled, mut side, mut swings) = (released, 0.0f32, 0u32);
        let end = log.last().map_or(released, |sample| sample.time);
        for sample in log.iter().filter(|sample| sample.time > from) {
            outcome.peak_yaw = outcome.peak_yaw.max(sample.yaw_rate.abs().to_degrees());
            outcome.peak_slip = outcome.peak_slip.max(sample.slip_deg().abs());
            outcome.peak_roll = outcome.peak_roll.max(sample.roll.abs().to_degrees());
            if sample.time <= released {
                continue;
            }
            let moving = sample.speed.abs() > 2.0;
            if moving
                && (sample.yaw_rate.abs() > SETTLED_YAW || sample.slip_deg().abs() > SETTLED_SLIP)
            {
                unsettled = sample.time;
            }
            if sample.yaw_rate.abs() > SETTLED_YAW {
                let now = sample.yaw_rate.signum();
                if side != 0.0 && now != side {
                    swings += 1;
                }
                side = now;
            }
        }
        outcome.spun = outcome.peak_slip > SPIN;
        outcome.settled = (end - unsettled > 0.5).then_some(unsettled - released);
        outcome.overshoots = swings;
        outcome
    }

    fn row(&self) -> String {
        let settled = match self.settled {
            Some(seconds) => format!("{seconds:.1} s"),
            None => "never".into(),
        };
        format!(
            "{:.0} deg/s | {:.1} deg | {settled} | {} | {} | {}",
            self.peak_yaw,
            self.peak_slip,
            self.overshoots,
            if self.spun { "SPUN" } else { "no" },
            self.more
        )
    }
}

/// The key flick: at `kmh` on the throttle key, a steering key held for
/// `seconds` and let go, the throttle key still holding the speed.
pub(super) fn flick(plain: Plain, kmh: f32, seconds: f32, four: bool, help: bool) -> Outcome {
    let mut rig = Rig::new(plain, four, help);
    rig.cruise(kmh);
    let from = rig.time;
    for _ in 0..(seconds / DT).round() as usize {
        rig.keys(rig.feather(kmh), false, 1.0);
    }
    let released = rig.time;
    for _ in 0..(8.0 / DT) as usize {
        rig.keys(rig.feather(kmh), false, 0.0);
    }
    rig.dump(&format!(
        "flick {} {kmh:.0} {seconds:.1}s {}{}",
        plain.name,
        drive_name(four),
        if help { " help" } else { "" }
    ));
    let mut outcome = Outcome::of(&rig.log, from, released);
    outcome.more = format!("ends at {:.0} km/h", rig.last().speed / KMH);
    outcome
}

/// The key turn, which is what a player does most: at `kmh`, the
/// throttle key down and a steering key held for `seconds`, then the
/// steering key let go with the throttle still down.
pub(super) fn key_turn(plain: Plain, kmh: f32, seconds: f32, four: bool, help: bool) -> Outcome {
    let mut rig = Rig::new(plain, four, help);
    rig.cruise(kmh);
    let from = rig.time;
    let mut inner_slip = 0.0f32;
    for _ in 0..(seconds / DT).round() as usize {
        let sample = rig.keys(true, false, 1.0);
        inner_slip = inner_slip.max(sample.wheels[rig.rear[0]].slip_ratio);
    }
    let released = rig.time;
    for _ in 0..(6.0 / DT) as usize {
        rig.keys(true, false, 0.0);
    }
    rig.dump(&format!(
        "key turn {} {kmh:.0} {}{}",
        plain.name,
        drive_name(four),
        if help { " help" } else { "" }
    ));
    let mut outcome = Outcome::of(&rig.log, from, released);
    outcome.more = format!(
        "inner rear slip {inner_slip:.2}; ends at {:.0} km/h",
        rig.last().speed / KMH
    );
    outcome
}

/// The abuse: at `kmh` a steering key and the handbrake held for
/// `seconds` with the throttle key up, then every key let go but the
/// throttle's, which holds the speed.
pub(super) fn handbrake_turn(plain: Plain, kmh: f32, seconds: f32, help: bool) -> Outcome {
    let mut rig = Rig::new(plain, false, help);
    rig.cruise(kmh);
    let from = rig.time;
    // The handbrake's key moves its lever once for each press.
    for step in 0..(seconds / DT).round() as usize {
        rig.pull_handbrake(step == 0);
        rig.keys(false, false, 1.0);
    }
    rig.pull_handbrake(true);
    rig.keys(false, false, 0.0);
    rig.pull_handbrake(false);
    let released = rig.time;
    for _ in 0..(8.0 / DT) as usize {
        rig.keys(rig.feather(kmh), false, 0.0);
    }
    rig.dump(&format!(
        "handbrake turn {} {kmh:.0} {seconds:.1}s{}",
        plain.name,
        if help { " help" } else { "" }
    ));
    let mut outcome = Outcome::of(&rig.log, from, released);
    outcome.more = format!("ends at {:.0} km/h", rig.last().speed / KMH);
    outcome
}

/// More than the keys ever ask: at `kmh` the wheel thrown to full lock
/// and the throttle flat in second for `seconds`, then let go.
pub(super) fn full_lock(plain: Plain, kmh: f32, seconds: f32, gear: Gear) -> Outcome {
    let mut rig = Rig::new(plain, false, false);
    rig.cruise(kmh);
    let from = rig.time;
    for _ in 0..(seconds / DT).round() as usize {
        rig.script(Script {
            throttle: 1.0,
            brake: 0.0,
            steer: 1.0,
            gear,
        });
    }
    let released = rig.time;
    for _ in 0..(6.0 / DT) as usize {
        rig.keys(false, false, 0.0);
    }
    rig.dump(&format!("full lock {} {kmh:.0} {gear:?}", plain.name));
    let mut outcome = Outcome::of(&rig.log, from, released);
    outcome.more = format!("ends at {:.0} km/h", rig.last().speed / KMH);
    outcome
}

/// Braking in a turn by the keys: at `kmh` a steering key and the brake
/// key go down together and stay down until the jeep stands.
pub(super) fn key_brake_in_a_turn(plain: Plain, kmh: f32) -> Outcome {
    let mut rig = Rig::new(plain, false, false);
    rig.cruise(kmh);
    let from = rig.time;
    let mut turned = 0.0f32;
    for _ in 0..(8.0 / DT) as usize {
        if rig.last().speed < 1.0 {
            break;
        }
        let sample = rig.keys(false, true, 1.0);
        turned += sample.yaw_rate * DT;
    }
    rig.dump(&format!("key brake in a turn {} {kmh:.0}", plain.name));
    let mut outcome = Outcome::of(&rig.log, from, from);
    outcome.more = format!(
        "turned {:.0} deg; stopped in {:.1} s",
        turned.to_degrees(),
        rig.time - from
    );
    outcome
}

/// The steady circle.
#[derive(Clone, Debug, Default)]
pub(super) struct Circle {
    /// The most lateral g it held over half a second, and the speed then.
    pub limit_g: f32,
    pub at_kmh: f32,
    pub ended: &'static str,
    /// Lateral g, and the front and rear slip angles there, degrees.
    pub slips: Vec<(f32, f32, f32)>,
    /// How far each axle's tyres slip at the limit (while it holds
    /// more than 0.93 of the most it ever does), as multiples of the
    /// slip angle of their peak: front, rear. The end that lets go
    /// first is the one further past its peak.
    pub at_limit: (f32, f32),
}

impl Circle {
    pub fn first(&self) -> &'static str {
        if self.at_limit.0 > self.at_limit.1 {
            "front"
        } else {
            "rear"
        }
    }
}

impl Circle {
    fn row(&self) -> String {
        let mut slips = String::new();
        for (g, front, rear) in &self.slips {
            let _ = write!(slips, " {g:.1} g: {front:.1}/{rear:.1};");
        }
        format!(
            "{:.2} g at {:.0} km/h | {} | {} first: at the limit the front slips {:.2} and the rear {:.2} of their peak's angle | front/rear slip, deg:{slips}",
            self.limit_g,
            self.at_kmh,
            self.ended,
            self.first(),
            self.at_limit.0,
            self.at_limit.1
        )
    }
}

/// Round a circle of `radius`, a steady 0.5 km/h faster each second, until
/// it slides wide, spins or will go no faster.
pub(super) fn circle(plain: Plain, radius: f32, four: bool) -> Circle {
    const BINS: [f32; 6] = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7];
    let mut rig = Rig::new(plain, four, false);
    let began = rig.time;
    let mut result = Circle {
        ended: "still going after 240 s",
        ..default()
    };
    let mut held = 0.0f32;
    // Lateral g held, and each axle's slip as a share of its peak's.
    let mut shares: Vec<(f32, f32, f32)> = Vec::new();
    let mut sums = [(0.0f32, 0.0f32, 0u32); BINS.len()];
    for _ in 0..(240.0 / DT) as usize {
        let since = rig.time - began;
        let target = 4.0 + 0.14 * since;
        let sample = rig.round(radius, target, None);
        held += (sample.side_g.abs() - held) * (DT / 0.5);
        let (front, rear) = (rig.axle_slip(&sample, false), rig.axle_slip(&sample, true));
        if since > 3.0 {
            if held > result.limit_g {
                result.limit_g = held;
                result.at_kmh = sample.speed / KMH;
            }
            for (bin, sum) in BINS.iter().zip(&mut sums) {
                if (held - bin).abs() < 0.02 {
                    *sum = (sum.0 + front, sum.1 + rear, sum.2 + 1);
                }
            }
            shares.push((
                held,
                front / rig.peak_slip(false),
                rear / rig.peak_slip(true),
            ));
        }
        let wide = rig.from_centre(radius) - radius;
        if sample.slip_deg().abs() > SPIN {
            result.ended = "spun";
        } else if wide > 3.0 {
            result.ended = "pushed wide";
        } else if since > 20.0 && sample.speed < target - 3.0 {
            result.ended = "would go no faster";
        } else {
            continue;
        }
        break;
    }
    let near: Vec<&(f32, f32, f32)> = shares
        .iter()
        .filter(|(held, ..)| *held > 0.93 * result.limit_g)
        .collect();
    let count = near.len().max(1) as f32;
    result.at_limit = (
        near.iter().map(|share| share.1).sum::<f32>() / count,
        near.iter().map(|share| share.2).sum::<f32>() / count,
    );
    result.slips = BINS
        .iter()
        .zip(sums)
        .filter(|(_, sum)| sum.2 > 0)
        .map(|(bin, (front, rear, count))| {
            let mean = |sum: f32| (sum / count as f32).to_degrees();
            (*bin, mean(front), mean(rear))
        })
        .collect();
    rig.dump(&format!(
        "circle {} {radius:.0}m {}",
        plain.name,
        drive_name(four)
    ));
    result
}

/// What is done to a jeep going steadily round a circle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Provoke {
    /// The throttle is let go.
    LiftOff,
    /// The throttle goes to the floor.
    PowerOn,
}

/// Round a circle of `radius` at `share` of the `limit_g` it has there,
/// in `gear` if one is named; then the provocation, with the wheel held
/// where it was.
pub(super) fn on_the_circle(
    plain: Plain,
    (radius, limit_g, share): (f32, f32, f32),
    provoke: Provoke,
    four: bool,
    gear: Option<Gear>,
) -> Outcome {
    let mut rig = Rig::new(plain, four, false);
    let speed = (share * limit_g * GRAVITY * radius).sqrt();
    let began = rig.time;
    let steady = (speed - 4.0).max(0.0) / 0.5 + 8.0;
    while rig.time - began < steady {
        let target = (4.0 + 0.5 * (rig.time - began)).min(speed);
        rig.round(radius, target, gear);
    }
    let lately = &rig.log[rig.log.len() - 30..];
    let steer = lately.iter().map(|sample| sample.steer).sum::<f32>() / 30.0;
    let held_g = lately.iter().map(|sample| sample.side_g.abs()).sum::<f32>() / 30.0;
    let gear = gear.unwrap_or(rig.lever);
    let from = rig.time;
    let (mut inside, mut outside, mut inner_slip) = (0.0f32, 0.0f32, 0.0f32);
    for _ in 0..(5.0 / DT) as usize {
        let sample = rig.script(Script {
            throttle: if provoke == Provoke::PowerOn {
                1.0
            } else {
                0.0
            },
            brake: 0.0,
            steer,
            gear,
        });
        let wide = rig.from_centre(radius) - radius;
        inside = inside.max(-wide);
        outside = outside.max(wide);
        // The circle is to the left: the left rear wheel is the inner.
        inner_slip = inner_slip.max(sample.wheels[rig.rear[0]].slip_ratio);
    }
    rig.dump(&format!(
        "{provoke:?} {} {radius:.0}m {}",
        plain.name,
        drive_name(four)
    ));
    let mut outcome = Outcome::of(&rig.log, from, from);
    outcome.more = format!(
        "from {held_g:.2} g at {:.0} km/h in {}; {inside:.1} m inside, {outside:.1} m outside; inner rear slip {inner_slip:.2}",
        speed / KMH,
        gear.name()
    );
    outcome
}

/// Braking in a turn: at `kmh`, half of the lock a steering key asks for
/// held for two seconds, then the brake pedal to the floor with the wheel
/// held.
pub(super) fn brake_in_a_turn(plain: Plain, kmh: f32) -> Outcome {
    let mut rig = Rig::new(plain, false, false);
    rig.cruise(kmh);
    let limit = hands::steer_limit(
        &rig.chassis.steering,
        &rig.chassis.controls.steering,
        (kmh * KMH, rig.chassis.tyres.grip(plain.surface).lat.peak),
        rig.wheelbase,
        rig.track,
    );
    let steer = 0.5 * limit;
    for _ in 0..(2.0 / DT) as usize {
        let speed = rig.last().speed;
        let gear = rig.gear_for(speed);
        rig.script(Script {
            throttle: (0.15 + 3.0 * (kmh * KMH - speed)).clamp(0.0, 1.0),
            brake: 0.0,
            steer,
            gear,
        });
    }
    let lately = &rig.log[rig.log.len() - 30..];
    let curve = |sample: &Sample| sample.yaw_rate / sample.speed.max(1.0);
    let before = lately.iter().map(curve).sum::<f32>() / 30.0;
    let from = rig.time;
    let (mut tightest, mut loosest) = (before, before);
    for _ in 0..(6.0 / DT) as usize {
        let speed = rig.last().speed;
        if speed < 1.0 {
            break;
        }
        let gear = rig.gear_for(speed);
        let sample = rig.script(Script {
            throttle: 0.0,
            brake: 1.0,
            steer,
            gear,
        });
        if sample.speed > 5.0 && rig.time - from > 0.3 {
            tightest = tightest.max(curve(&sample));
            loosest = loosest.min(curve(&sample));
        }
    }
    rig.dump(&format!("brake in a turn {} {kmh:.0}", plain.name));
    let mut outcome = Outcome::of(&rig.log, from, from);
    outcome.more = format!(
        "line's curvature {:.0}% to {:.0}% of what it was; stopped in {:.1} s",
        100.0 * loosest / before,
        100.0 * tightest / before,
        rig.time - from
    );
    outcome
}

/// The lane change.
#[derive(Clone, Debug, Default)]
pub(super) struct Lane {
    pub outcome: Outcome,
    /// It ended in the new lane, settled, without a spin.
    pub completed: bool,
    /// How far past the new lane's line it went, metres.
    pub overshoot: f32,
}

/// A lane change by the keys at `kmh`: 3.5 m to the left over 25 m.
pub(super) fn lane_change(plain: Plain, kmh: f32) -> Lane {
    const ACROSS: f32 = 3.5;
    const ALONG: f32 = 25.0;
    // A key is pressed when the wheel is this far from where the driver
    // wants it, as a share of the lock.
    const BAND: f32 = 0.01;
    let mut rig = Rig::new(plain, false, false);
    rig.cruise(kmh);
    let start = rig.last();
    let from = rig.time;
    // The lane's line, to the left of where it began, `along` metres on.
    let line = |along: f32| {
        let t = (along / ALONG).clamp(0.0, 1.0);
        ACROSS * 0.5 * (1.0 - (std::f32::consts::PI * t).cos())
    };
    let (mut most, mut done) = (0.0f32, from);
    for _ in 0..(10.0 / DT) as usize {
        let now = rig.last();
        let (along, left) = (start.at.y - now.at.y, start.at.x - now.at.x);
        // The driver aims at the line a little ahead and steers the arc
        // that goes through it.
        let ahead = (0.8 * now.speed).max(6.0);
        let aim = line(along + ahead) - left;
        // The aim point in the jeep's own frame.
        let (sin, cos) = now.heading.sin_cos();
        let (to_left, to_front) = (aim * cos - ahead * sin, ahead * cos + aim * sin);
        let wanted =
            rig.steer_for(2.0 * to_left / (to_left * to_left + to_front * to_front).max(1.0));
        let off = wanted - now.steer;
        let key = if off > BAND {
            1.0
        } else if off < -BAND {
            -1.0
        } else {
            0.0
        };
        let sample = rig.keys(rig.feather(kmh), false, key);
        most = most.max(start.at.x - sample.at.x);
        if along < ALONG {
            done = rig.time;
        }
    }
    rig.dump(&format!("lane change {} {kmh:.0}", plain.name));
    let outcome = Outcome::of(&rig.log, from, done);
    let end = rig.last();
    let off_line = (start.at.x - end.at.x - ACROSS).abs();
    let mut lane = Lane {
        completed: !outcome.spun && outcome.settled.is_some() && off_line < 0.75,
        overshoot: (most - ACROSS).max(0.0),
        outcome,
    };
    lane.outcome.more = format!(
        "{}; {:.1} m past the line, ends {off_line:.1} m off it",
        if lane.completed {
            "completed"
        } else {
            "NOT completed"
        },
        lane.overshoot
    );
    lane
}

/// Every test of the handoff, as the rows of the decision record's
/// table. Slow: run it in a release build.
#[test]
#[ignore = "slow: prints the handling table"]
fn measure() {
    println!("\n| Steady circle | most held | ended | which end first | slip angles |");
    println!("| --- | --- | --- | --- | --- |");
    let mut limit = 0.77;
    for radius in [20.0, 40.0] {
        for four in [false, true] {
            let result = circle(TARMAC, radius, four);
            if radius == 20.0 && !four {
                limit = result.limit_g;
            }
            println!(
                "| {radius:.0} m, tarmac, {} | {} |",
                drive_name(four),
                result.row()
            );
        }
    }
    println!(
        "\n| Test | peak yaw | peak side-slip | settled | overshoots | spun | more |\n| --- | --- | --- | --- | --- | --- | --- |"
    );
    for seconds in [0.5, 1.0, 2.0] {
        let outcome = flick(TARMAC, 60.0, seconds, false, false);
        println!(
            "| Key flick, tarmac, 60 km/h, {seconds:.1} s | {} |",
            outcome.row()
        );
    }
    let lift = on_the_circle(TARMAC, (20.0, limit, 0.9), Provoke::LiftOff, false, None);
    println!("| Lift-off, 20 m, 90% | {} |", lift.row());
    for four in [false, true] {
        let power = on_the_circle(
            TARMAC,
            (20.0, limit, 0.7),
            Provoke::PowerOn,
            four,
            Some(Gear::Second),
        );
        println!(
            "| Power on, second, 20 m, 70%, {} | {} |",
            drive_name(four),
            power.row()
        );
    }
    println!(
        "| Brake in a turn, 60 km/h, pedal flat | {} |",
        brake_in_a_turn(TARMAC, 60.0).row()
    );
    println!(
        "| Brake in a turn, 60 km/h, by the keys | {} |",
        key_brake_in_a_turn(TARMAC, 60.0).row()
    );
    for kmh in [20.0, 30.0, 50.0] {
        for four in [false, true] {
            println!(
                "| Key turn, tarmac, {kmh:.0} km/h, 3 s, {} | {} |",
                drive_name(four),
                key_turn(TARMAC, kmh, 3.0, four, false).row()
            );
        }
    }
    for kmh in [50.0, 60.0, 70.0] {
        println!(
            "| Lane change, {kmh:.0} km/h | {} |",
            lane_change(TARMAC, kmh).outcome.row()
        );
    }
    for (plain, kmh, gear) in [
        (TARMAC, 60.0, Gear::Second),
        (GRAVEL, 50.0, Gear::Second),
        (WET_GRASS, 40.0, Gear::Second),
        (TARMAC, 15.0, Gear::First),
        (GRAVEL, 15.0, Gear::First),
        (GRASS, 15.0, Gear::First),
        (WET_GRASS, 15.0, Gear::First),
        (MUD, 15.0, Gear::First),
    ] {
        println!(
            "| Full lock and throttle, {}, {kmh:.0} km/h, {gear:?}, 5 s | {} |",
            plain.name,
            full_lock(plain, kmh, 5.0, gear).row()
        );
    }
    for (plain, kmh, seconds) in [
        (TARMAC, 60.0, 1.0),
        (TARMAC, 60.0, 2.0),
        (GRAVEL, 50.0, 1.0),
        (GRASS, 50.0, 1.0),
        (WET_GRASS, 40.0, 0.5),
        (WET_GRASS, 40.0, 1.0),
        (WET_GRASS, 40.0, 2.0),
        (GRAVEL, 50.0, 3.0),
        (GRASS, 50.0, 3.0),
        (WET_GRASS, 40.0, 3.0),
        (MUD, 35.0, 1.0),
    ] {
        for help in [false, true] {
            println!(
                "| Handbrake turn, {}, {kmh:.0} km/h, {seconds:.1} s{} | {} |",
                plain.name,
                if help { ", help on" } else { "" },
                handbrake_turn(plain, kmh, seconds, help).row()
            );
        }
    }
    for (plain, kmh) in [
        (GRAVEL, 50.0),
        (GRASS, 50.0),
        (WET_GRASS, 40.0),
        (MUD, 35.0),
    ] {
        let around = circle(plain, 20.0, false);
        println!(
            "| Circle, {}, 20 m, 2WD | {} | | | | | |",
            plain.name,
            around.row()
        );
        for help in [false, true] {
            let outcome = flick(plain, kmh, 1.0, false, help);
            println!(
                "| Key flick, {}, {kmh:.0} km/h, 1.0 s{} | {} |",
                plain.name,
                if help { ", help on" } else { "" },
                outcome.row()
            );
        }
        for (turn_kmh, four, help) in [
            (15.0, false, false),
            (30.0, false, false),
            (30.0, false, true),
            (30.0, true, false),
        ] {
            println!(
                "| Key turn, {}, {turn_kmh:.0} km/h, 3 s, {}{} | {} |",
                plain.name,
                drive_name(four),
                if help { ", help on" } else { "" },
                key_turn(plain, turn_kmh, 3.0, four, help).row()
            );
        }
        for four in [false, true] {
            let power = on_the_circle(
                plain,
                (20.0, around.limit_g, 0.7),
                Provoke::PowerOn,
                four,
                Some(Gear::Second),
            );
            println!(
                "| Power on, {}, second, 20 m, 70%, {} | {} |",
                plain.name,
                drive_name(four),
                power.row()
            );
        }
    }
}

// The targets of handoff V6b, with the steering help off except where a
// test says otherwise.

/// On dry tarmac the front lets go first on both circles, with the rear
/// wheels driving or all four, and the limit is a tall 4x4's.
#[test]
fn the_nose_pushes_wide_first_on_tarmac() {
    for radius in [20.0, 40.0] {
        for four in [false, true] {
            let result = circle(TARMAC, radius, four);
            let name = format!("{radius} m, {}: {}", drive_name(four), result.row());
            assert_eq!(result.first(), "front", "{name}");
            assert!((0.70..=0.80).contains(&result.limit_g), "{name}");
            assert_ne!(result.ended, "spun", "{name}");
        }
    }
}

/// A steering key held for a second at 60 km/h and let go: no spin,
/// straight again within 2.5 s, one swing back at most.
#[test]
fn a_key_flick_at_60_settles() {
    for seconds in [0.5, 1.0, 2.0] {
        let outcome = flick(TARMAC, 60.0, seconds, false, false);
        assert!(!outcome.spun, "{seconds} s: {}", outcome.row());
        assert!(
            outcome.settled.is_some_and(|after| after <= 2.5),
            "{seconds} s: {}",
            outcome.row()
        );
        assert!(outcome.overshoots <= 1, "{seconds} s: {}", outcome.row());
    }
}

/// Lifting off and braking in a turn do not spin it, and neither does
/// full throttle in second with the rear wheels driving or all four.
#[test]
fn lifting_braking_and_power_in_a_turn_do_not_spin_it() {
    let lift = on_the_circle(TARMAC, (20.0, 0.74, 0.9), Provoke::LiftOff, false, None);
    assert!(
        !lift.spun && lift.peak_slip < 10.0,
        "lift-off: {}",
        lift.row()
    );
    for four in [false, true] {
        let power = on_the_circle(
            TARMAC,
            (20.0, 0.74, 0.7),
            Provoke::PowerOn,
            four,
            Some(Gear::Second),
        );
        assert!(
            !power.spun && power.peak_slip < 10.0,
            "power on, {}: {}",
            drive_name(four),
            power.row()
        );
    }
    let pedal = brake_in_a_turn(TARMAC, 60.0);
    assert!(!pedal.spun, "pedal: {}", pedal.row());
    let keys = key_brake_in_a_turn(TARMAC, 60.0);
    assert!(!keys.spun, "keys: {}", keys.row());
}

/// A lane change by the keys at 60 km/h ends in the new lane.
#[test]
fn a_lane_change_at_60_is_clean() {
    let lane = lane_change(TARMAC, 60.0);
    assert!(lane.completed, "{}", lane.outcome.row());
    assert!(lane.outcome.overshoots <= 1, "{}", lane.outcome.row());
    assert!(lane.overshoot < 1.5, "{} m past the line", lane.overshoot);
}

/// On loose and wet ground a second on a steering key slides and comes
/// back, and turning on the throttle with the rear wheels driving no
/// longer loops it: what Cody's report was about.
#[test]
fn loose_ground_slides_and_recovers() {
    for (plain, kmh) in [(GRAVEL, 50.0), (GRASS, 50.0), (WET_GRASS, 40.0)] {
        let outcome = flick(plain, kmh, 1.0, false, false);
        assert!(
            !outcome.spun && outcome.settled.is_some(),
            "flick, {}: {}",
            plain.name,
            outcome.row()
        );
        for from in [15.0, 30.0] {
            let turn = key_turn(plain, from, 3.0, false, false);
            assert!(
                !turn.spun && turn.settled.is_some(),
                "key turn from {from} km/h, {}: {}",
                plain.name,
                turn.row()
            );
        }
    }
}

/// With the help on, a second on a steering key on wet grass and in mud
/// recovers.
#[test]
fn the_help_recovers_a_flick_on_wet_grass_and_mud() {
    for (plain, kmh) in [(WET_GRASS, 40.0), (MUD, 35.0)] {
        let outcome = flick(plain, kmh, 1.0, false, true);
        assert!(
            !outcome.spun && outcome.settled.is_some(),
            "{}: {}",
            plain.name,
            outcome.row()
        );
    }
}

/// Abuse still spins it: three seconds of handbrake and a steering key
/// on grass. On wet grass the help catches what the driver alone does
/// not.
#[test]
fn abuse_still_spins_it_and_the_help_catches_a_slide() {
    let dry = handbrake_turn(GRASS, 50.0, 3.0, false);
    assert!(dry.spun, "dry grass: {}", dry.row());
    let alone = handbrake_turn(WET_GRASS, 40.0, 3.0, false);
    let helped = handbrake_turn(WET_GRASS, 40.0, 3.0, true);
    assert!(alone.spun, "wet grass: {}", alone.row());
    assert!(
        !helped.spun && helped.settled.is_some(),
        "wet grass, help on: {}",
        helped.row()
    );
    // A second of it is a slide that comes back by itself.
    let short = handbrake_turn(WET_GRASS, 40.0, 1.0, false);
    assert!(!short.spun && short.peak_slip > 5.0, "{}", short.row());
}

/// A steering key held at speed gets nearly the 0.6 g it asks for (Cody,
/// after V6b: turning was too hard and too slow when going fast; it got
/// 0.39 g at 80 km/h and 0.35 at 90), the front tyres still short of
/// their peak, and a second of it at 90 km/h comes straight again.
/// The throttle key held for ten seconds from a standstill in first, up
/// a slope: the metres climbed.
fn climb(plain: Plain, slope: f32, four: bool) -> f32 {
    SLOPE.set(slope);
    MANUAL.set(true);
    let mut rig = Rig::new(plain, four, true);
    SLOPE.set(0.0);
    MANUAL.set(false);
    rig.app
        .world_mut()
        .get_mut::<VehicleControls>(rig.jeep)
        .unwrap()
        .gear = Gear::First;
    let from = rig.last();
    for _ in 0..(10.0 / DT) as usize {
        rig.keys(true, false, 0.0);
    }
    from.at.y - rig.last().at.y
}

/// Loose hills want the front axle (Cody, after V6b: "I can't seem to
/// drive up hills"). With the rear wheels driving alone a held throttle
/// key spins them away on a 10 degree slope of gravel or grass; with
/// the front axle in the same key climbs 15 degrees of either.
#[test]
fn loose_hills_want_the_front_axle() {
    for plain in [GRAVEL, GRASS, WET_GRASS] {
        for slope in [10.0, 15.0] {
            let (rear, four) = (climb(plain, slope, false), climb(plain, slope, true));
            println!(
                "{} at {slope:.0} deg, ten seconds of the key: rear drive {rear:.1} m, four-wheel drive {four:.1} m",
                plain.name
            );
            assert!(four > 20.0, "{} at {slope} deg: {four} m", plain.name);
            if slope > 10.0 {
                assert!(rear < 5.0, "{} at {slope} deg: {rear} m", plain.name);
            }
        }
    }
    let tarmac = climb(TARMAC, 15.0, false);
    assert!(
        tarmac > 25.0,
        "tarmac at 15 deg with the rear wheels: {tarmac} m"
    );
}

/// A rig on these tyres: each wheel's condition (front left, front
/// right, rear left, rear right), or flat below nothing.
fn on_tyres<T>(tyres: [f32; 4], run: impl FnOnce() -> T) -> T {
    TYRES.set(tyres);
    let found = run();
    TYRES.set([1.0; 4]);
    found
}

/// Forty km/h with one tyre flat: what it pulls by with the keys let go
/// (degrees of heading and metres aside after three seconds, to the
/// left positive), and a steering key then held for three seconds
/// towards the flat.
fn on_a_flat(plain: Plain, wheel: usize) -> (f32, f32, Outcome) {
    let mut tyres = [1.0; 4];
    tyres[wheel] = -1.0;
    on_tyres(tyres, || {
        let mut rig = Rig::new(plain, false, true);
        rig.cruise(40.0);
        let from = rig.last();
        for _ in 0..(3.0 / DT) as usize {
            rig.keys(rig.feather(40.0), false, 0.0);
        }
        let last = rig.last();
        let pull = (
            (last.heading - from.heading).to_degrees(),
            from.at.x - last.at.x,
        );
        (pull.0, pull.1, key_turn(plain, 40.0, 3.0, false, true))
    })
}

/// Handling on worn and flat tyres (handoff V7). Fresh tyres are the
/// seven tests above, unchanged.
#[test]
fn worn_and_flat_tyres_keep_it_in_hand() {
    // All four at 0.2: the nose still lets go first on the 40 m circle,
    // and the key turn at 30 km/h stays a small slide on loose ground.
    for (name, tyres) in [
        ("four tyres at 0.2", [0.2; 4]),
        ("rear tyres at 0.2", [1.0, 1.0, 0.2, 0.2]),
    ] {
        let all = tyres[0] < 1.0;
        let round = on_tyres(tyres, || circle(TARMAC, 40.0, false));
        println!(
            "{name}, 40 m circle on tarmac: {} first, {:.2} g, ended {}",
            round.first(),
            round.limit_g,
            round.ended
        );
        if all {
            assert_eq!(round.first(), "front", "{name}");
        }
        assert_ne!(round.ended, "spun", "{name}");
        for plain in [GRAVEL, GRASS, WET_GRASS] {
            let turn = on_tyres(tyres, || key_turn(plain, 30.0, 2.0, false, true));
            println!(
                "{name}, key turn at 30 km/h on {}: side-slip {:.1} deg, spun {}",
                plain.name, turn.peak_slip, turn.spun
            );
            assert!(!turn.spun, "{name} on {}", plain.name);
            if all {
                assert!(
                    turn.peak_slip < 10.0,
                    "{name} on {}: {}",
                    plain.name,
                    turn.row()
                );
            }
        }
    }
    // One flat at 40 km/h.
    for plain in [TARMAC, GRAVEL] {
        for (name, wheel) in [("front left", 0), ("rear left", 2)] {
            let (turned, aside, held) = on_a_flat(plain, wheel);
            println!(
                "{name} flat at 40 km/h on {}: pulls {turned:.1} deg and {aside:.1} m in 3 s; key held: side-slip {:.1} deg, spun {}",
                plain.name, held.peak_slip, held.spun
            );
            if plain.surface == TARMAC.surface {
                assert!(!held.spun, "{name} flat on tarmac: {}", held.row());
            }
        }
    }
}

/// A tyre bursts at 40 km/h, each wheel in turn: a second of nothing
/// done, then the brake key to a stop. It stays in its lane and
/// stops; and 500 m driven on a flat costs the tyre half of what it
/// had left (handoff V7).
#[test]
fn a_burst_at_40_is_brought_to_a_stop() {
    let tyre = |rig: &mut Rig, wheel: usize, flat: bool| {
        let def = crate::vehicle::tests::jeep_def();
        let slot = def
            .fittings
            .as_ref()
            .unwrap()
            .role(Role::Wheel(wheel))
            .unwrap();
        let mut parts = rig
            .app
            .world_mut()
            .get_mut::<crate::vehicle::Parts>(rig.jeep)
            .unwrap();
        let fit = parts.slots[slot].as_mut().unwrap();
        if flat {
            fit.puncture = Some(0.0);
        }
        fit.condition / 100.0
    };
    for (wheel, name) in ["front left", "front right", "rear left", "rear right"]
        .into_iter()
        .enumerate()
    {
        let mut rig = Rig::new(TARMAC, false, true);
        rig.cruise(40.0);
        tyre(&mut rig, wheel, true);
        let from = rig.last();
        let (mut swing, mut slip) = (0.0f32, 0.0f32);
        let mut steps = 0;
        while rig.last().speed > 0.3 && steps < 1200 {
            let sample = rig.keys(false, steps > 60, 0.0);
            swing = swing.max((sample.heading - from.heading).abs());
            slip = slip.max(sample.slip_deg().abs());
            steps += 1;
        }
        let last = rig.last();
        println!(
            "{name} bursts at 40 km/h on tarmac: stopped in {:.1} m and {:.1} s, {:.1} m aside, heading out by {:.1} deg at the most, side-slip {slip:.1} deg",
            from.at.y - last.at.y,
            steps as f32 * DT,
            from.at.x - last.at.x,
            swing.to_degrees(),
        );
        assert!(steps < 1200, "{name}: it stops");
        assert!((from.at.x - last.at.x).abs() < 1.5, "{name}: in its lane");
        assert!(swing.to_degrees() < 10.0 && slip < 10.0, "{name}");
    }
    // 500 m on a flat at 20 km/h.
    let mut rig = on_tyres([1.0, 1.0, -1.0, 1.0], || Rig::new(TARMAC, false, true));
    rig.cruise(20.0);
    let from = rig.last();
    while from.at.y - rig.last().at.y < 500.0 {
        rig.keys(rig.feather(20.0), false, 0.0);
    }
    let left = tyre(&mut rig, 2, false);
    println!("500 m on a flat rear tyre at 20 km/h: the tyre is at {left:.2}");
    assert!((0.45..=0.55).contains(&left), "{left}");
}

#[test]
fn a_held_key_turns_it_at_speed() {
    for kmh in [60.0, 80.0, 90.0] {
        let mut rig = Rig::new(TARMAC, false, false);
        rig.cruise(kmh);
        let from = rig.time;
        let mut log = Vec::new();
        for _ in 0..(2.0 / DT) as usize {
            log.push(rig.keys(rig.feather(kmh), false, 1.0));
        }
        let late: Vec<&Sample> = log.iter().filter(|s| s.time - from > 1.0).collect();
        let mean = |of: &dyn Fn(&Sample) -> f32| {
            late.iter().map(|s| of(s)).sum::<f32>() / late.len() as f32
        };
        let (side_g, yaw) = (
            mean(&|s| s.side_g.abs()),
            mean(&|s| s.yaw_rate.to_degrees()),
        );
        let last = rig.last();
        let front = rig.axle_slip(&last, false) / rig.peak_slip(false);
        println!(
            "{kmh:.0} km/h: lock {:.3}, {side_g:.2} g, {yaw:.1} deg/s, side-slip {:.1} deg, front at {front:.2} of its peak",
            last.steer,
            mean(&|s| s.slip_deg().abs()),
        );
        assert!((0.52..=0.62).contains(&side_g), "{kmh} km/h: {side_g} g");
        assert!(front < 0.85, "{kmh} km/h: front at {front} of its peak");
        assert!(log.iter().all(|s| s.slip_deg().abs() < 6.0), "{kmh} km/h");
    }
    let outcome = flick(TARMAC, 90.0, 1.0, false, false);
    assert!(!outcome.spun, "{}", outcome.row());
    assert!(
        outcome.settled.is_some_and(|after| after <= 2.5) && outcome.overshoots <= 1,
        "{}",
        outcome.row()
    );
}

/// What a jeep did standing and at a steady 60 km/h on tarmac.
#[derive(Debug)]
struct FarRun {
    /// The fastest it moved while standing on its springs, m/s.
    standing: f32,
    /// The spread of one wheel's load standing and at 60 km/h, as a share
    /// of the load (standard deviation over mean, the worst wheel).
    load_standing: f32,
    load_at_60: f32,
    /// The largest yaw rate at 60 km/h with the wheel straight, rad/s.
    yaw: f32,
    /// How far it drifted sideways in ten seconds at 60 km/h, metres.
    drift: f32,
}

fn far_run(offset: Vec2) -> FarRun {
    FAR.set(offset);
    let mut rig = Rig::new(TARMAC, false, true);
    FAR.set(Vec2::ZERO);
    let spread = |log: &[Sample]| {
        (0..4)
            .map(|wheel| {
                let loads = log
                    .iter()
                    .map(|sample| f64::from(sample.wheels[wheel].load));
                let mean = loads.clone().sum::<f64>() / log.len() as f64;
                let var = loads.map(|l| (l - mean).powi(2)).sum::<f64>() / log.len() as f64;
                (var.sqrt() / mean) as f32
            })
            .fold(0.0, f32::max)
    };
    for _ in 0..(2.0 / DT) as usize {
        rig.keys(false, false, 0.0);
    }
    let from = rig.log.len();
    let mut standing = 0.0f32;
    for _ in 0..(3.0 / DT) as usize {
        rig.keys(false, false, 0.0);
        let world = rig.app.world();
        standing = standing.max(world.get::<LinearVelocity>(rig.jeep).unwrap().length());
    }
    let load_standing = spread(&rig.log[from..]);
    rig.cruise(60.0);
    let from = rig.log.len();
    let x = rig.last().at.x;
    for _ in 0..(10.0 / DT) as usize {
        rig.keys(rig.feather(60.0), false, 0.0);
    }
    let run = &rig.log[from..];
    FarRun {
        standing,
        load_standing,
        load_at_60: spread(run),
        yaw: run.iter().map(|s| s.yaw_rate.abs()).fold(0.0, f32::max),
        drift: (rig.last().at.x - x).abs(),
    }
}

/// Handoff M5: the jeep 5 km and 32 km from the origin against the jeep
/// at it. Positions are 32-bit, so far out the wheels' casts land on a
/// coarser grid. Prints the figures of decision 0049
/// (`cargo test far_from_the_origin -- --nocapture`).
#[test]
fn far_from_the_origin_the_jeep_stands_and_drives() {
    let near = far_run(Vec2::ZERO);
    println!("offset 0: {near:?}");
    for metres in [5000.0, 32000.0] {
        let far = far_run(Vec2::splat(metres));
        println!("offset {metres}: {far:?}");
        if metres < 8000.0 {
            assert!(far.standing < near.standing + 0.02, "{far:?}");
            assert!(far.load_at_60 < near.load_at_60 + 0.05, "{far:?}");
            assert!(far.drift < near.drift + 0.5, "{far:?}");
        }
    }
}
