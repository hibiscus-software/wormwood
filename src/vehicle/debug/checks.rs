/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoff V2, each driven by a small script on the test
//! course (`super::course`): the vehicle is put at the check's station, a
//! driver works its controls each physics step, and what it did is
//! measured into the run's `values`. The same runs are filmed in the game
//! (the panel's "Run check" row, or the film command `check <name>`) and
//! measured headless (`vehicle::tests`), so a film and a number are of the
//! same thing.
//!
//! The driver only writes [`VehicleControls`]: it gets a vehicle up to
//! speed with the throttle and stops it with the brakes like anything
//! else that drives.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{physics::GRAVITY, world::terrain::Surface};

use super::{
    super::{Definitions, RunningGear, Vehicle, VehicleControls, VehicleDef, dynamics::steering},
    course::{self, COURSE_ORIGIN},
};

/// One of the handoff's checks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Check {
    /// Standing on the flat until it sleeps.
    Rest,
    /// Dropped from this many metres.
    Drop(f32),
    /// Coasting from 50 km/h on flat tarmac.
    RollDown,
    /// Full brakes from 60 km/h on a surface.
    Brake(Surface),
    /// A circle of 20 m radius, speeding up until it slides or tips.
    Circle,
    /// The slalom at this many km/h.
    Slalom(f32),
    /// A 0.15 m bump under the left wheels at 20 km/h.
    Bump,
    /// Up the 30 degree dirt hill.
    Climb,
    /// Down it.
    Descent,
    /// Along the 20 degree side slope.
    SideSlope,
    /// Parked on 25 degrees of tarmac on the handbrake, nose up the slope.
    Park,
    /// The same, nose down.
    ParkDown,
    /// Up a 0.15 m kerb at walking pace.
    Kerb,
}

impl Check {
    pub const ALL: [Check; 18] = [
        Check::Rest,
        Check::Drop(0.5),
        Check::Drop(1.5),
        Check::RollDown,
        Check::Brake(Surface::Tarmac),
        Check::Brake(Surface::Gravel),
        Check::Brake(Surface::Grass),
        Check::Brake(Surface::Mud),
        Check::Brake(Surface::Sand),
        Check::Circle,
        Check::Slalom(40.0),
        Check::Slalom(60.0),
        Check::Bump,
        Check::Climb,
        Check::Descent,
        Check::SideSlope,
        Check::Park,
        Check::Kerb,
    ];

    pub fn name(self) -> String {
        match self {
            Check::Rest => "rest".into(),
            Check::Drop(height) => format!("drop_{height}"),
            Check::RollDown => "roll_down".into(),
            Check::Brake(surface) => format!("brake_{}", surface.name()),
            Check::Circle => "circle".into(),
            Check::Slalom(speed) => format!("slalom_{speed}"),
            Check::Bump => "bump".into(),
            Check::Climb => "climb".into(),
            Check::Descent => "descent".into(),
            Check::SideSlope => "side_slope".into(),
            Check::Park => "park".into(),
            Check::ParkDown => "park_down".into(),
            Check::Kerb => "kerb".into(),
        }
    }

    pub fn parse(name: &str) -> Option<Check> {
        Self::ALL
            .into_iter()
            .chain([Check::ParkDown])
            .find(|check| check.name() == name)
    }

