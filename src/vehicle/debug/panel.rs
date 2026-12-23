/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vehicle panel (F10). It spawns vehicles and wrecks, removes them,
//! and works on the vehicle nearest the camera: holds a detail level,
//! shoves a corner, poses every moving part and plays the clips, to prove
//! the pivots before anything opens a door in play. From handoff V2 it
//! also switches the debug drive on, stands a vehicle back upright, runs
//! the checks on the test course, takes wheels off, tunes every number of
//! the chassis (a group at a time) and writes them back to the data file;
//! and it shows what each wheel and the body are doing. From handoff V3
//! it shows the powertrain as well (the engine's speed against its torque
//! curve, the gear, the clutch, the torque at each stage of the driveline
//! and at each wheel, fuel, temperature and battery, and what the
//! powertrain last said), holds the dashboard's needles at the ends of
//! their dials, and takes the engine's supplies away. From handoff V4 it
//! lists what opens and closes with its state and how far open it is,
//! opens and closes each, puts the player in any seat and out again, and
//! shows what the player's look rests on and is offered. Up and down choose
//! a row, left and right change it, Enter does it; Delete puts the row's
//! part back at rest and Backspace the whole pose. It shares the arrow
//! keys with the other debug panels, so only one is open at a time.

use std::fmt::Write;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    input::{Actions, OpenPanel},
    player::{Player, interact::Interact, seat},
    render::MainCamera,
    world::terrain::Heightmap,
};

use super::{
    super::{
        AutoClutch, DefId, Definitions, Drivetrain, EngineState, EngineSupplies, LevelRig,
        Occupants, Panels, RunningGear, Vehicle, VehicleControls, VehicleDef, VehicleLod,
        VehiclePose,
        dash::DashTest,
        definition::{
            BodyKind,
            chassis::{Chassis, Tunable, groups, tunables},
            save,
        },
        dynamics::StepCost,
        powertrain::{
            Backfire, EngineStalled, EngineStarted, EngineStopped, GearChanged, GearGrind, engine,
        },
        spawn_vehicle,
    },
    checks::{Check, CheckRun, StartCheck},
    course::{self, CoursePiece},
};

/// Held arrows repeat after this delay, at this interval (seconds).
const REPEAT_DELAY: f32 = 0.35;
const REPEAT_INTERVAL: f32 = 0.05;
/// How far in front of the camera a vehicle is spawned, metres.
const SPAWN_AHEAD: f32 = 5.0;
/// A shove changes the body's speed by this much, m/s, were it given at
/// the centre of mass.
const SHOVE_SPEED: f32 = 1.0;
/// Degrees a press turns a part, the steering wheel, the steered hubs and
/// the road wheels.
const PART_STEP: f32 = 2.0;
const STEERING_WHEEL_STEP: f32 = 15.0;
const STEER_STEP: f32 = 1.0 / 28.0;
const SPIN_STEP: f32 = 5.0;

const CORNERS: [(&str, f32, f32); 4] = [
    ("front left", -1.0, -1.0),
    ("front right", 1.0, -1.0),
    ("rear left", -1.0, 1.0),
    ("rear right", 1.0, 1.0),
];

#[derive(Component)]
struct PanelText;

/// A row of the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Spawn,
    RemoveNearest,
    RemoveAll,
    Draw,
    Level,
    Shove,
    Part(usize),
    Steer,
    Spin,
    Clip,
    /// One of the definition's panels: opens and closes it, whatever it
    /// needs.
    Access(usize),
    /// Puts the player in a seat, without the door.
    Seat,
    /// Puts the player out of the seat they are in.
    Eject,
    /// The debug drive on or off.
    Drive,
    /// The dashboard: live, its needles held along their dials, or left
    /// to be posed by hand.
    Needles,
    /// What the engine is given: everything, or no fuel, battery or spark.
    Supplies,
    /// Stands the vehicle back on its wheels where it is.
    Upright,
    /// The test course, there or not.
    Course,
    /// Runs a check on the course.
    Check,
    /// A wheel on or off its hub.
    Fitted,
    /// Which group of the chassis's numbers the rows below tune.
    Group,
    /// One of that group's numbers, by its index in `tunables`.
    Tune(usize),
    /// Writes the chassis back to the data file.
    Save,
}

/// The panel's own state.
#[derive(Resource, Default)]
pub struct Panel {
    row: usize,
    /// Which of the spawn list is offered.
    spawn: usize,
    /// Whether the shapes, centre of mass and wheel rays are drawn.
    pub draw: bool,
    corner: usize,
    clip: usize,
    /// Which seat the player would be put in.
    seat: usize,
    /// Whether the debug drive has the movement keys.
    pub drive: bool,
    check: usize,
    /// Which of `SUPPLIES` the engine was last left with.
    supplies: usize,
    wheel: usize,
    group: usize,
    /// What the last save said.
    saved: String,
    held: IVec2,
    held_for: f32,
    repeat: f32,
}

