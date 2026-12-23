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
//! and it shows what each wheel and the body are doing. Up and down choose
//! a row, left and right change it, Enter does it; Delete puts the row's
//! part back at rest and Backspace the whole pose. It shares the arrow
//! keys with the other debug panels, so only one is open at a time.

use std::fmt::Write;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    input::{Actions, OpenPanel},
    render::MainCamera,
    world::terrain::Heightmap,
};

use super::{
    super::{
        DefId, Definitions, LevelRig, RunningGear, Vehicle, VehicleControls, VehicleDef,
        VehicleLod, VehiclePose,
        definition::{
            BodyKind,
            chassis::{Tunable, groups, tunables},
            save,
        },
        dynamics::StepCost,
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
    /// The debug drive on or off.
    Drive,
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
    /// Whether the debug drive has the movement keys.
    pub drive: bool,
    check: usize,
    wheel: usize,
    group: usize,
    /// What the last save said.
    saved: String,
    held: IVec2,
    held_for: f32,
    repeat: f32,
}

/// What can be spawned: every definition in each of its finishes.
#[derive(Resource, Default)]
struct SpawnList(Vec<(DefId, usize)>);

pub(super) fn build(app: &mut App) {
    app.init_resource::<Panel>()
        .init_resource::<SpawnList>()
        .add_systems(Startup, (spawn_panel, list))
        .add_systems(Update, (toggle_panel, steer, show_panel).chain());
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
    if def.chassis.is_some() {
        rows.extend([
            Row::Drive,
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
            "Throttle {:>5.2}  steer {:>5.2}  brake {:>4.2}  handbrake {}  front axle {}",
            controls.throttle,
            gear.steer,
            controls.brake,
            if controls.handbrake { "on" } else { "off" },
            if controls.front_drive {
                "driven"
            } else {
                "free"
            },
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
    (mut panel, mut start): (ResMut<Panel>, ResMut<StartCheck>),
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
    let Ok((_, vehicle, place, mut lod, mut pose, mut controls, mut gear)) =
        vehicles.get_mut(entity)
    else {
        return;
    };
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
);

#[allow(clippy::too_many_arguments)]
fn show_panel(
    open: Res<OpenPanel>,
    list: Res<SpawnList>,
    defs: Res<Definitions>,
    state: Res<Panel>,
    mut cost: ResMut<StepCost>,
    pieces: Query<(), With<CoursePiece>>,
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    vehicles: Query<Shown>,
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
                        "on: W S throttle, A D steer, Space brake, H handbrake, G front axle"
                    } else {
                        "off"
                    }
                );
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
            (Row::Fitted, Some(((.., gear, _, _), _))) => {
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
            _ => {}
        }
        out.push('\n');
    }
    match (target, def) {
        (Some(((_, vehicle, _, lod, _, asleep, gear, controls, run), distance)), Some(def)) => {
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
    let _ = write!(out, "{} vehicles", vehicles.iter().count());
    if text.0 != out {
        text.0 = out;
    }
}