    /// Where the vehicle is put, in the course's frame.
    pub fn station(self) -> Transform {
        let park = |turn: Quat| {
            let slope = Quat::from_rotation_x(course::PARK_ANGLE.to_radians());
            let rise = 15.0 * course::PARK_ANGLE.to_radians().tan();
            Transform::from_xyz(course::PARK_LINE, rise, -15.0).with_rotation(slope * turn)
        };
        match self {
            Check::Rest => Transform::from_xyz(24.0, 0.0, 40.0),
            Check::Drop(height) => Transform::from_xyz(24.0, height, 40.0),
            Check::RollDown => Transform::from_xyz(-24.0, 0.0, 50.0),
            Check::Brake(Surface::Tarmac) => Transform::from_xyz(24.0, 0.0, 50.0),
            Check::Brake(surface) => {
                let lane = course::LANES.iter().find(|(lane, _)| *lane == surface);
                Transform::from_xyz(lane.map_or(24.0, |(_, x)| *x), 0.0, 50.0)
            }
            Check::Circle => {
                Transform::from_translation(course::CIRCLE_CENTRE + Vec3::X * course::CIRCLE_RADIUS)
            }
            Check::Slalom(_) => Transform::from_xyz(
                course::SLALOM_LINE - SLALOM_SWING,
                0.0,
                course::SLALOM_START + SLALOM_RUN_UP,
            ),
            Check::Bump => Transform::from_xyz(course::BUMP_LINE, 0.0, 20.0),
            Check::Climb => Transform::from_xyz(course::HILL_LINE, 0.0, 30.0),
            Check::Descent => Transform::from_xyz(
                course::HILL_LINE,
                course::HILL_HEIGHT,
                -course::hill_run() - 3.0,
            ),
            Check::SideSlope => Transform::from_xyz(course::SIDE_LINE, course::SIDE_HEIGHT, -6.0)
                .with_rotation(Quat::from_rotation_z(-course::SIDE_ANGLE.to_radians())),
            Check::Park => park(Quat::IDENTITY),
            Check::ParkDown => park(Quat::from_rotation_y(std::f32::consts::PI)),
            Check::Kerb => Transform::from_xyz(course::KERB_LINE, 0.0, course::KERB_AT + 10.0),
        }
    }
}

/// How far to either side of the cones the slalom's line swings, how far
/// before the first cone a run starts, and how far ahead the driver aims.
const SLALOM_SWING: f32 = 1.3;
const SLALOM_RUN_UP: f32 = 110.0;
/// Speeds, m/s.
const KMH: f32 = 1.0 / 3.6;
/// A vehicle slower than this has stopped.
const STOPPED: f32 = 0.05;
/// How long the parking check watches, after letting the springs settle.
const PARK_SETTLE: f32 = 2.0;
const PARK_WATCH: f32 = 30.0;

/// A check under way on a vehicle, and what it has measured.
#[derive(Component, Clone, Debug)]
pub struct CheckRun {
    pub check: Check,
    /// The course's origin in the world.
    origin: Vec3,
    /// Seconds since the vehicle was put down.
    pub time: f32,
    phase: u8,
    /// Where and when the measured part began.
    mark: Vec3,
    mark_time: f32,
    mark_speed: f32,
    /// What was measured, by name; filled in as the run goes and complete
    /// once `done`.
    pub values: Vec<(&'static str, f32)>,
    pub done: bool,
    lowest: f32,
    highest: f32,
    most: [f32; 4],
    least: [f32; 2],
    count: u32,
    above: bool,
    since: Option<f32>,
    first: [Option<f32>; 2],
    unsettled: f32,
    /// The share of the throttle the driver keeps on while wheels spin.
    eased: f32,
}

impl CheckRun {
    pub fn new(check: Check, origin: Vec3) -> Self {
        Self {
            check,
            origin,
            time: 0.0,
            phase: 0,
            mark: Vec3::ZERO,
            mark_time: 0.0,
            mark_speed: 0.0,
            values: Vec::new(),
            done: false,
            lowest: f32::MAX,
            highest: f32::MIN,
            most: [0.0; 4],
            least: [f32::MAX; 2],
            count: 0,
            above: false,
            since: None,
            first: [None; 2],
            unsettled: 0.0,
            eased: 1.0,
        }
    }

    /// A measured value by name.
    #[cfg(test)]
    pub fn value(&self, name: &str) -> Option<f32> {
        self.values
            .iter()
            .find(|(found, _)| *found == name)
            .map(|(_, value)| *value)
    }