/// The dashboard's test modes, in the order the row steps through them.
const NEEDLES: [(DashTest, &str); 5] = [
    (DashTest::Live, "live"),
    (DashTest::At(0.0), "needles at the low marks"),
    (DashTest::At(0.5), "needles half way"),
    (DashTest::At(1.0), "needles at the high marks"),
    (DashTest::Free, "left alone: pose the parts by hand"),
];

/// What the engine can be left without.
const SUPPLIES: [&str; 5] = [
    "all there",
    "no fuel",
    "no battery",
    "no spark",
    "flat battery",
];

/// How many of the powertrain's messages the panel keeps, and for how
/// long, seconds.
const SAID: usize = 5;
const SAID_FOR: f32 = 8.0;

/// What the powertrain last said, newest last, with when.
#[derive(Resource, Default)]
struct Said(Vec<(f32, String)>);

/// What can be spawned: every definition in each of its finishes.
#[derive(Resource, Default)]
struct SpawnList(Vec<(DefId, usize)>);

pub(super) fn build(app: &mut App) {
    app.init_resource::<Panel>()
        .init_resource::<SpawnList>()
        .init_resource::<Said>()
        .add_systems(Startup, (spawn_panel, list))
        .add_systems(Update, (toggle_panel, steer, listen, show_panel).chain());
}

