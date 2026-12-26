/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoffs V2 and V3, each driven by a small script on the
//! test course (`super::course`): the vehicle is put at the check's station, a
//! driver works its controls each physics step, and what it did is
//! measured into the run's `values`. The same runs are filmed in the game
//! (the Vehicle tab's Checks page, or the film command `check <name>`) and
//! measured headless (`vehicle::tests`), so a film and a number are of the
//! same thing.
//!
//! The driver only writes [`VehicleControls`]: it gets a vehicle up to
//! speed with the throttle and through the gears and stops it with the
//! brakes like anything else that drives. Where a check does not say
//! otherwise the engine is running when it begins, the automatic clutch
//! is on and the driver changes gear by the road speed (`Shift::Auto`).
//! The ground is as wet as the weather has it: a wet run is the same
//! check in the rain.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{physics::GRAVITY, world::terrain::Surface};

use super::{
    super::{
        AutoClutch, Definitions, Drivetrain, Parts, Preset, RunningGear, Vehicle, VehicleControls,
        VehicleDef,
        definition::{chassis::Chassis, powertrain::Gear},
        dynamics::steering,
        powertrain::{EngineStalled, EngineStarted, GearGrind, engine},
    },
    course::{self, COURSE_ORIGIN},
};

/// What holds a parked vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parked {
    /// The handbrake alone.
    Handbrake,
    /// The handbrake with the front axle engaged.
    Handbrake4wd,
    /// Reverse gear with the engine off.
    Reverse,
    /// The same with the front axle engaged.
    Reverse4wd,
    /// First gear with the engine off.
    First,
}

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
    /// A circle of 20 m radius, speeding up until it slides, tips or
    /// will go no faster; with the rear axle driving, or both.
    Circle { four: bool },
    /// The slalom at this many km/h.
    Slalom(f32),
    /// A 0.15 m bump under the left wheels at 20 km/h.
    Bump,
    /// Up the 30 degree dirt hill from a standstill at its foot, in low
    /// range first with the front axle engaged.
    Climb,
    /// The same in high range second: it should not get up.
    ClimbHigh,
    /// Down it.
    Descent,
    /// Along the 20 degree side slope.
    SideSlope,
    /// Parked on 25 degrees of tarmac, nose up the slope (or down).
    Park { nose_down: bool, with: Parked },
    /// Parked in first with the engine off on 15 degrees, nose up.
    ParkFirst,
    /// Up a 0.15 m kerb at walking pace.
    Kerb,
    /// Started from cold, left to idle, and the throttle blipped.
    Idle,
    /// Pulling away in first: with the automatic clutch, or by hand.
    PullAway { helper: bool },
    /// The clutch dropped at idle in third: it stalls.
    StallClutch,
    /// Braked to a stop in second without the clutch: it stalls.
    StallBrake,
    /// Full throttle from rest to 60 km/h through the gears.
    Accel,
    /// Full throttle in one gear, high range, until it goes no faster:
    /// fourth is the top speed.
    GearLimit(Gear),
    /// A steady 60 km/h in fourth on the level: what it burns.
    Cruise,
    /// Down 15 degrees in second with the throttle closed: high range, or
    /// low.
    EngineBrake { low: bool },
    /// Up 15 degrees of grass from a standstill on it, in first.
    GrassHill { four: bool },
    /// Round at full lock on tarmac at walking pace.
    Scrub { four: bool },
    /// Full throttle from rest on flat grass, to 30 km/h.
    GrassLaunch { four: bool },
    /// The starter held with first gear in and the clutch home.
    StartInGear { handbrake: bool },
    /// The selected tank runs dry; the other is switched to and the
    /// engine started again.
    EmptyTank,
    /// Gears asked for without the clutch, and first on the move.
    Grind,
}

impl Check {
    pub const ALL: [Check; 48] = [
        Check::Rest,
        Check::Drop(0.5),
        Check::Drop(1.5),
        Check::RollDown,
        Check::Brake(Surface::Tarmac),
        Check::Brake(Surface::Gravel),
        Check::Brake(Surface::Grass),
        Check::Brake(Surface::Mud),
        Check::Brake(Surface::Sand),
        Check::Circle { four: false },
        Check::Circle { four: true },
        Check::Slalom(40.0),
        Check::Slalom(60.0),
        Check::Bump,
        Check::Climb,
        Check::ClimbHigh,
        Check::Descent,
        Check::SideSlope,
        Check::Park {
            nose_down: false,
            with: Parked::Handbrake,
        },
        Check::Park {
            nose_down: true,
            with: Parked::Handbrake,
        },
        Check::Park {
            nose_down: true,
            with: Parked::Handbrake4wd,
        },
        Check::Park {
            nose_down: true,
            with: Parked::Reverse,
        },
        Check::Park {
            nose_down: true,
            with: Parked::Reverse4wd,
        },
        Check::ParkFirst,
        Check::Kerb,
        Check::Idle,
        Check::PullAway { helper: true },
        Check::PullAway { helper: false },
        Check::StallClutch,
        Check::StallBrake,
        Check::Accel,
        Check::GearLimit(Gear::First),
        Check::GearLimit(Gear::Second),
        Check::GearLimit(Gear::Third),
        Check::GearLimit(Gear::Fourth),
        Check::Cruise,
        Check::EngineBrake { low: false },
        Check::EngineBrake { low: true },
        Check::GrassHill { four: false },
        Check::GrassHill { four: true },
        Check::Scrub { four: false },
        Check::Scrub { four: true },
        Check::GrassLaunch { four: false },
        Check::GrassLaunch { four: true },
        Check::StartInGear { handbrake: false },
        Check::StartInGear { handbrake: true },
        Check::EmptyTank,
        Check::Grind,
    ];