    fn set(&mut self, name: &'static str, value: f32) {
        match self.values.iter_mut().find(|(found, _)| *found == name) {
            Some(entry) => entry.1 = value,
            None => self.values.push((name, value)),
        }
    }

    /// The values on one line, for the panel and the log.
    pub fn summary(&self) -> String {
        self.values
            .iter()
            .map(|(name, value)| format!("{name} {value:.3}"))
            .collect::<Vec<_>>()
            .join("  ")
    }
}

/// Asks for a check to be run on a vehicle on the course (the panel and
/// the film command set it).
#[derive(Resource, Default)]
pub struct StartCheck {
    pub check: Option<Check>,
    /// Seconds the vehicle is first held at the check's station (a film
    /// waits for the model to be in the picture).
    pub hold: f32,
}

/// A vehicle held still at a check's station until the check starts.
#[derive(Component, Debug)]
pub struct Staged {
    check: Check,
    origin: Vec3,
    left: f32,
}

pub fn build(app: &mut App) {
    app.init_resource::<StartCheck>()
        .add_systems(FixedUpdate, (hold_staged, run_checks).chain());
}

type StagedVehicle<'a> = (
    Entity,
    &'a Vehicle,
    &'a mut Staged,
    &'a mut Transform,
    &'a mut LinearVelocity,
    &'a mut AngularVelocity,
    Has<Sleeping>,
);

/// Keeps a staged vehicle where its check will start, and starts it.
fn hold_staged(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<Definitions>,
    mut staged: Query<StagedVehicle>,
) {
    for (entity, vehicle, mut stage, mut place, mut linear, mut angular, asleep) in &mut staged {
        stage.left -= time.delta_secs();
        if stage.left <= 0.0 {
            commands.entity(entity).remove::<Staged>();
            begin(
                &mut commands,
                entity,
                defs.get(vehicle.def),
                stage.check,
                stage.origin,
                asleep,
            );
            info!("vehicle check {}: started", stage.check.name());
            continue;
        }
        let mut station = stage.check.station();
        station.translation += stage.origin;
        *place = station;
        linear.0 = Vec3::ZERO;
        angular.0 = Vec3::ZERO;
    }
}

/// Puts a vehicle at a check's station and starts the check.
pub fn begin(
    commands: &mut Commands,
    entity: Entity,
    def: &VehicleDef,
    check: Check,
    origin: Vec3,
    asleep: bool,
) {
    let mut place = check.station();
    place.translation += origin;
    let mut vehicle = commands.entity(entity);
    vehicle.insert((
        place,
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
        VehicleControls::default(),
        RunningGear::new(def),
        CheckRun::new(check, origin),
    ));
    // The parking check watches for creep: a sleeping body would hide it.
    if matches!(check, Check::Park | Check::ParkDown) {
        vehicle.insert(SleepingDisabled);
    } else {
        vehicle.remove::<SleepingDisabled>();
    }
    if asleep {
        commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
    }
}