fn list(defs: Res<Definitions>, mut rows: ResMut<SpawnList>) {
    for (id, def) in defs.iter() {
        rows.0
            .extend((0..def.finishes.len()).map(|finish| (id, finish)));
    }
}

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Vehicle panel"),
            Node {
                position_type: PositionType::Absolute,
                top: px(80.0),
                right: px(8.0),
                padding: px(6.0).all(),
                border_radius: BorderRadius::all(px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Visibility::Hidden,
            GlobalZIndex(200),
            PanelText,
        ))
        .with_child((
            Text::default(),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
}

/// The panels share the arrow keys, so only one is open at a time.
fn toggle_panel(
    actions: Res<Actions>,
    mut open: ResMut<OpenPanel>,
    mut panel: Single<&mut Visibility, With<PanelText>>,
) {
    if actions.toggle_vehicle_panel {
        *open = match *open {
            OpenPanel::Vehicle => OpenPanel::None,
            _ => OpenPanel::Vehicle,
        };
    }
    let wanted = match *open {
        OpenPanel::Vehicle => Visibility::Visible,
        _ => Visibility::Hidden,
    };
    if **panel != wanted {
        **panel = wanted;
    }
}

/// The rows for the nearest vehicle's definition.
fn rows(def: Option<&VehicleDef>, group: usize) -> Vec<Row> {
    let mut rows = vec![Row::Spawn, Row::RemoveNearest, Row::RemoveAll, Row::Draw];
    let Some(def) = def else {
        return rows;
    };
    rows.push(Row::Level);
    if def.body == BodyKind::Dynamic {
        rows.push(Row::Shove);
    }
    rows.extend((0..def.parts.len()).map(Row::Part));
    if !def.wheels.nodes.is_empty() {
        rows.extend([Row::Steer, Row::Spin]);
    }
    if !def.clips.is_empty() {
        rows.push(Row::Clip);
    }
    rows.extend((0..def.panels.len()).map(Row::Access));
    if !def.seats.is_empty() {
        rows.extend([Row::Seat, Row::Eject]);
    }
    if def.chassis.is_some() {
        rows.extend([
            Row::Drive,
            Row::Needles,
            Row::Supplies,
            Row::Upright,
            Row::Course,
            Row::Check,
            Row::Fitted,
            Row::Group,
        ]);
        let list = tunables();
        let groups = groups(&list);
        let chosen = groups[group % groups.len()];
        rows.extend(
            list.iter()
                .enumerate()
                .filter(|(_, tunable)| tunable.group == chosen)
                .map(|(at, _)| Row::Tune(at)),
        );
        rows.push(Row::Save);
    }
    rows
}

/// What the body and each wheel are doing.
fn telemetry(
    out: &mut String,
    def: &VehicleDef,
    gear: &RunningGear,
    controls: Option<&VehicleControls>,
    cost: &mut StepCost,
) {
    let _ = writeln!(
        out,
        "Speed {:>6.1} km/h   g: ahead {:>5.2} side {:>5.2}   roll {:>5.1}  pitch {:>5.1} deg",
        gear.speed * 3.6,
        -gear.accel_g.z,
        gear.accel_g.x,
        gear.roll.to_degrees(),
        gear.pitch.to_degrees(),
    );
    if let Some(controls) = controls {
        let _ = writeln!(
            out,
            "Throttle {:>4.2}  steer {:>5.2}  brake {:>4.2}  clutch pedal {:>4.2}  handbrake {}  \
             lever {}",
            controls.throttle,
            gear.steer,
            controls.brake,
            controls.clutch,
            if controls.handbrake { "on" } else { "off" },
            controls.gear.name(),
        );
    }
    out.push_str("wheel     on  travel   load  slip   angle  rpm   ground  wet\n");
    for (wheel, state) in def.wheels.nodes.iter().zip(&gear.wheels) {
        let ground = state.surface.map_or("hard", |surface| surface.name());
        let _ = writeln!(
            out,
            "{:<9} {}  {:>5.0} mm {:>5.0} N {:>5.2} {:>6.1} {:>5.0}  {:<7} {:>3.1}{}{}",
            wheel.node,
            if state.grounded { "yes" } else { " no" },
            state.travel * 1000.0,
            state.load,
            state.slip_ratio,
            state.slip_angle.to_degrees(),
            state.spin * 60.0 / std::f32::consts::TAU,
            if state.grounded { ground } else { "-" },
            state.wetness,
            if state.locked { " locked" } else { "" },
            if state.fitted { "" } else { " off" },
        );
    }
    // What the step cost, averaged since the panel last showed it.
    if cost.steps > 0 {
        let _ = writeln!(
            out,
            "Vehicle step: {:.1} us a step for {} awake",
            cost.time.as_secs_f64() * 1e6 / f64::from(cost.steps),
            cost.vehicles / cost.steps,
        );
        if cost.steps >= 60 {
            *cost = StepCost::default();
        }
    }
}

/// Keeps what the powertrain says, for the panel to show.
#[allow(clippy::too_many_arguments)]
fn listen(
    time: Res<Time>,
    mut said: ResMut<Said>,
    mut started: MessageReader<EngineStarted>,
    mut stopped: MessageReader<EngineStopped>,
    mut stalled: MessageReader<EngineStalled>,
    mut changed: MessageReader<GearChanged>,
    mut grind: MessageReader<GearGrind>,
    mut backfire: MessageReader<Backfire>,
) {
    let now = time.elapsed_secs();
    let mut heard: Vec<String> = Vec::new();
    heard.extend(
        started
            .read()
            .map(|said| format!("{} started", said.vehicle)),
    );
    heard.extend(
        stopped
            .read()
            .map(|said| format!("{} stopped", said.vehicle)),
    );
    heard.extend(
        stalled
            .read()
            .map(|said| format!("{} stalled", said.vehicle)),
    );
    heard.extend(changed.read().map(|said| {
        format!(
            "{} gear {}, {} range, {}",
            said.vehicle,
            said.gear.name(),
            if said.low_range { "low" } else { "high" },
            if said.four_wheel_drive { "4WD" } else { "2WD" },
        )
    }));
    heard.extend(
        grind
            .read()
            .map(|said| format!("{} ground at {}", said.vehicle, said.gear.name())),
    );
    heard.extend(
        backfire
            .read()
            .map(|said| format!("{} backfired", said.vehicle)),
    );
    let old = said
        .0
        .iter()
        .take_while(|(at, _)| now - at > SAID_FOR)
        .count();
    if old == 0 && heard.is_empty() {
        return;
    }
    said.0.drain(..old);
    said.0.extend(heard.into_iter().map(|line| (now, line)));
    let over = said.0.len().saturating_sub(SAID);
    said.0.drain(..over);
}

/// The engine's speed along a bar with its full-throttle torque under it,
/// and what the driveline is doing.
fn powertrain(
    out: &mut String,
    chassis: &Chassis,
    drivetrain: &Drivetrain,
    state: &EngineState,
    auto: bool,
) {
    const COLUMNS: usize = 46;
    const SHADES: &[u8] = b" .:-=+*#";
    let motor = &chassis.powertrain.engine;
    let top = motor.limit_rpm + 0.5 * motor.limit_band_rpm;
    let at = |column: usize| top * (column as f32 + 0.5) / COLUMNS as f32;
    let peak = (0..COLUMNS)
        .map(|column| engine::full_torque(motor, at(column)))
        .fold(1.0, f32::max);
    let reached = (state.rpm / top * COLUMNS as f32) as usize;
    let bar: String = (0..COLUMNS)
        .map(|column| if column < reached { '#' } else { '.' })
        .collect();
    let curve: String = (0..COLUMNS)
        .map(|column| {
            let share = engine::full_torque(motor, at(column)) / peak;
            SHADES[((share * SHADES.len() as f32) as usize).min(SHADES.len() - 1)] as char
        })
        .collect();
    let engine = match (state.running, state.cranking) {
        (true, _) => "running",
        (false, true) => "cranking",
        (false, false) if state.ignition => "stopped, key on",
        _ => "stopped",
    };
    let _ = writeln!(
        out,
        "Engine {engine}  {:>5.0} rpm  throttle {:.2}  load {:.2}  {:.0} N m of {:.0}",
        state.rpm,
        state.throttle,
        state.load,
        drivetrain.torques.engine,
        engine::full_torque(motor, state.rpm),
    );
    let _ = writeln!(out, "rpm    |{bar}| {top:.0}");
    let _ = writeln!(out, "torque |{curve}| {peak:.0} N m");
    let _ = writeln!(
        out,
        "Gear {} ({} range, {})  clutch {:.2} {}  slip {:>5.0} rpm  automatic clutch {}",
        state.gear.name(),
        if state.low_range { "low" } else { "high" },
        if state.four_wheel_drive { "4WD" } else { "2WD" },
        state.clutch,
        if drivetrain.clutch_locked {
            "home"
        } else {
            "slipping"
        },
        drivetrain.slip_rpm,
        if auto { "on" } else { "off" },
    );
    let torques = &drivetrain.torques;
    let _ = writeln!(
        out,
        "Torque N m: engine {:.0}  clutch {:.0}  gearbox {:.0}  transfer {:.0}  \
         front axle {:.0}  rear axle {:.0}",
        torques.engine,
        torques.clutch,
        torques.gearbox,
        torques.transfer,
        torques.axles[0],
        torques.axles[1],
    );
    let wheels: Vec<String> = torques
        .wheels
        .iter()
        .map(|torque| format!("{torque:.0}"))
        .collect();
    let _ = writeln!(out, "At the wheels N m: {}", wheels.join("  "));
    let _ = writeln!(
        out,
        "Fuel {:.1} + {:.1} l ({} tank, {:.1} l/h)  coolant {:.0} C  oil {:.1} kgf/cm2  \
         battery {:.0} % {:+.0} A",
        state.fuel[0],
        state.fuel[1],
        if state.tank == 0 { "left" } else { "right" },
        drivetrain.fuel_lph,
        state.temperature,
        state.oil_pressure,
        state.battery * 100.0,
        state.amps,
    );
}

/// Presses of the held arrows this frame, a held key repeating.
fn presses(panel: &mut Panel, axis: IVec2, dt: f32) -> IVec2 {
    if axis != panel.held {
        panel.held = axis;
        panel.held_for = 0.0;
        panel.repeat = 0.0;
        return axis;
    }
    if axis == IVec2::ZERO {
        return axis;
    }
    panel.held_for += dt;
    if panel.held_for < REPEAT_DELAY {
        return IVec2::ZERO;
    }
    panel.repeat += dt;
    if panel.repeat >= REPEAT_INTERVAL {
        panel.repeat = 0.0;
        return axis;
    }
    IVec2::ZERO
}

/// The vehicle nearest the camera.
fn nearest(eye: Vec3, vehicles: impl Iterator<Item = (Entity, Vec3)>) -> Option<(Entity, f32)> {
    vehicles
        .map(|(entity, at)| (entity, at.distance(eye)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn step_of(def: &VehicleDef, part: usize) -> f32 {
    let (low, high) = def.parts[part].range;
    if high - low > 360.0 {
        STEERING_WHEEL_STEP
    } else {
        PART_STEP
    }
}

type Posed<'a> = (
    Entity,
    &'a Vehicle,
    &'a GlobalTransform,
    &'a mut VehicleLod,
    &'a mut VehiclePose,
    Option<&'a mut VehicleControls>,
    Option<&'a mut RunningGear>,
    Option<&'a mut EngineSupplies>,
);

#[allow(clippy::too_many_arguments)]
fn steer(
    mut commands: Commands,
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    open: Res<OpenPanel>,
    list: Res<SpawnList>,
    mut defs: ResMut<Definitions>,
    heightmap: Option<Res<Heightmap>>,
    (mut panel, mut start, mut needles): (ResMut<Panel>, ResMut<StartCheck>, ResMut<DashTest>),
    pieces: Query<Entity, With<CoursePiece>>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    mut vehicles: Query<Posed>,
    mut bodies: Query<Forces>,
    rigs: Query<&LevelRig>,
    mut players: Query<&mut AnimationPlayer>,
) {
    if *open != OpenPanel::Vehicle {
        return;
    }
    let Some(camera) = cameras.iter().next() else {
        return;
    };
    let eye = camera.translation();
    let target = nearest(
        eye,
        vehicles
            .iter()
            .map(|(entity, _, at, ..)| (entity, at.translation())),
    );
    let def = target
        .and_then(|(entity, _)| vehicles.get(entity).ok())
        .map(|(_, vehicle, ..)| defs.get(vehicle.def));
    let rows = rows(def, panel.group);
    let press = presses(&mut panel, actions.panel_axis, time.delta_secs());
    if press.y != 0 {
        panel.row = (panel.row as i32 - press.y).rem_euclid(rows.len() as i32) as usize;
    }
    panel.row = panel.row.min(rows.len() - 1);
    let row = rows[panel.row];
    let turn = press.x as f32;
    let accept = actions.panel_accept;
    let cycle = |at: usize, by: i32, count: usize| {
        (at as i32 + by).rem_euclid(count.max(1) as i32) as usize
    };

    // What opens, and who sits where.
    if let (Some((entity, _)), Some(def)) = (target, def) {
        match row {
            Row::Access(at) if accept => commands.queue(move |world: &mut World| {
                if let Some(mut panels) = world.get_mut::<Panels>(entity) {
                    panels.0[at].toggle();
                }
            }),
            Row::Seat => {
                panel.seat = cycle(panel.seat, press.x, def.seats.len());
                let seat = panel.seat;
                if accept {
                    commands.queue(move |world: &mut World| {
                        let mut players = world.query_filtered::<Entity, With<Player>>();
                        if let Ok(who) = players.single(world)
                            && let Err(why) = seat::put_in(world, who, entity, seat)
                        {
                            warn!("vehicle: seat: {why}");
                        }
                    });
                }
            }
            Row::Eject if accept => commands.queue(|world: &mut World| {
                let mut players = world.query_filtered::<Entity, With<Player>>();
                if let Ok(who) = players.single(world) {
                    seat::eject(world, who);
                }
            }),
            _ => {}
        }
    }

    // Rows that need no vehicle.
    match row {
        Row::Spawn => {
            panel.spawn = cycle(panel.spawn, press.x, list.0.len());
            if accept && let Some(&(def, finish)) = list.0.get(panel.spawn) {
                // In front of the camera, on the ground, side on.
                let ahead = camera.forward().with_y(0.0).normalize_or(Vec3::NEG_Z);
                let mut at = eye + ahead * SPAWN_AHEAD;
                at.y = heightmap
                    .as_ref()
                    .map_or(eye.y, |heightmap| heightmap.height_at(at.x, at.z));
                let yaw = ahead.x.atan2(ahead.z) + std::f32::consts::FRAC_PI_2;
                let place =
                    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
                spawn_vehicle(&mut commands, &defs, def, finish, place);
                info!("vehicle: spawned {}", defs.get(def).id);
            }
        }
        Row::RemoveNearest if accept => {
            if let Some((entity, _)) = target {
                commands.entity(entity).despawn();
            }
        }
        Row::RemoveAll if accept => {
            for (entity, ..) in &vehicles {
                commands.entity(entity).despawn();
            }
        }
        Row::Draw if accept || press.x != 0 => panel.draw = !panel.draw,
        Row::Drive if accept || press.x != 0 => panel.drive = !panel.drive,
        Row::Needles if press.x != 0 => {
            let now = NEEDLES
                .iter()
                .position(|(mode, _)| *mode == *needles)
                .unwrap_or(0);
            *needles = NEEDLES[cycle(now, press.x, NEEDLES.len())].0;
        }
        Row::Course if accept => {
            if pieces.is_empty() {
                course::spawn(&mut commands, &mut meshes, &mut materials);
            } else {
                for piece in &pieces {
                    commands.entity(piece).despawn();
                }
            }
        }
        Row::Check => {
            panel.check = cycle(panel.check, press.x, Check::ALL.len());
            if accept {
                start.check = Some(Check::ALL[panel.check]);
            }
        }
        Row::Group if press.x != 0 => {
            let count = groups(&tunables()).len();
            panel.group = cycle(panel.group, press.x, count);
        }
        _ => {}
    }

    // Rows that work on the nearest vehicle.
    let Some((entity, _)) = target else {
        return;
    };
    let Ok((_, vehicle, place, mut lod, mut pose, mut controls, mut gear, supplies)) =
        vehicles.get_mut(entity)
    else {
        return;
    };
    if row == Row::Supplies
        && press.x != 0
        && let Some(mut supplies) = supplies
    {
        panel.supplies = cycle(panel.supplies, press.x, SUPPLIES.len());
        let charge = if panel.supplies == 4 { 0.05 } else { 1.0 };
        *supplies = EngineSupplies {
            fuel: panel.supplies != 1,
            battery: panel.supplies != 2,
            ignition: panel.supplies != 3,
            charge,
        };
    }
    // The rows that change the definition itself.
    match row {
        Row::Tune(at) if press.x != 0 => {
            let tunable: &Tunable = &tunables()[at];
            if let Some(chassis) = defs.get_mut(vehicle.def).chassis.as_mut() {
                let field = (tunable.field)(chassis);
                // Whole steps, so that a value comes back to where it was.
                let steps = (*field / tunable.step).round() + turn;
                *field = (steps * tunable.step).max(0.0);
            }
            // A sleeping vehicle should feel its new springs.
            if let Some(controls) = controls.as_mut() {
                controls.set_changed();
            }
            commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
        }
        Row::Save if accept => {
            let def = defs.get(vehicle.def);
            panel.saved = match save::save(def) {
                Ok(()) => format!("written to {}", def.source.display()),
                Err(reason) => format!("not written: {reason}"),
            };
            info!("vehicle: chassis of {} {}", def.id, panel.saved);
        }
        _ => {}
    }
    let def = defs.get(vehicle.def);
    if actions.panel_clear_all && *pose != VehiclePose::rest(def) {
        *pose = VehiclePose::rest(def);
    }
    match row {
        Row::Upright if accept => {
            // Where it is, facing where it faces, level, a little above
            // the ground it will settle onto.
            let (_, turn, at) = place.to_scale_rotation_translation();
            let ahead = (turn * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::NEG_Z);
            let yaw = (-ahead.x).atan2(-ahead.z);
            commands.entity(entity).insert((
                Transform::from_translation(at + Vec3::Y * 0.3)
                    .with_rotation(Quat::from_rotation_y(yaw)),
                LinearVelocity::ZERO,
                AngularVelocity::ZERO,
            ));
            commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
        }
        Row::Fitted => {
            let count = def.wheels.nodes.len();
            panel.wheel = cycle(panel.wheel, press.x, count);
            if accept && let Some(gear) = gear.as_mut() {
                let wheel = &mut gear.wheels[panel.wheel];
                wheel.fitted = !wheel.fitted;
                commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
            }
        }
        Row::Level if press.x != 0 => {
            // Automatic, then each level.
            let now = lod.forced.map_or(0, |level| level + 1);
            let next = cycle(now, press.x, def.levels() + 1);
            lod.forced = next.checked_sub(1);
        }
        Row::Shove => {
            panel.corner = cycle(panel.corner, press.x, CORNERS.len());
            if accept && let Ok(mut forces) = bodies.get_mut(entity) {
                let (_, side, end) = CORNERS[panel.corner];
                let half = def.inertia_box() * 0.5;
                let com = def.centre_of_mass();
                let corner = Vec3::new(side * half.x, com.y, com.z + end * half.z);
                // Sideways, towards the vehicle's other side.
                let push = place.affine().transform_vector3(Vec3::X * -side);
                forces.apply_linear_impulse_at_point(
                    push * def.mass_kg * SHOVE_SPEED,
                    place.transform_point(corner),
                );
            }
        }
        Row::Part(part) => {
            if press.x != 0 {
                let to = pose.parts[part] + turn * step_of(def, part);
                pose.set_part(def, part, to);
            }
            if actions.panel_clear {
                pose.set_part(def, part, 0.0);
            }
        }
        Row::Steer => {
            if let Some(controls) = controls.as_mut() {
                if press.x != 0 {
                    // Left is positive; the right arrow steers right.
                    controls.steer = (controls.steer - turn * STEER_STEP).clamp(-1.0, 1.0);
                }
                if actions.panel_clear {
                    controls.steer = 0.0;
                }
            }
        }
        Row::Spin => {
            if let Some(gear) = gear.as_mut() {
                for wheel in &mut gear.wheels {
                    if press.x != 0 {
                        wheel.angle += turn * SPIN_STEP.to_radians();
                    }
                    if actions.panel_clear {
                        wheel.angle = 0.0;
                    }
                }
            }
        }
        Row::Clip => {
            panel.clip = cycle(panel.clip, press.x, def.clips.len());
            // Only the full-detail scene has the clips.
            let clips = lod
                .holder(0)
                .and_then(|holder| rigs.get(holder).ok())
                .and_then(|rig| rig.clips.as_ref());
            if accept && let Some(clips) = clips {
                clips.play(panel.clip, &mut players);
            }
        }
        _ => {}
    }
}

type Shown<'a> = (
    Entity,
    &'a Vehicle,
    &'a GlobalTransform,
    &'a VehicleLod,
    &'a VehiclePose,
    Has<Sleeping>,
    Option<&'a RunningGear>,
    Option<&'a VehicleControls>,
    Option<&'a CheckRun>,
    Option<(&'a Drivetrain, &'a EngineState, &'a AutoClutch)>,
);

/// The player's look.
type Looking<'a> = (Entity, &'a Interact);
/// What is open and who is in.
type Aboard<'a> = (&'a Panels, &'a Occupants);

#[allow(clippy::too_many_arguments)]
fn show_panel(
    open: Res<OpenPanel>,
    list: Res<SpawnList>,
    defs: Res<Definitions>,
    state: Res<Panel>,
    (needles, said): (Res<DashTest>, Res<Said>),
    mut cost: ResMut<StepCost>,
    pieces: Query<(), With<CoursePiece>>,
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    vehicles: Query<Shown>,
    (access, looking): (Query<Aboard>, Query<Looking, With<Player>>),
    rigs: Query<&LevelRig>,
    panel: Single<&Children, With<PanelText>>,
    mut texts: Query<&mut Text>,
) {
    if *open != OpenPanel::Vehicle {
        return;
    }
    let Some(mut text) = panel.first().and_then(|child| texts.get_mut(*child).ok()) else {
        return;
    };
    let eye = cameras
        .iter()
        .next()
        .map(GlobalTransform::translation)
        .unwrap_or_default();
    let target = nearest(
        eye,
        vehicles
            .iter()
            .map(|(entity, _, at, ..)| (entity, at.translation())),
    )
    .and_then(|(entity, distance)| Some((vehicles.get(entity).ok()?, distance)));
    let def = target.map(|((_, vehicle, ..), _)| defs.get(vehicle.def));
    let mut out = String::from(
        "Vehicles (F10)   Up/Down row   Left/Right change   Enter do\n\
         Delete: part to rest   Backspace: whole pose to rest\n",
    );
    let tuned = tunables();
    for (at, row) in rows(def, state.group).into_iter().enumerate() {
        let mark = if at == state.row { '>' } else { ' ' };
        let _ = write!(out, "{mark} ");
        match (row, target) {
            (Row::Spawn, _) => {
                let offered = list.0.get(state.spawn).map(|&(def, finish)| {
                    let def = defs.get(def);
                    format!("{} / {}", def.name, def.finishes[finish].name)
                });
                let _ = write!(out, "Spawn           {}", offered.unwrap_or_default());
            }
            (Row::RemoveNearest, _) => out.push_str("Remove nearest"),
            (Row::RemoveAll, _) => out.push_str("Remove all"),
            (Row::Draw, _) => {
                let _ = write!(
                    out,
                    "Draw shapes     {}",
                    if state.draw { "on" } else { "off" }
                );
            }
            (Row::Drive, _) => {
                let _ = write!(
                    out,
                    "Debug drive     {}",
                    if state.drive {
                        "on: W throttle, S or Space brake, A D steer, Left Shift clutch,\n    \
                         E Q gear up and down, I key and starter, H handbrake, G front axle,\n    \
                         L range, T fuel tank, U automatic clutch, B lights"
                    } else {
                        "off"
                    }
                );
            }
            (Row::Needles, _) => {
                let mode = NEEDLES
                    .iter()
                    .find(|(mode, _)| *mode == *needles)
                    .map_or("", |(_, name)| name);
                let _ = write!(out, "Dashboard       {mode}");
            }
            (Row::Supplies, _) => {
                let _ = write!(out, "Engine supplies {}", SUPPLIES[state.supplies]);
            }
            (Row::Upright, _) => out.push_str("Reset upright"),
            (Row::Course, _) => {
                let _ = write!(
                    out,
                    "Test course     {}",
                    if pieces.is_empty() {
                        "not there"
                    } else {
                        "there"
                    }
                );
            }
            (Row::Check, _) => {
                let _ = write!(out, "Run check       {}", Check::ALL[state.check].name());
            }
            (Row::Fitted, Some(((.., gear, _, _, _), _))) => {
                let name = def.map_or("", |def| def.wheels.nodes[state.wheel].node.as_str());
                let fitted = gear.is_none_or(|gear| gear.wheels[state.wheel].fitted);
                let _ = write!(
                    out,
                    "Wheel           {name} {}",
                    if fitted { "fitted" } else { "off" }
                );
            }
            (Row::Group, _) => {
                let groups = groups(&tuned);
                let _ = write!(
                    out,
                    "Tune            {}",
                    groups[state.group % groups.len()]
                );
            }
            (Row::Tune(tunable), _) => {
                let tunable = &tuned[tunable];
                let value = def
                    .and_then(|def| def.chassis.as_ref())
                    .map_or(0.0, |chassis| (tunable.read)(chassis));
                let _ = write!(out, "  {:<22} {value:>9.4}", tunable.label);
            }
            (Row::Save, _) => {
                let _ = write!(out, "Write to file   {}", state.saved);
            }
            (Row::Level, Some(((_, _, _, lod, ..), _))) => {
                let held = lod
                    .forced
                    .map_or("automatic".to_owned(), |level| format!("held at {level}"));
                let _ = write!(out, "Detail level    {held}");
            }
            (Row::Shove, _) => {
                let _ = write!(out, "Shove           {}", CORNERS[state.corner].0);
            }
            (Row::Part(part), Some(((_, _, _, _, pose, ..), _))) => {
                let (low, high) = def.map_or((0.0, 0.0), |def| def.parts[part].range);
                let name = def.map_or("", |def| def.parts[part].node.as_str());
                let _ = write!(
                    out,
                    "{name:<15} {:>6.1}  ({low:.0} to {high:.0})",
                    pose.parts[part]
                );
            }
            (Row::Steer, Some(((_, _, _, _, pose, ..), _))) => {
                let inner = pose.steer.iter().fold(0.0f32, |most, &angle| {
                    if angle.abs() > most.abs() {
                        angle
                    } else {
                        most
                    }
                });
                let _ = write!(out, "Steer           {inner:>6.1}");
            }
            (Row::Spin, Some(((_, _, _, _, pose, ..), _))) => {
                let turned = pose.spin.first().copied().unwrap_or_default();
                let _ = write!(out, "Wheel spin      {:>6.1}", turned.to_degrees());
            }
            (Row::Clip, _) => {
                let name = def
                    .and_then(|def| def.clips.get(state.clip))
                    .map_or("", String::as_str);
                let _ = write!(out, "Play clip       {name}");
            }
            (Row::Access(at), Some(((entity, ..), _))) => {
                let name = def.map_or("", |def| def.panels[at].id.as_str());
                if let Ok((panels, _)) = access.get(entity) {
                    let panel = &panels.0[at];
                    let state = match (panel.moving(), panel.open) {
                        (false, true) => "open",
                        (false, false) => "closed",
                        (true, true) => "opening",
                        (true, false) => "closing",
                    };
                    let _ = write!(out, "{name:<15} {state:<8} {:>4.2}", panel.fraction());
                }
            }
            (Row::Seat, Some(((entity, ..), _))) => {
                let name = def
                    .and_then(|def| def.seats.get(state.seat))
                    .map_or("", |seat| seat.id.as_str());
                let taken = access
                    .get(entity)
                    .is_ok_and(|(_, occupants)| !occupants.is_free(state.seat));
                let _ = write!(
                    out,
                    "Sit player in   {name}{}",
                    if taken { " (taken)" } else { "" }
                );
            }
            (Row::Eject, _) => out.push_str("Put player out"),
            _ => {}
        }
        out.push('\n');
    }
    match (target, def) {
        (
            Some(((entity, vehicle, _, lod, _, asleep, gear, controls, run, train), distance)),
            Some(def),
        ) => {
            let finish = &def.finishes[vehicle.finish].name;
            let shown = lod.shown.map_or("none yet".to_owned(), |level| {
                format!("{level}, {} triangles", def.triangles[level])
            });
            let loaded = (0..def.levels())
                .filter(|&level| {
                    lod.holder(level)
                        .is_some_and(|holder| rigs.contains(holder))
                })
                .map(|level| level.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            // Sockets, lights and other named nodes the shown level has.
            let named = lod
                .shown
                .and_then(|level| lod.holder(level))
                .and_then(|holder| rigs.get(holder).ok())
                .map_or(0, |rig| rig.nodes.len());
            let body = match (def.body, asleep) {
                (BodyKind::Static, _) => "static",
                (BodyKind::Dynamic, true) => "asleep",
                (BodyKind::Dynamic, false) => "awake",
            };
            let _ = write!(
                out,
                "Nearest: {} / {finish}, {distance:.1} m, body {body}\n\
                 Showing level {shown}   loaded: {loaded}\n\
                 Named nodes at this level: {named} of {}\n",
                def.name,
                def.nodes.len() + def.sockets.len() + def.lights.len(),
            );
            if let Some(gear) = gear {
                telemetry(&mut out, def, gear, controls, &mut cost);
            }
            if let (Some((drivetrain, engine, auto)), Some(chassis)) = (train, &def.chassis) {
                powertrain(&mut out, chassis, drivetrain, engine, auto.0);
            }
            for (_, line) in &said.0 {
                let _ = writeln!(out, "  {line}");
            }
            if let Ok((_, occupants)) = access.get(entity)
                && !def.seats.is_empty()
            {
                let seated = def
                    .seats
                    .iter()
                    .zip(&occupants.0)
                    .filter_map(|(seat, occupant)| {
                        Some(format!("{} {:.0} kg", seat.id, occupant.as_ref()?.mass_kg))
                    })
                    .collect::<Vec<_>>();
                let _ = writeln!(
                    out,
                    "Aboard: {}   {:.0} kg in all",
                    if seated.is_empty() {
                        "nobody".to_owned()
                    } else {
                        seated.join(", ")
                    },
                    def.mass_kg + occupants.mass(),
                );
            }
            if let Some(run) = run {
                let state = if run.done { "done" } else { "running" };
                let _ = writeln!(out, "Check {} {state}, {:.1} s", run.check.name(), run.time);
                for (name, value) in &run.values {
                    let _ = writeln!(out, "  {name:<22} {value:>10.3}");
                }
            }
        }
        _ => out.push_str("No vehicle\n"),
    }
    // What the player's look rests on and what the key would do there.
    if let Ok((_, interact)) = looking.single() {
        match &interact.target {
            Some(target) => {
                let offers = target
                    .offers
                    .iter()
                    .enumerate()
                    .map(|(at, offer)| {
                        format!(
                            "{}{}{}",
                            if at == interact.highlight { ">" } else { "" },
                            offer.verb,
                            offer
                                .blocked
                                .as_ref()
                                .map_or(String::new(), |why| format!(" ({why})")),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let _ = writeln!(
                    out,
                    "Look: {} ({}) at {:.2} m: {offers}",
                    target.name, target.kind, target.distance
                );
            }
            None => out.push_str("Look: nothing in reach\n"),
        }
    }
    let _ = write!(out, "{} vehicles", vehicles.iter().count());
    if text.0 != out {
        text.0 = out;
    }
}