    pub fn name(self) -> String {
        match self {
            Check::Rest => "rest".into(),
            Check::Drop(height) => format!("drop_{height}"),
            Check::RollDown => "roll_down".into(),
            Check::Brake(surface) => format!("brake_{}", surface.name()),
            Check::Circle { four: false } => "circle".into(),
            Check::Circle { four: true } => "circle_4wd".into(),
            Check::Slalom(speed) => format!("slalom_{speed}"),
            Check::Bump => "bump".into(),
            Check::Climb => "climb".into(),
            Check::ClimbHigh => "climb_high".into(),
            Check::Descent => "descent".into(),
            Check::SideSlope => "side_slope".into(),
            Check::Park { nose_down, with } => {
                let nose = if nose_down { "park_down" } else { "park" };
                let with = match with {
                    Parked::Handbrake => "",
                    Parked::Handbrake4wd => "_4wd",
                    Parked::Reverse => "_reverse",
                    Parked::Reverse4wd => "_reverse_4wd",
                    Parked::First => "_first",
                };
                format!("{nose}{with}")
            }
            Check::ParkFirst => "park_15_first".into(),
            Check::Kerb => "kerb".into(),
            Check::Idle => "idle".into(),
            Check::PullAway { helper: true } => "pull_away_helper".into(),
            Check::PullAway { helper: false } => "pull_away_hand".into(),
            Check::StallClutch => "stall_clutch".into(),
            Check::StallBrake => "stall_brake".into(),
            Check::Accel => "accel".into(),
            Check::GearLimit(Gear::Fourth) => "top_speed".into(),
            Check::GearLimit(gear) => format!("gear_limit_{}", gear.name()),
            Check::Cruise => "cruise".into(),
            Check::EngineBrake { low: false } => "engine_brake_high".into(),
            Check::EngineBrake { low: true } => "engine_brake_low".into(),
            Check::GrassHill { four } => format!("grass_hill_{}", drive_name(four)),
            Check::Scrub { four } => format!("scrub_{}", drive_name(four)),
            Check::GrassLaunch { four } => format!("grass_launch_{}", drive_name(four)),
            Check::StartInGear { handbrake: false } => "start_in_gear".into(),
            Check::StartInGear { handbrake: true } => "start_in_gear_handbrake".into(),
            Check::EmptyTank => "empty_tank".into(),
            Check::Grind => "grind".into(),
        }
    }

    pub fn parse(name: &str) -> Option<Check> {
        Self::ALL.into_iter().find(|check| check.name() == name)
    }

    /// The engine is stopped when the check begins.
    fn engine_off(self) -> bool {
        matches!(
            self,
            Check::Rest
                | Check::Drop(_)
                | Check::Park { .. }
                | Check::ParkFirst
                | Check::Idle
                | Check::StartInGear { .. }
        )
    }

    /// Where the vehicle is put, in the course's frame.
    pub fn station(self) -> Transform {
        let park = |turn: Quat| {
            let slope = Quat::from_rotation_x(course::PARK_ANGLE.to_radians());
            let rise = 15.0 * course::PARK_ANGLE.to_radians().tan();
            Transform::from_xyz(course::PARK_LINE, rise, -15.0).with_rotation(slope * turn)
        };
        // On the long slope's way up, `along` metres over the ground from
        // its foot.
        let on_long = |x: f32, along: f32| {
            let slope = Quat::from_rotation_x(course::LONG_ANGLE.to_radians());
            let rise = along * course::LONG_ANGLE.to_radians().tan();
            Transform::from_xyz(x, rise, -along).with_rotation(slope)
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
            Check::Circle { .. } => {
                Transform::from_translation(course::CIRCLE_CENTRE + Vec3::X * course::CIRCLE_RADIUS)
            }
            Check::Slalom(_) => Transform::from_xyz(
                course::SLALOM_LINE - SLALOM_SWING,
                0.0,
                course::SLALOM_START + SLALOM_RUN_UP,
            ),
            Check::Bump => Transform::from_xyz(course::BUMP_LINE, 0.0, 20.0),
            Check::Climb | Check::ClimbHigh => Transform::from_xyz(course::HILL_LINE, 0.0, 4.0),
            Check::Descent => Transform::from_xyz(
                course::HILL_LINE,
                course::HILL_HEIGHT,
                -course::hill_run() - 3.0,
            ),
            Check::SideSlope => Transform::from_xyz(course::SIDE_LINE, course::SIDE_HEIGHT, -6.0)
                .with_rotation(Quat::from_rotation_z(-course::SIDE_ANGLE.to_radians())),
            Check::Park {
                nose_down: false, ..
            } => park(Quat::IDENTITY),
            Check::Park {
                nose_down: true, ..
            } => park(Quat::from_rotation_y(std::f32::consts::PI)),
            Check::ParkFirst => on_long(course::LONG_LINE, 20.0),
            Check::Kerb => Transform::from_xyz(course::KERB_LINE, 0.0, course::KERB_AT + 10.0),
            Check::Idle
            | Check::PullAway { .. }
            | Check::StallClutch
            | Check::StallBrake
            | Check::StartInGear { .. }
            | Check::EmptyTank
            | Check::Grind => Transform::from_xyz(24.0, 0.0, 40.0),
            Check::Accel | Check::GearLimit(_) | Check::Cruise => {
                Transform::from_xyz(course::STRIP_LINE, 0.0, 50.0)
            }
            Check::EngineBrake { .. } => Transform::from_xyz(
                course::LONG_LINE,
                course::long_height(),
                -course::LONG_RUN - course::LONG_TOP + 6.0,
            ),
            Check::GrassHill { .. } => on_long(course::LONG_GRASS_LINE, 12.0),
            Check::Scrub { .. } => Transform::from_xyz(0.0, 0.0, 20.0),
            Check::GrassLaunch { .. } => {
                let lane = course::LANES
                    .iter()
                    .find(|(lane, _)| *lane == Surface::Grass);
                Transform::from_xyz(
                    lane.map_or(42.0, |(_, x)| *x),
                    0.0,
                    course::LANE_START - 6.0,
                )
            }
        }
    }
}

fn drive_name(four: bool) -> &'static str {
    if four { "4wd" } else { "2wd" }
}

/// How the scripted driver works the gears.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shift {
    /// By the road speed: up at `CheckRun::shift_up` rpm with the throttle
    /// well down (sooner without), down before the engine lugs.
    Auto,
    /// This gear, whatever the speed.
    Hold(Gear),
    /// The check has set the lever, the key and the pedals itself.
    Manual,
}

/// The engine speeds the driver changes up at, with the throttle down and
/// without, and down at, rpm; and the least time between changes.
const SHIFT_UP: f32 = 3600.0;
/// Where the acceleration check changes up, rpm.
const ACCEL_SHIFT_UP: f32 = 3800.0;
const SHIFT_UP_EASY: f32 = 2600.0;
const SHIFT_DOWN: f32 = 1100.0;
const SHIFT_EVERY: f32 = 0.8;
/// The shift points above are those of an engine limited at this speed,
/// rpm; another engine's are in proportion to its own limit (handoff
/// VT1).
const SHIFTS_AT_LIMIT: f32 = 4500.0;