/// Throttle and brake that bring `speed` to `target`, both m/s forward.
fn hold_speed(speed: f32, target: f32) -> (f32, f32) {
    let short = target - speed;
    let throttle = (2.0 * short).clamp(0.0, 1.0);
    let brake = if short < -0.3 {
        (0.4 * (-short - 0.3)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (throttle, brake)
}

type Checked<'a> = (
    Entity,
    &'a Vehicle,
    &'a Transform,
    &'a LinearVelocity,
    &'a mut VehicleControls,
    &'a RunningGear,
    &'a mut CheckRun,
    Has<Sleeping>,
);

fn run_checks(time: Res<Time>, defs: Res<Definitions>, mut vehicles: Query<Checked>) {
    let dt = time.delta_secs();
    for (_, vehicle, place, velocity, mut controls, gear, mut run, asleep) in &mut vehicles {
        if run.done {
            continue;
        }
        let def = defs.get(vehicle.def);
        let Some(chassis) = &def.chassis else {
            continue;
        };
        let run = &mut *run;
        run.time += dt;
        let at = place.translation - run.origin;
        let (right, up, forward) = (place.right(), place.up(), place.forward());
        let speed = velocity.dot(*forward);
        let centres = &def.rig.wheel_centres;
        let wheelbase = (centres[chassis.axles[1].left].z - centres[chassis.axles[0].left].z).abs();
        let front = &chassis.axles[0];
        let track = centres[front.right].x - centres[front.left].x;
        let tightest = steering::curvature(&chassis.steering, 1.0, wheelbase, track);
        // The steering that follows a path of this curvature (to the left).
        let steer_for = |curvature: f32| (curvature / tightest).clamp(-1.0, 1.0);
        // Steering that keeps a straight line along -Z at `x`.
        let keep_line = |x: f32| {
            let off = at.x - x;
            let heading = forward.x.atan2(-forward.z);
            steer_for(0.08 * off + 0.6 * heading)
        };
        let roll = right.y.asin().to_degrees();
        let mut next = VehicleControls::default();
        let station = run.check.station().translation;

        match run.check {
            Check::Rest => {
                run.most[0] = run.most[0].max(velocity.length());
                if asleep || run.time >= 5.0 {
                    run.set("asleep_s", if asleep { run.time } else { -1.0 });
                    run.set("height_mm", at.y * 1000.0);
                    run.set("clearance_m", 0.300 + at.y);
                    run.set("tilt_deg", up.angle_between(Vec3::Y).to_degrees());
                    run.set("moved_mm", at.xz().distance(station.xz()) * 1000.0);
                    run.set("fastest_mm_s", run.most[0] * 1000.0);
                    run.done = true;
                }
            }
            Check::Drop(height) => {
                let touching = gear.wheels.iter().any(|wheel| wheel.grounded);
                if run.since.is_none() && touching {
                    run.since = Some(run.time);
                }
                if let Some(landed) = run.since {
                    run.lowest = run.lowest.min(at.y);
                    // An overshoot: back up through the resting height.
                    if at.y > 0.003 && !run.above && run.lowest < 0.0 {
                        run.above = true;
                        run.count += 1;
                    } else if at.y < -0.003 {
                        run.above = false;
                    }
                    if run.above {
                        run.highest = run.highest.max(at.y);
                    }
                    if at.y.abs() > 0.005 || velocity.length() > 0.05 {
                        run.unsettled = run.time - landed;
                    }
                }
                if asleep || run.time >= 8.0 {
                    run.set("from_m", height);
                    run.set("lowest_mm", run.lowest * 1000.0);
                    run.set("rebound_mm", run.highest.max(0.0) * 1000.0);
                    run.set("overshoots", run.count as f32);
                    run.set("settled_s", run.unsettled);
                    run.set("asleep_s", if asleep { run.time } else { -1.0 });
                    run.set("rests_mm", at.y * 1000.0);
                    run.set("tilt_deg", up.angle_between(Vec3::Y).to_degrees());
                    run.done = true;
                }
            }
            Check::RollDown => {
                next.steer = keep_line(station.x);
                if run.phase == 0 {
                    (next.throttle, next.brake) = hold_speed(speed, 50.5 * KMH);
                    if speed >= 50.0 * KMH {
                        run.phase = 1;
                        (run.mark, run.mark_time, run.mark_speed) = (at, run.time, speed);
                    }
                }
                if run.phase == 1 {
                    // Neutral: nothing drives, nothing brakes.
                    (next.throttle, next.brake) = (0.0, 0.0);
                    if speed < STOPPED || asleep {
                        run.set("from_kmh", run.mark_speed / KMH);
                        run.set("distance_m", at.distance(run.mark));
                        run.set("time_s", run.time - run.mark_time);
                        run.done = true;
                    }
                }
            }
            Check::Brake(surface) => {
                next.steer = keep_line(station.x);
                // Tarmac is braked on where the lanes' surfaces start, so
                // every run has the same run-up.
                if run.phase == 0 {
                    (next.throttle, next.brake) = hold_speed(speed, 60.0 * KMH);
                    if at.z <= course::LANE_START - 4.0 {
                        run.phase = 1;
                        (run.mark, run.mark_time, run.mark_speed) = (at, run.time, speed);
                    }
                }
                if run.phase == 1 {
                    (next.throttle, next.brake) = (0.0, 1.0);
                    // The driver holds the wheel straight: what the jeep
                    // does under braking is the jeep's.
                    next.steer = 0.0;
                    let since = run.time - run.mark_time;
                    for (axle, first) in chassis.axles.iter().zip(&mut run.first) {
                        let locked = [axle.left, axle.right]
                            .iter()
                            .any(|&wheel| gear.wheels[wheel].locked && gear.wheels[wheel].grounded);
                        if locked && first.is_none() && speed > 1.0 {
                            *first = Some(since);
                        }
                    }
                    let heading = forward.x.atan2(-forward.z).to_degrees();
                    run.most[0] = run.most[0].max(heading.abs());
                    run.most[1] = run.most[1].max(gear.accel_g.z);
                    if speed < STOPPED || asleep {
                        let distance = at.distance(run.mark);
                        let from = run.mark_speed;
                        run.set(
                            "surface",
                            Surface::ALL.iter().position(|s| *s == surface).unwrap_or(0) as f32,
                        );
                        run.set("from_kmh", from / KMH);
                        run.set("distance_m", distance);
                        // What it would be from exactly 60 km/h.
                        run.set("distance_at_60_m", distance * (60.0 * KMH / from).powi(2));
                        run.set("mean_g", from * from / (2.0 * distance * GRAVITY));
                        run.set("peak_g", run.most[1]);
                        run.set("front_locked_s", run.first[0].unwrap_or(-1.0));
                        run.set("rear_locked_s", run.first[1].unwrap_or(-1.0));
                        run.set("yawed_deg", run.most[0]);
                        run.set("time_s", since);
                        run.done = true;
                    }
                }
            }
            Check::Circle => {
                let from_centre = (at - course::CIRCLE_CENTRE).with_y(0.0);
                let radius = from_centre.length();
                let wide = radius - course::CIRCLE_RADIUS;
                // The circle is to the left. The way round it here:
                let tangent = Vec3::Y.cross(from_centre).normalize_or_zero();
                let going = velocity.with_y(0.0).normalize_or(*forward);
                let off_heading = going.cross(tangent).y;
                next.steer =
                    steer_for(1.0 / course::CIRCLE_RADIUS + 0.04 * wide + 0.5 * off_heading);
                // From 18 km/h, a steady 0.5 km/h more each second.
                let target = 5.0 + 0.14 * run.time;
                (next.throttle, next.brake) = hold_speed(speed, target);
                // The sideways g it holds, over half a second: the grip it
                // has, whichever step it lets go on.
                let dt = time.delta_secs();
                run.most[3] += (gear.accel_g.x.abs() - run.most[3]) * (dt / 0.5).min(1.0);
                let sideways = run.most[3];
                if run.time > 2.0 && sideways > run.most[0] {
                    run.most[0] = sideways;
                    run.most[1] = speed;
                }
                run.most[2] = run.most[2].max(roll.abs());
                let inner = [front.left, chassis.axles[1].left];
                if run.first[0].is_none()
                    && run.time > 1.0
                    && inner.iter().any(|&wheel| !gear.wheels[wheel].grounded)
                {
                    run.first[0] = Some(sideways);
                }
                let tipped = roll.abs() > 45.0;
                let slid = wide > 3.0;
                if tipped || slid || run.time >= 200.0 {
                    run.set(
                        "ended",
                        if tipped {
                            2.0
                        } else if slid {
                            1.0
                        } else {
                            0.0
                        },
                    );
                    run.set("most_g", run.most[0]);
                    run.set("at_kmh", run.most[1] / KMH);
                    run.set("most_roll_deg", run.most[2]);
                    run.set("wheel_lifted_at_g", run.first[0].unwrap_or(-1.0));
                    run.set("time_s", run.time);
                    run.done = true;
                }
            }
            Check::Slalom(kmh) => {
                // The line swings to the far side of each cone in turn.
                let spacing = course::SLALOM_SPACING;
                let line = |z: f32| {
                    let along = (course::SLALOM_START - z) / spacing;
                    let along = along.clamp(-1.0, course::SLALOM_CONES as f32);
                    course::SLALOM_LINE
                        - SLALOM_SWING * (std::f32::consts::PI * (along + 1.0)).cos()
                };
                let ahead = (0.45 * speed).max(5.0);
                let aim = Vec3::new(line(at.z - ahead), at.y, at.z - ahead);
                let to_aim = aim - at;
                // Pure pursuit: the arc through the aim point.
                let left = -to_aim.dot(*right);
                next.steer = steer_for(2.0 * left / to_aim.length_squared().max(1.0));
                (next.throttle, next.brake) = hold_speed(speed, kmh * KMH);
                // Among the cones the driver holds a steady foot: flooring
                // it each time the tyres scrub speed off would spin the
                // rear wheels round.
                if at.z < course::SLALOM_START + 2.0 * spacing {
                    next.throttle = next.throttle.min(0.25);
                    next.brake = 0.0;
                }
                let among = at.z < course::SLALOM_START + spacing;
                if among {
                    run.most[0] = run.most[0].max(roll.abs());
                    run.most[1] = run.most[1].max(gear.accel_g.x.abs());
                    run.least[0] = run.least[0].min(speed);
                    for cone in course::slalom_cones() {
                        run.least[1] = run.least[1].min(cone.xz().distance(at.xz()));
                    }
                }
                let heading = forward.x.atan2(-forward.z).to_degrees();
                let flipped = roll.abs() > 60.0;
                let spun = heading.abs() > 75.0;
                let through =
                    at.z < course::SLALOM_START - spacing * (course::SLALOM_CONES as f32 + 1.0);
                // Past the cones: straight on until the body is level again.
                if through && run.since.is_none() {
                    run.since = Some(run.time);
                }
                let recovered = run.since.is_some_and(|since| run.time - since > 3.0);
                if flipped || spun || recovered || run.time >= 90.0 {
                    run.set("at_kmh", kmh);
                    run.set("flipped", f32::from(flipped));
                    run.set("spun", f32::from(spun));
                    run.set("most_roll_deg", run.most[0]);
                    run.set("most_g", run.most[1]);
                    run.set("slowest_kmh", run.least[0] / KMH);
                    run.set("nearest_cone_m", run.least[1]);
                    run.set("roll_after_deg", roll.abs());
                    run.done = true;
                }
            }
            Check::Bump => {
                next.steer = keep_line(station.x);
                (next.throttle, next.brake) = hold_speed(speed, 20.0 * KMH);
                for (axle, most) in chassis.axles.iter().zip(&mut run.most) {
                    let (left, right) = (&gear.wheels[axle.left], &gear.wheels[axle.right]);
                    let tilt = ((left.travel - right.travel) / track).atan().to_degrees();
                    *most = most.max(tilt.abs());
                }
                if at.z < course::BUMP_AT + 3.0 {
                    run.most[2] = run.most[2].max(roll.abs());
                    run.most[3] = run.most[3].max(gear.accel_g.y);
                    run.highest = run.highest.max(at.y);
                }
                if at.z < course::BUMP_AT - 25.0 || run.time >= 40.0 {
                    run.set("at_kmh", 20.0);
                    run.set("front_axle_tilt_deg", run.most[0]);
                    run.set("rear_axle_tilt_deg", run.most[1]);
                    run.set("body_roll_deg", run.most[2]);
                    run.set("body_rose_mm", run.highest.max(0.0) * 1000.0);
                    run.set("peak_up_g", run.most[3]);
                    run.set("roll_after_deg", roll.abs());
                    run.done = true;
                }
            }
            Check::Climb => {
                next.steer = keep_line(station.x);
                next.front_drive = true;
                (next.throttle, next.brake) = hold_speed(speed, 15.0 * KMH);
                let run_out = course::hill_run();
                let on_slope = at.z < -1.0 && at.z > -run_out;
                if on_slope {
                    run.least[0] = run.least[0].min(speed);
                    let slip = gear
                        .wheels
                        .iter()
                        .fold(0.0f32, |most, wheel| most.max(wheel.slip_ratio));
                    run.most[0] = run.most[0].max(slip);
                    run.most[1] = run.most[1].max(place.forward().y.asin().to_degrees());
                }
                let up_top = at.z < -run_out - 4.0;
                if up_top || run.time >= 60.0 {
                    run.set("climbed", f32::from(up_top));
                    run.set("slowest_kmh", run.least[0] / KMH);
                    run.set("most_slip", run.most[0]);
                    run.set("nose_up_deg", run.most[1]);
                    run.set("time_s", run.time);
                    run.done = true;
                }
            }
            Check::Descent => {
                next.steer = keep_line(station.x);
                next.front_drive = true;
                (next.throttle, next.brake) = hold_speed(speed, 8.0 * KMH);
                let run_out = course::hill_run();
                let foot = -2.0 * run_out - course::HILL_TOP;
                if at.z < -run_out - course::HILL_TOP && at.z > foot {
                    run.most[0] = run.most[0].max(speed);
                    run.most[1] = run.most[1].max(-place.forward().y.asin().to_degrees());
                    let locked = gear.wheels.iter().filter(|wheel| wheel.locked).count();
                    run.most[2] = run.most[2].max(locked as f32);
                }
                let heading = forward.x.atan2(-forward.z).to_degrees();
                run.most[3] = run.most[3].max(heading.abs());
                if at.z < foot - 8.0 || run.time >= 60.0 {
                    run.set("down", f32::from(at.z < foot - 8.0));
                    run.set("fastest_kmh", run.most[0] / KMH);
                    run.set("nose_down_deg", run.most[1]);
                    run.set("wheels_locked", run.most[2]);
                    run.set("yawed_deg", run.most[3]);
                    run.set("time_s", run.time);
                    run.done = true;
                }
            }
            Check::SideSlope => {
                // The line is held along the slope; how far it slips down
                // is across it.
                let lean = Quat::from_rotation_z(-course::SIDE_ANGLE.to_radians());
                let down_slope = (at - station).dot(lean * Vec3::X);
                let heading = forward.x.atan2(-forward.z);
                next.steer = steer_for(0.08 * down_slope + 0.6 * heading);
                (next.throttle, next.brake) = hold_speed(speed, 15.0 * KMH);
                run.most[0] = run.most[0].max(down_slope.abs());
                run.most[1] = run.most[1].max(roll.abs());
                // Once it is under way: the first second is the pull-off.
                if run.time > 1.0 {
                    run.most[2] = run.most[2].max(next.steer.abs());
                    let uphill = [front.left, chassis.axles[1].left];
                    for wheel in uphill {
                        run.least[0] = run.least[0].min(gear.wheels[wheel].load);
                    }
                }
                let tipped = roll.abs() > 50.0;
                if tipped || at.z < -70.0 || run.time >= 40.0 {
                    run.set("tipped", f32::from(tipped));
                    run.set("along_m", (at.z - station.z).abs());
                    run.set("slipped_down_m", run.most[0]);
                    run.set("most_roll_deg", run.most[1]);
                    run.set("most_steer", run.most[2]);
                    run.set("least_uphill_load_n", run.least[0]);
                    run.done = true;
                }
            }
            Check::Park | Check::ParkDown => {
                next.handbrake = true;
                if run.phase == 0 && run.time >= PARK_SETTLE {
                    run.phase = 1;
                    (run.mark, run.mark_time) = (at, run.time);
                }
                if run.phase == 1 {
                    let moved = at.distance(run.mark);
                    run.most[0] = run.most[0].max(moved);
                    run.most[1] = run.most[1].max(velocity.length());
                    if run.time - run.mark_time >= PARK_WATCH || moved > 2.0 {
                        run.set("held", f32::from(moved <= 0.01));
                        run.set("moved_mm", moved * 1000.0);
                        run.set("fastest_mm_s", run.most[1] * 1000.0);
                        run.set("watched_s", run.time - run.mark_time);
                        run.done = true;
                    }
                }
            }
            Check::Kerb => {
                next.steer = keep_line(station.x);
                (next.throttle, next.brake) = hold_speed(speed, 5.0 * KMH);
                if at.z < course::KERB_AT + 3.0 {
                    run.least[0] = run.least[0].min(speed);
                    run.most[0] = run.most[0].max(gear.accel_g.z);
                }
                // Both axles up when the origin is well past the edge.
                let up_on = at.z < course::KERB_AT - 3.0;
                if up_on || run.time >= 40.0 {
                    run.set("climbed", f32::from(up_on && at.y > 0.1));
                    run.set("slowest_kmh", run.least[0] / KMH);
                    run.set("peak_slowing_g", run.most[0]);
                    run.set("rose_mm", at.y * 1000.0);
                    run.set("time_s", run.time);
                    run.done = true;
                }
            }
        }
        if run.done {
            // Stop where it is.
            next = VehicleControls {
                brake: 1.0,
                handbrake: matches!(run.check, Check::Park | Check::ParkDown),
                ..default()
            };
            info!("vehicle check {}: {}", run.check.name(), run.summary());
        }
        if *controls != next {
            // A driver eases off when the wheels spin.
            let spinning = gear
                .wheels
                .iter()
                .fold(0.0f32, |most, wheel| most.max(wheel.slip_ratio));
            let eased = (1.0 - 4.0 * (spinning - 0.16)).clamp(0.4, 1.0);
            run.eased += (eased - run.eased) * (time.delta_secs() / 0.25).min(1.0);
            next.throttle *= run.eased;
            *controls = next;
        }
    }
}

/// Starts the check asked for on the first vehicle that can drive,
/// spawning the course and a UAZ-469 if there is none.
pub fn start_asked(
    mut commands: Commands,
    mut asked: ResMut<StartCheck>,
    defs: Res<Definitions>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    pieces: Query<(), With<course::CoursePiece>>,
    vehicles: Query<(Entity, &Vehicle, Has<Sleeping>), With<RunningGear>>,
) {
    let Some(check) = asked.check.take() else {
        return;
    };
    let hold = std::mem::take(&mut asked.hold);
    if pieces.is_empty() {
        course::spawn(&mut commands, &mut meshes, &mut materials);
    }
    let found = vehicles.iter().next();
    let (entity, def, asleep) = match found {
        Some((entity, vehicle, asleep)) => (entity, vehicle.def, asleep),
        None => {
            let Some(def) = defs
                .iter()
                .find(|(_, def)| def.chassis.is_some())
                .map(|(id, _)| id)
            else {
                return;
            };
            let entity = super::super::spawn_vehicle(
                &mut commands,
                &defs,
                def,
                0,
                Transform::from_translation(COURSE_ORIGIN),
            );
            (entity, def, false)
        }
    };
    if hold > 0.0 {
        // The check before it, if any, is over.
        commands.entity(entity).remove::<CheckRun>().insert(Staged {
            check,
            origin: COURSE_ORIGIN,
            left: hold,
        });
        if asleep {
            commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
        }
        return;
    }
    begin(
        &mut commands,
        entity,
        defs.get(def),
        check,
        COURSE_ORIGIN,
        asleep,
    );
    info!("vehicle check {}: started", check.name());
}
