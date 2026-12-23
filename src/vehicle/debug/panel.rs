/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vehicle panel (F10). It spawns vehicles and wrecks, removes them,
//! and works on the vehicle nearest the camera: holds a detail level,
//! shoves a corner, poses every moving part and plays the clips, to prove
//! the pivots before anything opens a door in play. Up and down choose a
//! row, left and right change it, Enter does it; Delete puts the row's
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

use super::super::{
    DefId, Definitions, LevelRig, Vehicle, VehicleDef, VehicleLod, VehiclePose,
    definition::BodyKind, spawn_vehicle,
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
const STEER_STEP: f32 = 1.0;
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
fn rows(def: Option<&VehicleDef>) -> Vec<Row> {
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
    rows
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
);

#[allow(clippy::too_many_arguments)]
fn steer(
    mut commands: Commands,
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    open: Res<OpenPanel>,
    list: Res<SpawnList>,
    defs: Res<Definitions>,
    heightmap: Option<Res<Heightmap>>,
    mut panel: ResMut<Panel>,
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
    let rows = rows(def);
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
        _ => {}
    }

    // Rows that work on the nearest vehicle.
    let Some((entity, _)) = target else {
        return;
    };
    let Ok((_, vehicle, place, mut lod, mut pose)) = vehicles.get_mut(entity) else {
        return;
    };
    let def = defs.get(vehicle.def);
    if actions.panel_clear_all && *pose != VehiclePose::rest(def) {
        *pose = VehiclePose::rest(def);
    }
    match row {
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
            if press.x != 0 {
                let to = pose.steer + turn * STEER_STEP;
                pose.set_steer(def, to);
            }
            if actions.panel_clear {
                pose.set_steer(def, 0.0);
            }
        }
        Row::Spin => {
            if press.x != 0 {
                for spin in &mut pose.spin {
                    *spin += turn * SPIN_STEP.to_radians();
                }
            }
            if actions.panel_clear {
                pose.spin.fill(0.0);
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
);

#[allow(clippy::too_many_arguments)]
fn show_panel(
    open: Res<OpenPanel>,
    list: Res<SpawnList>,
    defs: Res<Definitions>,
    state: Res<Panel>,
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
    for (at, row) in rows(def).into_iter().enumerate() {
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
            (Row::Level, Some(((_, _, _, lod, ..), _))) => {
                let held = lod
                    .forced
                    .map_or("automatic".to_owned(), |level| format!("held at {level}"));
                let _ = write!(out, "Detail level    {held}");
            }
            (Row::Shove, _) => {
                let _ = write!(out, "Shove           {}", CORNERS[state.corner].0);
            }
            (Row::Part(part), Some(((.., pose, _), _))) => {
                let (low, high) = def.map_or((0.0, 0.0), |def| def.parts[part].range);
                let name = def.map_or("", |def| def.parts[part].node.as_str());
                let _ = write!(
                    out,
                    "{name:<15} {:>6.1}  ({low:.0} to {high:.0})",
                    pose.parts[part]
                );
            }
            (Row::Steer, Some(((.., pose, _), _))) => {
                let _ = write!(out, "Steer           {:>6.1}", pose.steer);
            }
            (Row::Spin, Some(((.., pose, _), _))) => {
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
        (Some(((_, vehicle, _, lod, _, asleep), distance)), Some(def)) => {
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
        }
        _ => out.push_str("No vehicle\n"),
    }
    let _ = write!(out, "{} vehicles", vehicles.iter().count());
    if text.0 != out {
        text.0 = out;
    }
}