/// A shift point for this chassis's engine.
fn shift_at(chassis: &Chassis, rpm: f32) -> f32 {
    rpm * chassis.powertrain.engine.limit_rpm / SHIFTS_AT_LIMIT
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
    /// When the driver last changed gear, and the engine speed changed up
    /// at with the throttle down.
    shifted: f32,
    shift_up: f32,
    /// Seconds the driver's hand has the lever between two gears (none:
    /// the next gear is asked for at once), and the gear it is on its way
    /// to with when it left the last.
    lever_time: f32,
    lever: Option<(Gear, f32)>,
    /// Gears that ground, stalls and starts since the check began.
    grinds: u32,
    stalls: u32,
    starts: u32,
    /// Whatever else a check keeps.
    tally: [f32; 8],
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
            shifted: f32::MIN,
            shift_up: SHIFT_UP,
            lever_time: 0.0,
            lever: None,
            grinds: 0,
            stalls: 0,
            starts: 0,
            tally: [0.0; 8],
        }
    }

    /// A measured value by name.
    pub fn value(&self, name: &str) -> Option<f32> {
        self.values
            .iter()
            .find(|(found, _)| *found == name)
            .map(|(_, value)| *value)
    }

    /// The gear the driver takes at this road speed, from the one the
    /// lever is in.
    fn auto_gear(
        &mut self,
        chassis: &Chassis,
        drivetrain: &Drivetrain,
        lever: Gear,
        (speed, radius, throttle): (f32, f32, f32),
    ) -> Gear {
        if let Some((to, left)) = self.lever {
            if self.time - left < self.lever_time {
                return Gear::Neutral;
            }
            self.lever = None;
            self.shifted = self.time;
            return to;
        }
        if matches!(lever, Gear::Neutral | Gear::Reverse) {
            self.shifted = self.time;
            return Gear::First;
        }
        if self.time - self.shifted < SHIFT_EVERY {
            return lever;
        }
        let rpm = engine::rpm(drivetrain.ratio(chassis, lever) * speed / radius);
        let up = shift_at(
            chassis,
            if throttle > 0.7 {
                self.shift_up
            } else {
                SHIFT_UP_EASY
            },
        );
        // First has no synchromesh: it is taken again only at a crawl.
        let crawl = 0.8 * chassis.powertrain.gearbox.crash_speed;
        let down = if lever == Gear::Second {
            speed < crawl
        } else {
            rpm < shift_at(chassis, SHIFT_DOWN)
        };
        let wanted = if rpm > up && lever != chassis.powertrain.gearbox.top() {
            lever.stepped(1)
        } else if down {
            lever.stepped(-1).max_first()
        } else {
            lever
        };
        if wanted != lever {
            self.shifted = self.time;
            if self.lever_time > 0.0 {
                self.lever = Some((wanted, self.time));
                return Gear::Neutral;
            }
        }
        wanted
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
    /// The vehicle it is run on (handoff VT1); the first that can drive
    /// if none is named or it is gone.
    pub on: Option<Entity>,
    /// What is made for it where no vehicle can drive; the first
    /// definition that can, in the order of the files, if none is named.
    pub make: Option<super::super::DefId>,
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
        AutoClutch(true),
    ));
    if let Some(chassis) = &def.chassis {
        let wheels = def.wheels.nodes.len();
        let mut drivetrain = if check.engine_off() {
            Drivetrain::new(chassis, wheels)
        } else {
            Drivetrain::running(chassis, wheels)
        };
        let mut parts = Parts::new(def, &Preset::Complete);
        if check == Check::EmptyTank {
            // The left tank is dry and the bowl is nearly so.
            parts.fuel[0] = 0.0;
            drivetrain.bowl = 0.4 * chassis.powertrain.fuel.bowl_l;
        }
        vehicle.insert((drivetrain, parts));
    }
    // The parking checks watch for creep: a sleeping body would hide it.
    if matches!(check, Check::Park { .. } | Check::ParkFirst) {
        vehicle.insert(SleepingDisabled);
    } else {
        vehicle.remove::<SleepingDisabled>();
    }
    if asleep {
        commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
    }
}

/// Stands the first vehicle that can drive on the course (spawning the
/// course if it is not there) at `x`, `z` of it, turned `yaw` degrees
/// (0 faces -Z, along the pad and the strip), at rest with a cold,
/// stopped engine and its handbrake on: where a film drives it from by
/// the keys.
pub fn put_on_course(
    In([x, z, yaw]): In<[f32; 3]>,
    mut commands: Commands,
    defs: Res<Definitions>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    pieces: Query<(), With<course::CoursePiece>>,
    vehicles: Query<(Entity, &Vehicle, Has<Sleeping>), With<RunningGear>>,
) {
    if pieces.is_empty() {
        course::spawn(&mut commands, &mut meshes, &mut materials);
    }
    let Some((entity, vehicle, asleep)) = vehicles.iter().next() else {
        warn!("vehicle: no vehicle to put on the course");
        return;
    };
    let def = defs.get(vehicle.def);
    let place = Transform::from_translation(COURSE_ORIGIN + Vec3::new(x, 0.0, z))
        .with_rotation(Quat::from_rotation_y(yaw.to_radians()));
    let mut vehicle = commands.entity(entity);
    vehicle
        .remove::<(CheckRun, Staged, SleepingDisabled)>()
        .insert((
            place,
            LinearVelocity::ZERO,
            AngularVelocity::ZERO,
            VehicleControls {
                handbrake: true,
                ..default()
            },
            RunningGear::new(def),
            AutoClutch(false),
        ));
    if let Some(chassis) = &def.chassis {
        vehicle.insert(Drivetrain::new(chassis, def.wheels.nodes.len()));
    }
    if asleep {
        commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
    }
}

/// The cruise check's speed, km/h.
const CRUISE: f32 = 60.0;

/// Throttle and brake that bring `speed` to `target`, both m/s forward.
fn hold_speed(speed: f32, target: f32) -> (f32, f32) {
    let short = target - speed;
    // A little throttle at the speed itself: an engine with none brakes.
    let throttle = (0.15 + 3.0 * short).clamp(0.0, 1.0);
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
    (&'a LinearVelocity, &'a AngularVelocity),
    &'a mut VehicleControls,
    &'a RunningGear,
    (&'a mut Drivetrain, &'a mut AutoClutch, &'a mut Parts),
    &'a mut CheckRun,
    Has<Sleeping>,
);

/// What the powertrain said since the last step.
type Heard<'w, 's> = (
    MessageReader<'w, 's, GearGrind>,
    MessageReader<'w, 's, EngineStalled>,
    MessageReader<'w, 's, EngineStarted>,
);

fn run_checks(
    time: Res<Time>,
    defs: Res<Definitions>,
    (mut grinds, mut stalls, mut starts): Heard,
    mut vehicles: Query<Checked>,
) {
    let dt = time.delta_secs();
    let grinds: Vec<Entity> = grinds.read().map(|said| said.vehicle).collect();
    let stalls: Vec<Entity> = stalls.read().map(|said| said.vehicle).collect();
    let starts: Vec<Entity> = starts.read().map(|said| said.vehicle).collect();
    for (entity, vehicle, place, velocity, mut controls, gear, powertrain, mut run, asleep) in
        &mut vehicles
    {
        if run.done {
            continue;
        }
        let (velocity, turning) = velocity;
        let (drivetrain, mut auto, mut parts) = powertrain;
        let heard = |said: &[Entity]| said.iter().filter(|&&from| from == entity).count() as u32;
        run.grinds += heard(&grinds);
        run.stalls += heard(&stalls);
        run.starts += heard(&starts);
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
        let wheelbase = chassis.wheelbase(centres);
        let top = chassis.powertrain.gearbox.top();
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
        let mut next = VehicleControls {
            ignition: true,
            tank: controls.tank,
            ..default()
        };
        let mut shift = Shift::Auto;
        let station = run.check.station().translation;
        let radius = def.wheels.radius;
        let train = &chassis.powertrain;
        let rpm = drivetrain.rpm();
        // The road speed the engine's limit is in a gear, high range, m/s.
        let limit_in = |gear: Gear| {
            let ratio =
                train.gearbox.ratio(gear) * train.transfer.high * train.transfer.final_drive;
            engine::rad_s(train.engine.limit_rpm) / ratio * radius
        };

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
                    (next.throttle, next.brake) = hold_speed(speed, 51.0 * KMH);
                    if speed >= 50.0 * KMH {
                        run.phase = 1;
                        (run.mark, run.mark_time, run.mark_speed) = (at, run.time, speed);
                    }
                }
                if run.phase == 1 {
                    // Neutral: nothing drives, nothing brakes.
                    (next.throttle, next.brake) = (0.0, 0.0);
                    shift = Shift::Hold(Gear::Neutral);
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
                    (next.throttle, next.brake) = hold_speed(speed, 60.4 * KMH);
                    if at.z <= course::LANE_START - 4.0 {
                        run.phase = 1;
                        (run.mark, run.mark_time, run.mark_speed) = (at, run.time, speed);
                    }
                }
                if run.phase == 1 {
                    // Out of gear, so that the brakes are what is measured.
                    (next.throttle, next.brake) = (0.0, 1.0);
                    shift = Shift::Hold(Gear::Neutral);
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
            Check::Circle { four } => {
                next.front_drive = four;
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
                let inner: Vec<usize> = chassis.axles.iter().map(|axle| axle.left).collect();
                if run.first[0].is_none()
                    && run.time > 1.0
                    && inner.iter().any(|&wheel| !gear.wheels[wheel].grounded)
                {
                    run.first[0] = Some(sideways);
                }
                let tipped = roll.abs() > 45.0;
                let slid = wide > 3.0;
                // Wheels spinning, it falls ever further behind the speed
                // asked for: it will go no faster.
                let spent = run.time > 20.0 && speed < target - 3.0;
                let slip = gear
                    .wheels
                    .iter()
                    .fold(0.0f32, |most, wheel| most.max(wheel.slip_ratio));
                run.tally[0] = run.tally[0].max(slip);
                if tipped || slid || spent || run.time >= 200.0 {
                    run.set(
                        "ended",
                        if tipped {
                            2.0
                        } else if slid {
                            1.0
                        } else if spent {
                            3.0
                        } else {
                            0.0
                        },
                    );
                    run.set("most_slip", run.tally[0]);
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
                // Among the cones the driver holds a steady foot and the
                // gear: flooring it each time the tyres scrub speed off
                // would spin the rear wheels round.
                if at.z < course::SLALOM_START + 2.0 * spacing {
                    next.throttle = next.throttle.min(0.6);
                    next.brake = 0.0;
                    shift = Shift::Hold(controls.gear.max_first());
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
            Check::Climb | Check::ClimbHigh => {
                next.steer = keep_line(station.x);
                next.front_drive = true;
                let low = run.check == Check::Climb;
                next.low_range = low;
                shift = Shift::Hold(if low { Gear::First } else { Gear::Second });
                let pace = if low { 6.0 } else { 15.0 };
                (next.throttle, next.brake) = hold_speed(speed, pace * KMH);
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
                    run.most[3] = run.most[3].max(rpm);
                }
                run.most[2] = run.most[2].max(at.y);
                run.lowest = run.lowest.min(at.z);
                let up_top = at.z < -run_out - 4.0;
                if up_top || run.time >= 30.0 {
                    run.set("climbed", f32::from(up_top));
                    run.set("slowest_kmh", run.least[0].min(speed) / KMH);
                    run.set("most_slip", run.most[0]);
                    run.set("nose_up_deg", run.most[1]);
                    run.set("most_rpm", run.most[3]);
                    run.set("rose_m", run.most[2]);
                    run.set("reached_m", station.z - run.lowest);
                    run.set("stalls", run.stalls as f32);
                    run.set("time_s", run.time);
                    run.done = true;
                }
            }
            Check::Descent => {
                next.steer = keep_line(station.x);
                next.front_drive = true;
                shift = Shift::Hold(Gear::First);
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
                    let uphill = chassis.axles.iter().map(|axle| axle.left);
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
            Check::Park { .. } | Check::ParkFirst => {
                let with = match run.check {
                    Check::Park { with, .. } => with,
                    _ => Parked::First,
                };
                // The engine is off; the levers are where it was left.
                next.ignition = false;
                next.handbrake = matches!(with, Parked::Handbrake | Parked::Handbrake4wd);
                next.front_drive = matches!(with, Parked::Handbrake4wd | Parked::Reverse4wd);
                next.gear = match with {
                    Parked::Reverse | Parked::Reverse4wd => Gear::Reverse,
                    Parked::First => Gear::First,
                    _ => Gear::Neutral,
                };
                shift = Shift::Manual;
                auto.0 = false;
                if run.phase == 0 && run.time >= PARK_SETTLE {
                    run.phase = 1;
                    (run.mark, run.mark_time) = (at, run.time);
                }
                if run.phase == 1 {
                    let moved = at.distance(run.mark);
                    run.most[0] = run.most[0].max(moved);
                    run.most[1] = run.most[1].max(velocity.length());
                    run.most[2] = run.most[2].max(rpm.abs());
                    if run.time - run.mark_time >= PARK_WATCH || moved > 2.0 {
                        run.set("held", f32::from(moved <= 0.01));
                        run.set("moved_mm", moved * 1000.0);
                        run.set("fastest_mm_s", run.most[1] * 1000.0);
                        run.set("engine_turned_rpm", run.most[2]);
                        run.set("watched_s", run.time - run.mark_time);
                        run.done = true;
                    }
                }
            }
            Check::Kerb => {
                next.steer = keep_line(station.x);
                shift = Shift::Hold(Gear::First);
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
            Check::Idle => {
                // From cold: the key, the starter until it fires, then
                // left alone; after ten seconds the throttle is blipped.
                shift = Shift::Manual;
                next.starter = !drivetrain.running && run.starts == 0;
                // The choke as a driver who knows the engine works it:
                // out for a cold start, eased home as it warms.
                let running_for = if run.phase == 0 {
                    0.0
                } else {
                    run.time - run.value("started_s").unwrap_or(run.time)
                };
                next.choke = def.wear.as_ref().map_or(0.0, |wear| {
                    crate::vehicle::wear::health::wants(
                        &wear.heat,
                        &wear.choke,
                        drivetrain.temperature,
                        running_for,
                    )
                });
                if run.phase == 0 && drivetrain.running {
                    run.phase = 1;
                    run.set("started_s", run.time);
                    run.mark_time = run.time;
                }
                let since = run.time - run.mark_time;
                if run.phase == 1 && since > 4.0 {
                    // Settled: the idle and how far it wanders.
                    run.most[0] = run.most[0].max(rpm);
                    run.least[0] = run.least[0].min(rpm);
                    run.tally[0] += rpm * dt;
                    run.tally[1] += dt;
                    if since > 10.0 {
                        run.phase = 2;
                        run.mark_time = run.time;
                    }
                } else if run.phase == 2 {
                    next.throttle = if since < 0.5 { 1.0 } else { 0.0 };
                    run.most[1] = run.most[1].max(rpm);
                    let idle = train.engine.idle_rpm;
                    if since > 0.5 && run.since.is_none() && (rpm - idle).abs() < 30.0 {
                        run.since = Some(since - 0.5);
                    }
                    if since > 8.0 {
                        run.set("idle_rpm", run.tally[0] / run.tally[1]);
                        run.set("idle_low_rpm", run.least[0]);
                        run.set("idle_high_rpm", run.most[0]);
                        run.set("blip_rpm", run.most[1]);
                        run.set("back_at_idle_s", run.since.unwrap_or(-1.0));
                        run.set("stalls", run.stalls as f32);
                        run.set("coolant_c", drivetrain.temperature);
                        run.done = true;
                    }
                }
            }
            Check::PullAway { helper } => {
                next.steer = keep_line(station.x);
                auto.0 = helper;
                shift = Shift::Manual;
                next.gear = Gear::First;
                if run.time < 1.0 {
                    // The gear is taken with the pedal down.
                    next.clutch = 1.0;
                    run.tally[1] = 1.0;
                } else {
                    let since = run.time - 1.0;
                    if helper {
                        // Half throttle and nothing else: the helper has
                        // the clutch.
                        next.throttle = 0.5;
                    } else {
                        // By hand, as it is taught: revs up, then the
                        // pedal let up while the engine holds its speed
                        // and held, or pressed a little, when it sags.
                        next.throttle = 0.5;
                        let pedal = if since < 0.4 {
                            0.0
                        } else if rpm > 1300.0 {
                            -0.5
                        } else if rpm < 1000.0 {
                            1.5
                        } else {
                            0.0
                        };
                        run.tally[1] = (run.tally[1] + pedal * dt).clamp(0.0, 1.0);
                        next.clutch = run.tally[1];
                    }
                    run.least[0] = run.least[0].min(rpm);
                    run.most[0] = run.most[0].max(rpm);
                    run.most[1] = run.most[1].max(gear.accel_g.z.abs());
                    if !drivetrain.clutch_locked && drivetrain.clutch > 0.0 {
                        run.tally[0] += dt;
                    }
                    if run.first[0].is_none() && speed >= 10.0 * KMH {
                        run.first[0] = Some(since);
                    }
                    if run.first[1].is_none() && drivetrain.clutch_locked && speed > 0.5 {
                        run.first[1] = Some(since);
                    }
                    if speed >= 15.0 * KMH || run.stalls > 0 || since > 15.0 {
                        run.set("stalled", f32::from(run.stalls > 0));
                        run.set("to_10_kmh_s", run.first[0].unwrap_or(-1.0));
                        run.set("clutch_home_s", run.first[1].unwrap_or(-1.0));
                        run.set("slipped_s", run.tally[0]);
                        run.set("least_rpm", run.least[0]);
                        run.set("most_rpm", run.most[0]);
                        run.set("most_g", run.most[1]);
                        run.done = true;
                    }
                }
            }
            Check::StallClutch => {
                // Idling in third with the pedal down; the pedal is let go
                // all at once.
                auto.0 = false;
                shift = Shift::Manual;
                next.gear = Gear::Third;
                next.clutch = if run.time < 2.0 { 1.0 } else { 0.0 };
                if run.time >= 2.0 {
                    if run.phase == 0 {
                        run.phase = 1;
                        (run.mark, run.mark_time) = (at, run.time);
                    }
                    run.most[0] = run.most[0].max(speed);
                    run.most[1] = run.most[1].max(gear.accel_g.z.abs());
                    if run.stalls > 0 && run.first[0].is_none() {
                        run.first[0] = Some(run.time - run.mark_time);
                    }
                    if run.time - run.mark_time > 5.0 {
                        run.set("stalled", f32::from(run.stalls > 0));
                        run.set("stalled_after_s", run.first[0].unwrap_or(-1.0));
                        run.set("lurched_m", at.distance(run.mark));
                        run.set("fastest_kmh", run.most[0] / KMH);
                        run.set("most_g", run.most[1]);
                        run.set("running", f32::from(drivetrain.running));
                        run.done = true;
                    }
                }
            }
            Check::StallBrake => {
                // Up to 25 km/h in second with the helper, then by hand:
                // the brakes without the clutch.
                next.steer = keep_line(station.x);
                if run.phase == 0 {
                    (next.throttle, next.brake) = hold_speed(speed, 26.0 * KMH);
                    if speed >= 25.0 * KMH && controls.gear == Gear::Second {
                        run.phase = 1;
                        (run.mark, run.mark_time, run.mark_speed) = (at, run.time, speed);
                    }
                }
                if run.phase == 1 {
                    auto.0 = false;
                    shift = Shift::Manual;
                    next.gear = Gear::Second;
                    (next.throttle, next.brake) = (0.0, 0.5);
                    if run.stalls > 0 && run.first[0].is_none() {
                        run.first[0] = Some(speed);
                        run.first[1] = Some(run.time - run.mark_time);
                    }
                    run.least[0] = run.least[0].min(rpm);
                    if speed < STOPPED || run.time - run.mark_time > 20.0 {
                        run.set("stalled", f32::from(run.stalls > 0));
                        run.set("stalled_at_kmh", run.first[0].unwrap_or(-1.0) / KMH);
                        run.set("stalled_after_s", run.first[1].unwrap_or(-1.0));
                        run.set("stopped_in_m", at.distance(run.mark));
                        run.set("running", f32::from(drivetrain.running));
                        run.done = true;
                    }
                }
            }
            Check::Accel => {
                next.steer = keep_line(station.x);
                // Flat out, changing up at 3,800 rpm as a driver does
                // (handoff V5), the foot off while the hand has the
                // lever between two gears.
                run.shift_up = ACCEL_SHIFT_UP;
                run.lever_time = train.gearbox.shift_time;
                if run.time < 1.0 {
                    shift = Shift::Hold(Gear::Neutral);
                } else {
                    next.throttle = if run.lever.is_some() { 0.0 } else { 1.0 };
                    let since = run.time - 1.0;
                    // The speed each gear was left at.
                    let slot = match controls.gear {
                        Gear::Second => Some(0),
                        Gear::Third => Some(1),
                        Gear::Fourth => Some(2),
                        _ => None,
                    };
                    if let Some(slot) = slot
                        && run.tally[slot] == 0.0
                    {
                        run.tally[slot] = speed;
                    }
                    for (mark, first) in [30.0, 60.0].into_iter().zip(&mut run.first) {
                        if first.is_none() && speed >= mark * KMH {
                            *first = Some(since);
                        }
                    }
                    run.most[0] = run.most[0].max(rpm);
                    let slip = gear
                        .wheels
                        .iter()
                        .fold(0.0f32, |most, wheel| most.max(wheel.slip_ratio));
                    run.most[1] = run.most[1].max(slip);
                    if run.tally[3] == 0.0 && speed >= 100.0 * KMH {
                        run.tally[3] = since;
                    }
                    if run.tally[4] == 0.0 && speed >= 90.0 * KMH {
                        run.tally[4] = since;
                    }
                    if run.tally[3] > 0.0 || since > 90.0 {
                        run.set("to_30_kmh_s", run.first[0].unwrap_or(-1.0));
                        run.set("to_60_kmh_s", run.first[1].unwrap_or(-1.0));
                        run.set(
                            "to_90_kmh_s",
                            if run.tally[4] > 0.0 {
                                run.tally[4]
                            } else {
                                -1.0
                            },
                        );
                        run.set(
                            "to_100_kmh_s",
                            if run.tally[3] > 0.0 {
                                run.tally[3]
                            } else {
                                -1.0
                            },
                        );
                        run.set("reached_kmh", speed / KMH);
                        run.set("first_left_at_kmh", run.tally[0] / KMH);
                        run.set("second_left_at_kmh", run.tally[1] / KMH);
                        run.set("third_left_at_kmh", run.tally[2] / KMH);
                        run.set("most_rpm", run.most[0]);
                        run.set("most_slip", run.most[1]);
                        run.set("distance_m", at.distance(station));
                        run.done = true;
                    }
                }
            }
            Check::GearLimit(top) => {
                next.steer = keep_line(station.x);
                next.throttle = 1.0;
                run.shift_up = 3200.0;
                if controls.gear == top || run.phase == 1 {
                    run.phase = 1;
                    shift = Shift::Hold(top);
                }
                if run.phase == 1 {
                    // Steady when it has gained nothing to speak of in
                    // five seconds.
                    run.most[0] = run.most[0].max(speed);
                    run.most[1] = run.most[1].max(rpm);
                    let ended = run.time > 240.0 || at.z < course::STRIP_END + 150.0;
                    if run.time - run.mark_time >= 5.0 || ended {
                        let gained = speed - run.mark_speed;
                        (run.mark_time, run.mark_speed) = (run.time, speed);
                        let steady = gained.abs() < 0.03 && drivetrain.clutch_locked && !ended;
                        if steady || ended {
                            run.set("steady", f32::from(steady));
                            run.set("kmh", speed / KMH);
                            run.set("rpm", rpm);
                            run.set("at_limit_kmh", limit_in(top) / KMH);
                            run.set("throttle", drivetrain.throttle);
                            run.set("distance_m", at.distance(station));
                            run.set("time_s", run.time);
                            run.done = true;
                        }
                    }
                }
            }
            Check::Cruise => {
                next.steer = keep_line(station.x);
                (next.throttle, next.brake) = hold_speed(speed, CRUISE * KMH);
                if controls.gear == top || run.phase > 0 {
                    run.phase = run.phase.max(1);
                    shift = Shift::Hold(top);
                }
                // Settled for ten seconds, then measured over thirty.
                let near = (speed - CRUISE * KMH).abs() < 1.0 * KMH;
                if run.phase == 1 {
                    if !near {
                        run.mark_time = run.time;
                    } else if run.time - run.mark_time >= 10.0 {
                        run.phase = 2;
                        run.mark_time = run.time;
                    }
                } else if run.phase == 2 {
                    run.tally[0] += drivetrain.fuel_lph * dt / 3600.0;
                    run.tally[1] += speed * dt;
                    run.tally[2] += drivetrain.throttle * dt;
                }
                let over = run.time - run.mark_time;
                if (run.phase == 2 && over >= 30.0) || run.time > 150.0 {
                    run.set("steady", f32::from(run.phase == 2));
                    run.set("kmh", speed / KMH);
                    run.set("rpm", rpm);
                    run.set("throttle", run.tally[2] / over.max(dt));
                    run.set("litres_an_hour", run.tally[0] / over.max(dt) * 3600.0);
                    run.set(
                        "l_per_100_km",
                        run.tally[0] / run.tally[1].max(1.0) * 100_000.0,
                    );
                    run.done = true;
                }
            }
            Check::EngineBrake { low } => {
                // Over the top at a crawl in second, feet off.
                next.steer = keep_line(station.x);
                next.front_drive = low;
                next.low_range = low;
                shift = Shift::Hold(Gear::Second);
                let edge = -course::LONG_RUN - course::LONG_TOP;
                let down = edge - at.z;
                if down < 0.0 {
                    let crawl = if low { 6.0 } else { 10.0 };
                    (next.throttle, next.brake) = hold_speed(speed, crawl * KMH);
                } else {
                    run.most[0] = run.most[0].max(speed);
                    run.most[1] = run.most[1].max(rpm);
                    // The speed over each two seconds: steady when it
                    // changes by less than 0.2 km/h.
                    if run.time - run.mark_time >= 2.0 {
                        let gained = speed - run.mark_speed;
                        (run.mark_time, run.mark_speed) = (run.time, speed);
                        if gained.abs() < 0.2 * KMH && down > 15.0 && run.since.is_none() {
                            run.since = Some(speed);
                            run.tally[0] = rpm;
                            run.tally[1] = down;
                        }
                    }
                    let end = down > course::LONG_DOWN - 25.0;
                    let seen = run.since.is_some() && down > run.tally[1] + 20.0;
                    if end || seen || run.time > 120.0 {
                        run.set("steady", f32::from(run.since.is_some()));
                        run.set("steady_kmh", run.since.unwrap_or(-KMH) / KMH);
                        run.set("steady_rpm", run.tally[0]);
                        run.set("fastest_kmh", run.most[0] / KMH);
                        run.set("most_rpm", run.most[1]);
                        run.set("went_down_m", down);
                        run.set("running", f32::from(drivetrain.running));
                        run.done = true;
                    }
                }
            }
            Check::GrassHill { four } => {
                // From a standstill on the slope: the handbrake off as it
                // pulls, first gear.
                let slope = Quat::from_rotation_x(course::LONG_ANGLE.to_radians());
                let up_hill = (at - station).dot(slope * Vec3::NEG_Z);
                next.steer = keep_line(station.x);
                next.front_drive = four;
                shift = Shift::Hold(Gear::First);
                if run.time < 1.5 {
                    next.handbrake = true;
                } else {
                    next.throttle = 1.0;
                    let since = run.time - 1.5;
                    for (wheel, most) in gear.wheels.iter().zip(&mut run.tally) {
                        *most = most.max(wheel.slip_ratio);
                    }
                    run.most[0] = run.most[0].max(up_hill);
                    run.lowest = run.lowest.min(up_hill);
                    run.most[1] = run.most[1].max(speed);
                    if run.first[0].is_none() && up_hill >= 20.0 {
                        run.first[0] = Some(since);
                    }
                    if run.first[0].is_some() || since > 20.0 {
                        run.set("climbed_20_m", f32::from(run.first[0].is_some()));
                        run.set("time_s", run.first[0].unwrap_or(-1.0));
                        run.set("got_up_m", run.most[0]);
                        run.set("slid_back_m", (-run.lowest).max(0.0));
                        run.set("fastest_kmh", run.most[1] / KMH);
                        run.set("slip_fl", run.tally[0]);
                        run.set("slip_fr", run.tally[1]);
                        run.set("slip_rl", run.tally[2]);
                        run.set("slip_rr", run.tally[3]);
                        run.done = true;
                    }
                }
            }
            Check::Scrub { four } => {
                // Full left lock at walking pace in first; what it takes
                // to keep going.
                next.steer = 1.0;
                next.front_drive = four;
                shift = Shift::Hold(Gear::First);
                (next.throttle, next.brake) = hold_speed(speed, 6.0 * KMH);
                if run.time > 6.0 {
                    run.tally[0] += drivetrain.throttle * dt;
                    run.tally[1] += drivetrain.torques.axles[0] * dt;
                    run.tally[2] += drivetrain.torques.axles[1..].iter().sum::<f32>() * dt;
                    run.tally[3] += speed * dt;
                    run.tally[4] += dt;
                    run.tally[5] += drivetrain.torques.engine * dt;
                    run.tally[6] += turning.y.abs() * dt;
                    let slip = gear
                        .wheels
                        .iter()
                        .fold(0.0f32, |most, wheel| most.max(wheel.slip_ratio.abs()));
                    run.most[0] = run.most[0].max(slip);
                    run.least[0] = run.least[0].min(rpm);
                }
                if run.time > 26.0 || run.stalls > 0 {
                    let over = run.tally[4].max(dt);
                    run.set("stalled", f32::from(run.stalls > 0));
                    run.set("kmh", run.tally[3] / over / KMH);
                    run.set("throttle", run.tally[0] / over);
                    run.set("engine_nm", run.tally[5] / over);
                    run.set("front_axle_nm", run.tally[1] / over);
                    run.set("rear_axle_nm", run.tally[2] / over);
                    run.set("most_slip", run.most[0]);
                    run.set("least_rpm", run.least[0]);
                    let yaw = run.tally[6] / over;
                    run.set("circle_radius_m", run.tally[3] / over / yaw.max(1e-3));
                    run.done = true;
                }
            }
            Check::GrassLaunch { four } => {
                next.steer = keep_line(station.x);
                next.front_drive = four;
                run.shift_up = 4200.0;
                if run.time < 1.5 {
                    shift = Shift::Hold(Gear::Neutral);
                } else {
                    next.throttle = 1.0;
                    let since = run.time - 1.5;
                    for (wheel, most) in gear.wheels.iter().zip(&mut run.tally) {
                        *most = most.max(wheel.slip_ratio);
                    }
                    run.most[0] = run.most[0].max(gear.accel_g.z.abs());
                    if run.first[0].is_none() && speed >= 30.0 * KMH {
                        run.first[0] = Some(since);
                    }
                    if run.first[0].is_some() || since > 30.0 {
                        run.set("to_30_kmh_s", run.first[0].unwrap_or(-1.0));
                        run.set("distance_m", at.distance(station));
                        run.set("most_g", run.most[0]);
                        run.set("slip_fl", run.tally[0]);
                        run.set("slip_fr", run.tally[1]);
                        run.set("slip_rl", run.tally[2]);
                        run.set("slip_rr", run.tally[3]);
                        run.done = true;
                    }
                }
            }
            Check::StartInGear { handbrake } => {
                // First gear in, the clutch home, the starter held three
                // seconds.
                auto.0 = false;
                shift = Shift::Manual;
                next.gear = Gear::First;
                next.handbrake = handbrake;
                next.starter = run.time > 1.0 && run.time < 4.0;
                if run.time > 1.0 {
                    run.most[0] = run.most[0].max(speed);
                    run.most[1] = run.most[1].max(rpm);
                    run.most[2] = run.most[2].max(gear.accel_g.z.abs());
                }
                if run.time > 8.0 {
                    run.set("started", f32::from(run.starts > 0));
                    run.set("stalled", f32::from(run.stalls > 0));
                    run.set("running", f32::from(drivetrain.running));
                    run.set("lurched_m", at.distance(station));
                    run.set("fastest_kmh", run.most[0] / KMH);
                    run.set("most_rpm", run.most[1]);
                    run.set("most_g", run.most[2]);
                    run.done = true;
                }
            }
            Check::EmptyTank => {
                // Idling on the dry left tank until it stops; the starter
                // on the dry tank until the bowl is empty too, and once
                // more to see that it does not fire; then the right tank
                // and the starter.
                shift = Shift::Manual;
                let since = run.time - run.mark_time;
                let on = |run: &mut CheckRun, phase: u8| {
                    run.phase = phase;
                    run.mark_time = run.time;
                };
                match run.phase {
                    0 => {
                        next.tank = 0;
                        if rpm < 0.85 * train.engine.idle_rpm && run.first[0].is_none() {
                            run.first[0] = Some(run.time);
                        }
                        if !drivetrain.running {
                            run.set("ran_s", run.time);
                            let from = run.first[0].unwrap_or(run.time);
                            run.set("stumbled_for_s", run.time - from);
                            on(run, 1);
                        } else if run.time > 120.0 {
                            run.set("ran_s", -1.0);
                            run.done = true;
                        }
                    }
                    1 => {
                        next.tank = 0;
                        next.starter = since > 1.0 && !drivetrain.running;
                        if drivetrain.bowl <= 0.0 && !drivetrain.running || since > 90.0 {
                            run.set("coughed_on_the_bowl", run.starts as f32);
                            on(run, 2);
                        }
                    }
                    2 => {
                        next.tank = 0;
                        next.starter = since > 1.0 && since < 4.0;
                        if since > 5.0 {
                            run.set("fired_dry", f32::from(drivetrain.running));
                            on(run, 3);
                        }
                    }
                    3 => {
                        next.tank = 1;
                        next.starter = since > 1.0 && !drivetrain.running;
                        if drivetrain.running {
                            run.set("restarted_after_s", since - 1.0);
                            on(run, 4);
                        } else if since > 30.0 {
                            run.set("restarted", 0.0);
                            run.done = true;
                        }
                    }
                    _ => {
                        next.tank = 1;
                        if since > 5.0 {
                            run.set("restarted", f32::from(drivetrain.running));
                            run.set("rpm", rpm);
                            run.set("left_tank_l", parts.fuel[0]);
                            run.set("right_tank_l", parts.fuel[1]);
                            run.done = true;
                        }
                    }
                }
            }
            Check::Grind => {
                next.steer = keep_line(station.x);
                let since = run.time - run.mark_time;
                match run.phase {
                    // Up to 30 km/h in third with the helper.
                    0 => {
                        (next.throttle, next.brake) = hold_speed(speed, 31.0 * KMH);
                        // Settled in third: the engine is at third's
                        // speed, far from what second wants.
                        let settled = drivetrain.clutch_locked && run.time - run.shifted > 2.0;
                        if speed >= 30.0 * KMH && drivetrain.gear == Gear::Third && settled {
                            run.phase = 1;
                            run.mark_time = run.time;
                        }
                    }
                    // By hand: second asked for without the clutch.
                    1 => {
                        auto.0 = false;
                        shift = Shift::Manual;
                        next.gear = Gear::Second;
                        if since > 1.5 {
                            run.set("ground", run.grinds as f32);
                            let neutral = drivetrain.gear == Gear::Neutral;
                            run.set("left_in_neutral", f32::from(neutral));
                            run.phase = 2;
                            run.mark_time = run.time;
                        }
                    }
                    // With the pedal down it goes in.
                    2 => {
                        auto.0 = false;
                        shift = Shift::Manual;
                        next.gear = Gear::Second;
                        next.clutch = if since < 0.6 { 1.0 } else { 0.0 };
                        if since > 1.5 {
                            let went_in = drivetrain.gear == Gear::Second;
                            run.set("went_in_with_clutch", f32::from(went_in));
                            run.tally[0] = run.grinds as f32;
                            run.phase = 3;
                            run.mark_time = run.time;
                        }
                    }
                    // First on the move, pedal down: it has no
                    // synchromesh and is refused.
                    _ => {
                        auto.0 = false;
                        shift = Shift::Manual;
                        next.gear = Gear::First;
                        next.clutch = 1.0;
                        if since > 1.5 {
                            run.set("at_kmh", speed / KMH);
                            let refused = drivetrain.gear != Gear::First;
                            run.set("first_refused", f32::from(refused));
                            run.set("first_ground", run.grinds as f32 - run.tally[0]);
                            run.done = true;
                        }
                    }
                }
            }
        }
        match shift {
            Shift::Auto => {
                let seen = (speed, radius, next.throttle);
                next.gear = run.auto_gear(chassis, &drivetrain, controls.gear, seen);
            }
            Shift::Hold(held) => next.gear = held,
            Shift::Manual => {}
        }
        if run.done {
            // Stop where it is: out of gear on the brakes, or as it was
            // parked.
            let parked = matches!(run.check, Check::Park { .. } | Check::ParkFirst);
            if !parked {
                next = VehicleControls {
                    brake: 1.0,
                    ignition: true,
                    tank: next.tank,
                    ..default()
                };
                auto.0 = true;
            }
            info!("vehicle check {}: {}", run.check.name(), run.summary());
        }
        // Only the empty tank check lets the fuel run out.
        if run.check != Check::EmptyTank && parts.fuel[0] < 1.0 {
            parts.fuel[0] = train.fuel.tank_l;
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
    let (on, make) = (asked.on.take(), asked.make.take());
    let found = on
        .and_then(|on| vehicles.get(on).ok())
        .or_else(|| vehicles.iter().next());
    let (entity, def, asleep) = match found {
        Some((entity, vehicle, asleep)) => (entity, vehicle.def, asleep),
        None => {
            let Some(def) = make
                .filter(|&def| defs.get(def).chassis.is_some())
                .or_else(|| {
                    defs.iter()
                        .find(|(_, def)| def.chassis.is_some())
                        .map(|(id, _)| id)
                })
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
