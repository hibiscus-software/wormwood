/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Vehicle tab of the debug panel (`debug::panel`). It works on the
//! vehicle nearest the camera, a page for each job:
//!
//! - Vehicles: spawns vehicles and wrecks and removes them, draws what
//!   the physics sees, holds a detail level, stands a vehicle back
//!   upright and shoves a corner.
//! - Drive (from handoff V2): switches the debug drive on, sets
//!   `automatic_clutch_always`, the lights to each of their states and
//!   the dashboard's needles to the ends of their dials, and shows what
//!   the driver asks and what the cab is doing (V5).
//! - Doors and seats (V4): what opens and closes with its state and how
//!   far open it is, opened and closed at a click; the player put in any
//!   seat and out again; who is aboard.
//! - Pose: every moving part, the steering and the road wheels posed by
//!   hand and the clips played, to prove the pivots. With the dashboard
//!   "left alone" the switches and wipers can be posed like any part, to
//!   find the poses stored in the data file.
//! - Parts (V6): makes the vehicle complete or bare, takes each part off
//!   and puts it on with no tools and no item, sets the fluids, and puts
//!   the kit on the ground.
//! - Wear (V7, `wear`).
//! - Cargo (V8, `cargo::debug`): what it carries and weighs, filled to a
//!   weight and emptied, and each stowed tool put in and taken out.
//! - Checks (V2, V3): the test course, and the checks run on it with
//!   what they measured.
//! - Tune: every number of the chassis, a group at a time, and writing
//!   them back to the data file.
//! - Readouts (`readouts`): what each wheel and the body are doing, the
//!   powertrain, what the vehicles said (`said`) and what the player's
//!   look rests on and is offered.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_mod_imgui::ImguiContext;
use imgui::{Drag, TreeNodeFlags, Ui};

use crate::{
    audio::vehicle::{
        Sounding,
        debug::{Desk, page as sound_page},
    },
    core::Settings,
    debug::panel::{self as shell, PanelSystems},
    input::OpenPanel,
    inventory::{
        Definitions as ItemDefs, Items,
        defs::Fluid,
        instance::Contents,
        world::{WorldItems, spawn_in_world},
    },
    player::{Player, interact::Interact, seat},
    render::MainCamera,
    vehicle::wear::WearClock,
    world::terrain::Heightmap,
};

use super::{
    super::{
        AutoClutch, Cab, DefId, Definitions, Drivetrain, EngineState, Fitout, LevelRig, Occupants,
        Omitted, Panels, Parts, Preset, RunningGear, Vehicle, VehicleControls, VehicleDef,
        VehicleLod, VehiclePose,
        cargo::{
            Ballast, Cargo,
            debug::{CargoPanel, page as cargo_page, set_tool},
        },
        controls::{Operate, operate_in_world},
        dash::DashTest,
        definition::{
            BodyKind,
            chassis::{groups, tunables},
            save,
        },
        dynamics::StepCost,
        parts::ToolsWaived,
        vehicle,
    },
    checks::{Check, CheckRun, StartCheck},
    course::{self, CoursePiece},
    readouts::{self, begin_table, cells, end_table},
    said::Said,
    wear::{self, WearPanel},
};

/// How far in front of the camera a vehicle is spawned, metres.
const SPAWN_AHEAD: f32 = 5.0;
/// A shove changes the body's speed by this much, m/s, were it given at
/// the centre of mass.
const SHOVE_SPEED: f32 = 1.0;
/// Degrees the road wheels turn for a pixel their field is dragged by.
const SPIN_SPEED: f32 = 1.0;
/// The most a number of the chassis can be dragged to.
const TUNE_MOST: f32 = 1.0e9;
/// How many lines of what was said show at once.
const SAID_LINES: f32 = 10.0;

const CORNERS: [(&str, f32, f32); 4] = [
    ("Front left", -1.0, -1.0),
    ("Front right", 1.0, -1.0),
    ("Rear left", -1.0, 1.0),
    ("Rear right", 1.0, 1.0),
];

/// What the tab keeps between frames.
#[derive(Resource, Default)]
pub struct Panel {
    /// Which of the spawn list is offered.
    spawn: usize,
    /// The options the next spawn goes without, a bit for each.
    without: u32,
    /// Whether the next spawn is bare of parts.
    bare: bool,
    /// Whether the shapes, centre of mass and wheel rays are drawn.
    pub draw: bool,
    clip: usize,
    /// Whether the debug drive has the movement keys. It stays as it was
    /// set while the window is shut.
    pub drive: bool,
    check: usize,
    /// What the last save said.
    saved: String,
}

/// The dashboard's test modes.
const NEEDLES: [(DashTest, &str); 5] = [
    (DashTest::Live, "live"),
    (DashTest::At(0.0), "needles at the low marks"),
    (DashTest::At(0.5), "needles half way"),
    (DashTest::At(1.0), "needles at the high marks"),
    (DashTest::Free, "left alone: pose the parts by hand"),
];

/// The presets a button makes the vehicle.
const PRESETS: [(&str, Preset); 2] = [
    ("Make it complete", Preset::Complete),
    ("Make it bare", Preset::Bare),
];

/// The fluids' sliders: what each is called and how its level is written.
/// The battery's is its charge, in hundredths.
const FLUIDS: [(&str, &str); 5] = [
    ("Left tank", "%.1f L"),
    ("Right tank", "%.1f L"),
    ("Coolant", "%.1f L"),
    ("Oil", "%.1f L"),
    ("Battery", "%.0f %%"),
];

/// What the kit is: the tools, a can of each fluid and one of each part.
/// The fluid is what a can comes full of.
const KIT: [(&str, Option<Fluid>); 12] = [
    ("VEH_TOOL_WRENCH_SET", None),
    ("VEH_TOOL_LUG_WRENCH", None),
    ("VEH_TOOL_JACK", None),
    ("VEH_TOOL_SIPHON_HOSE", None),
    ("VEH_FLUID_JERRYCAN", Some(Fluid::Petrol)),
    ("VEH_FLUID_JERRYCAN", Some(Fluid::Water)),
    ("VEH_FLUID_OIL_CAN", Some(Fluid::Oil)),
    ("VEH_PART_BATTERY_LIGHT", None),
    ("VEH_PART_RADIATOR_LIGHT", None),
    ("VEH_PART_PLUG_SPARK", None),
    ("VEH_PART_WHEEL_UAZ469", None),
    ("VEH_PART_WHEEL_UAZ469", None),
];

/// Puts the kit on the ground in a row beside `at`, facing as it does.
pub fn spawn_kit(world: &mut World, at: Transform) {
    world.resource_scope(|world, mut items: Mut<Items>| {
        world.resource_scope(|world, mut lying: Mut<WorldItems>| {
            let defs = world.resource::<ItemDefs>();
            for (place, (id, fill)) in KIT.iter().enumerate() {
                let Some(def) = defs.find(id) else {
                    continue;
                };
                let (row, column) = (place / 6, place % 6);
                // Clear of the side, so that there is room to work at
                // the wheels.
                let offset = Vec3::new(2.8 + row as f32 * 0.9, 0.5, column as f32 * 0.7 - 1.75);
                let made = spawn_in_world(
                    &mut items,
                    &mut lying,
                    defs,
                    def,
                    0,
                    Transform::from_translation(at.transform_point(offset))
                        .with_rotation(at.rotation),
                );
                if let (Some(fluid), Some(holds)) = (fill, &defs.get(def).holds) {
                    let litres = holds.litres;
                    items.set_contents(
                        defs,
                        made,
                        Some(Contents {
                            fluid: *fluid,
                            litres,
                        }),
                    );
                }
            }
        });
    });
}

/// What can be spawned: every definition in each of its finishes.
#[derive(Resource, Default)]
struct SpawnList(Vec<(DefId, usize)>);

pub(super) fn build(app: &mut App) {
    app.init_resource::<Panel>()
        .init_resource::<SpawnList>()
        .add_systems(Startup, list)
        .add_systems(Update, draw.in_set(PanelSystems::Tabs));
}

fn list(defs: Res<Definitions>, mut rows: ResMut<SpawnList>) {
    for (id, def) in defs.iter() {
        rows.0
            .extend((0..def.finishes.len()).map(|finish| (id, finish)));
    }
}

/// The vehicle nearest the camera.
fn nearest(eye: Vec3, vehicles: impl Iterator<Item = (Entity, Vec3)>) -> Option<(Entity, f32)> {
    vehicles
        .map(|(entity, at)| (entity, at.distance(eye)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// How many decimal places a number that moves in steps of `step` is
/// written with: enough for the step, and four at least.
fn decimals(step: f32) -> usize {
    (4..7)
        .find(|&places| {
            let scaled = step * 10f32.powi(places);
            (scaled - scaled.round()).abs() < 1e-3
        })
        .unwrap_or(7) as usize
}

/// What the tab reads and changes of a vehicle.
type Target<'a> = (
    (Entity, &'a Vehicle, &'a GlobalTransform, Has<Sleeping>),
    (
        &'a mut VehicleLod,
        &'a mut VehiclePose,
        Option<&'a mut VehicleControls>,
        Option<&'a mut RunningGear>,
        Option<&'a mut Parts>,
    ),
    (
        Option<&'a CheckRun>,
        Option<(&'a Drivetrain, &'a EngineState, &'a AutoClutch)>,
        Option<&'a Cab>,
        Option<(&'a Panels, &'a Occupants)>,
        Option<&'a Sounding>,
        (Option<&'a Cargo>, Option<&'a Ballast>),
    ),
);

/// The nearest vehicle, as the pages have it.
struct Near<'a> {
    entity: Entity,
    def: &'a VehicleDef,
    finish: usize,
    place: &'a GlobalTransform,
    /// Metres from the camera.
    distance: f32,
    asleep: bool,
    lod: Mut<'a, VehicleLod>,
    pose: Mut<'a, VehiclePose>,
    controls: Option<Mut<'a, VehicleControls>>,
    gear: Option<Mut<'a, RunningGear>>,
    parts: Option<Mut<'a, Parts>>,
    run: Option<&'a CheckRun>,
    train: Option<(&'a Drivetrain, &'a EngineState, &'a AutoClutch)>,
    cab: Option<&'a Cab>,
    /// What is open and who is in.
    aboard: Option<(&'a Panels, &'a Occupants)>,
    /// What it sounds like (the Sound page).
    sounding: Option<&'a Sounding>,
    /// What it carries (the Cargo page).
    cargo: (Option<&'a Cargo>, Option<&'a Ballast>),
}

/// What the tab sets besides the vehicle.
type Set<'w> = (
    ResMut<'w, Panel>,
    ResMut<'w, WearPanel>,
    ResMut<'w, StartCheck>,
    ResMut<'w, DashTest>,
    ResMut<'w, Settings>,
);

/// What else the tab shows.
type Besides<'w> = (
    Res<'w, Said>,
    Res<'w, ToolsWaived>,
    Res<'w, WearClock>,
    ResMut<'w, StepCost>,
    ResMut<'w, Desk>,
    super::effects::Page<'w>,
    (
        ResMut<'w, CargoPanel>,
        Option<Res<'w, Items>>,
        Option<Res<'w, ItemDefs>>,
    ),
);

/// The Vehicle tab: a page for each of its jobs, all on the vehicle
/// nearest the camera.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    mut commands: Commands,
    list: Res<SpawnList>,
    mut defs: ResMut<Definitions>,
    heightmap: Option<Res<Heightmap>>,
    (mut panel, mut worn, mut start, mut needles, mut settings): Set,
    (said, waived, clock, mut cost, mut desk, mut effects, mut carried): Besides,
    pieces: Query<Entity, With<CoursePiece>>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    mut vehicles: Query<Target>,
    mut bodies: Query<Forces>,
    (rigs, looking): (Query<&LevelRig>, Query<&Interact, With<Player>>),
    mut players: Query<&mut AnimationPlayer>,
) {
    if *open != OpenPanel::Vehicle {
        return;
    }
    let camera = cameras.iter().next();
    let eye = camera.map(GlobalTransform::translation).unwrap_or_default();
    let all: Vec<Entity> = vehicles.iter().map(|((entity, ..), ..)| entity).collect();
    let target = nearest(
        eye,
        vehicles
            .iter()
            .map(|((entity, _, at, _), ..)| (entity, at.translation())),
    );
    // The numbers of the chassis that were changed, and whose they are.
    let mut tuned: Vec<(usize, f32)> = Vec::new();
    let mut tuned_of = None;
    {
        let known: &Definitions = &defs;
        let mut near = target.and_then(|(entity, distance)| {
            let ((entity, vehicle, place, asleep), changed, shown) =
                vehicles.get_mut(entity).ok()?;
            let (lod, pose, controls, gear, parts) = changed;
            let (run, train, cab, aboard, sounding, cargo) = shown;
            tuned_of = Some((entity, vehicle.def));
            Some(Near {
                entity,
                def: known.get(vehicle.def),
                finish: vehicle.finish,
                place,
                distance,
                asleep,
                lod,
                pose,
                controls,
                gear,
                parts,
                run,
                train,
                cab,
                aboard,
                sounding,
                cargo,
            })
        });
        shell::tab(&mut context, &open, OpenPanel::Vehicle, |ui| {
            let Some(_pages) = ui.tab_bar("vehicle pages") else {
                return;
            };
            if let Some(_page) = ui.tab_item("Vehicles") {
                vehicles_page(
                    ui,
                    &mut commands,
                    &mut panel,
                    (&list, known),
                    (camera, heightmap.as_deref()),
                    (&all, near.as_mut()),
                    (&rigs, &mut bodies),
                );
            }
            if let Some(_page) = ui.tab_item("Drive") {
                drive_page(
                    ui,
                    &mut commands,
                    &mut panel,
                    (&mut needles, &mut settings),
                    near.as_ref(),
                );
            }
            if let Some(_page) = ui.tab_item("Doors and seats") {
                match &near {
                    Some(near) => doors_page(ui, &mut commands, near),
                    None => ui.text_disabled("No vehicle"),
                }
            }
            if let Some(_page) = ui.tab_item("Pose") {
                match &mut near {
                    Some(near) => pose_page(ui, &mut panel, near, (&rigs, &mut players)),
                    None => ui.text_disabled("No vehicle"),
                }
            }
            if let Some(_page) = ui.tab_item("Parts") {
                match &mut near {
                    Some(near) => parts_page(ui, &mut commands, near, waived.0),
                    None => ui.text_disabled("No vehicle"),
                }
            }
            if let Some(_page) = ui.tab_item("Wear") {
                match &mut near {
                    Some(Near {
                        entity,
                        def,
                        parts: Some(parts),
                        train,
                        ..
                    }) if def.chassis.is_some() => wear::page(
                        ui,
                        &mut commands,
                        &mut worn,
                        (*entity, def),
                        parts,
                        (
                            train.map(|(drivetrain, ..)| drivetrain.temperature),
                            clock.0,
                        ),
                        &said,
                    ),
                    Some(_) => ui.text_disabled("The nearest vehicle does not wear."),
                    None => ui.text_disabled("No vehicle"),
                }
            }
            if let Some(_page) = ui.tab_item("Cargo") {
                match (&near, &carried.1, &carried.2) {
                    (Some(near), Some(items), Some(item_defs)) => cargo_page(
                        ui,
                        &mut commands,
                        &mut carried.0,
                        (near.entity, near.def),
                        near.cargo,
                        (items, item_defs),
                    ),
                    _ => ui.text_disabled("No vehicle"),
                }
            }
            if let Some(_page) = ui.tab_item("Sound") {
                match &near {
                    Some(near) => sound_page(ui, &mut desk, near.entity, near.def, near.sounding),
                    None => ui.text_disabled("No vehicle"),
                }
            }
            if let Some(_page) = ui.tab_item("Effects") {
                super::effects::page(ui, &mut effects, near.as_ref().map(|near| near.def));
            }
            if let Some(_page) = ui.tab_item("Checks") {
                let listed = list.0.get(panel.spawn).map(|&(def, _)| def);
                checks_page(
                    ui,
                    &mut commands,
                    &mut panel,
                    &mut start,
                    &pieces,
                    (&mut meshes, &mut materials),
                    (
                        near.as_ref().map(|near| (near.entity, near.def, near.run)),
                        listed.map(|def| defs.get(def)),
                        listed,
                    ),
                );
            }
            if let Some(_page) = ui.tab_item("Tune") {
                match &near {
                    Some(near) => tuned = tune_page(ui, &mut panel, near.def),
                    None => ui.text_disabled("No vehicle"),
                }
            }
            if let Some(_page) = ui.tab_item("Readouts") {
                let interact = looking.single().ok();
                readouts_page(ui, near.as_ref(), &mut cost, &said, interact);
            }
        });
        // A sleeping vehicle should feel its new springs.
        if !tuned.is_empty()
            && let Some(controls) = near.as_mut().and_then(|near| near.controls.as_mut())
        {
            controls.set_changed();
        }
    }
    let Some((entity, id)) = tuned_of.filter(|_| !tuned.is_empty()) else {
        return;
    };
    if let Some(chassis) = defs.get_mut(id).chassis.as_mut() {
        let list = tunables(chassis);
        for (at, value) in tuned {
            *(list[at].field)(chassis) = value;
        }
    }
    commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
}

/// The Vehicles page: spawning and removing, and the nearest vehicle as a
/// whole.
fn vehicles_page(
    ui: &Ui,
    commands: &mut Commands,
    panel: &mut Panel,
    (list, defs): (&SpawnList, &Definitions),
    (camera, heightmap): (Option<&GlobalTransform>, Option<&Heightmap>),
    (all, near): (&[Entity], Option<&mut Near>),
    (rigs, bodies): (&Query<&LevelRig>, &mut Query<Forces>),
) {
    ui.set_next_item_width(320.0);
    ui.combo("##spawn", &mut panel.spawn, &list.0, |&(def, finish)| {
        let def = defs.get(def);
        format!("{} / {}", def.name, def.finishes[finish].name).into()
    });
    ui.same_line();
    if ui.button("Spawn")
        && let (Some(&(def, finish)), Some(camera)) = (list.0.get(panel.spawn), camera)
    {
        // In front of the camera, on the ground, side on.
        let eye = camera.translation();
        let ahead = camera.forward().with_y(0.0).normalize_or(Vec3::NEG_Z);
        let mut at = eye + ahead * SPAWN_AHEAD;
        at.y = heightmap.map_or(eye.y, |heightmap| heightmap.height_at(at.x, at.z));
        let yaw = ahead.x.atan2(ahead.z) + std::f32::consts::FRAC_PI_2;
        let place = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
        // With the vehicle, not after it: its body is made as it is
        // added, from what is on it then.
        let preset = if panel.bare {
            Preset::Bare
        } else {
            Preset::Complete
        };
        commands.spawn((
            vehicle(defs, def, finish, place),
            Omitted(panel.without),
            Fitout(preset),
        ));
        info!("vehicle: spawned {}", defs.get(def).id);
    }
    if let Some(&(def, _)) = list.0.get(panel.spawn) {
        let def = defs.get(def);
        // What it may be spawned without (handoff VT1), and its fit-out.
        panel.without &= (1 << def.options.len()) - 1;
        for (at, option) in def.options.iter().enumerate() {
            let mut with = panel.without & (1 << at) == 0;
            if ui.checkbox(format!("{}##option{at}", option.name), &mut with) {
                panel.without ^= 1 << at;
            }
            ui.same_line();
        }
        if def.fittings.is_some() {
            ui.checkbox("Bare of parts", &mut panel.bare);
        } else {
            ui.new_line();
        }
    }
    if ui.button("Remove nearest")
        && let Some(near) = &near
    {
        commands.entity(near.entity).despawn();
    }
    ui.same_line();
    if ui.button("Remove all") {
        for entity in all {
            commands.entity(*entity).despawn();
        }
    }
    ui.same_line();
    ui.text(format!("{} vehicles", all.len()));
    ui.checkbox(
        "Draw the shapes, the centre of mass and the wheel rays",
        &mut panel.draw,
    );
    ui.separator();
    let Some(near) = near else {
        ui.text_disabled("No vehicle");
        return;
    };
    let def = near.def;
    let shown = near.lod.shown.map_or("none yet".to_owned(), |level| {
        format!("{level}, {} triangles", def.triangles[level])
    });
    let loaded = (0..def.levels())
        .filter(|&level| {
            near.lod
                .holder(level)
                .is_some_and(|holder| rigs.contains(holder))
        })
        .map(|level| level.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    // Sockets, lights and other named nodes the shown level has.
    let named = near
        .lod
        .shown
        .and_then(|level| near.lod.holder(level))
        .and_then(|holder| rigs.get(holder).ok())
        .map_or(0, |rig| rig.nodes.len());
    let body = match (def.body, near.asleep) {
        (BodyKind::Static, _) => "static",
        (BodyKind::Dynamic, true) => "asleep",
        (BodyKind::Dynamic, false) => "awake",
    };
    ui.text(format!(
        "Nearest: {} / {}, {:.1} m, body {body}",
        def.name, def.finishes[near.finish].name, near.distance,
    ));
    ui.text(format!("Showing level {shown}   loaded: {loaded}"));
    ui.text(format!(
        "Named nodes at this level: {named} of {}",
        def.nodes.len() + def.sockets.len() + def.lights.len(),
    ));
    // Automatic, then each level.
    let levels: Vec<String> = std::iter::once("automatic".to_owned())
        .chain((0..def.levels()).map(|level| format!("held at {level}")))
        .collect();
    let held = near.lod.forced.map_or(0, |level| level + 1);
    let mut wanted = held;
    ui.set_next_item_width(200.0);
    if ui.combo_simple_string("Detail level", &mut wanted, &levels) && wanted != held {
        near.lod.forced = wanted.checked_sub(1);
    }
    let entity = near.entity;
    if def.chassis.is_some() && ui.button("Stand it upright") {
        // Where it is, facing where it faces, level, a little above the
        // ground it will settle onto.
        let (_, turn, at) = near.place.to_scale_rotation_translation();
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
    if def.body == BodyKind::Dynamic {
        ui.text("Shove a corner sideways:");
        for (name, side, end) in CORNERS {
            ui.same_line();
            if ui.button(name)
                && let Ok(mut forces) = bodies.get_mut(entity)
            {
                let half = def.inertia_box() * 0.5;
                let com = def.centre_of_mass();
                let corner = Vec3::new(side * half.x, com.y, com.z + end * half.z);
                // Towards the vehicle's other side.
                let push = near.place.affine().transform_vector3(Vec3::X * -side);
                forces.apply_linear_impulse_at_point(
                    push * def.mass_kg * SHOVE_SPEED,
                    near.place.transform_point(corner),
                );
            }
        }
    }
}

/// The Drive page: the debug drive, the switches that are set from
/// outside the cab, and what the driver asks.
fn drive_page(
    ui: &Ui,
    commands: &mut Commands,
    panel: &mut Panel,
    (needles, settings): (&mut ResMut<DashTest>, &mut ResMut<Settings>),
    near: Option<&Near>,
) {
    ui.checkbox("Debug drive", &mut panel.drive);
    ui.text_wrapped(
        "While it is on the nearest vehicle is driven by the driving keys, as from its \
         seat, with this window open or shut; a vehicle with someone in its driving seat \
         is left alone. The gear lever is moved with the mouse, which is this window's \
         while it is open: shut it to change gear.",
    );
    let mut always = settings.controls.automatic_clutch_always;
    if ui.checkbox(
        "Automatic clutch always (off: only while the shifter is held)",
        &mut always,
    ) {
        settings.controls.automatic_clutch_always = always;
    }
    let held = NEEDLES
        .iter()
        .position(|(mode, _)| *mode == **needles)
        .unwrap_or(0);
    let mut wanted = held;
    ui.set_next_item_width(320.0);
    if ui.combo("Dashboard", &mut wanted, &NEEDLES, |(_, name)| {
        (*name).into()
    }) && wanted != held
    {
        **needles = NEEDLES[wanted].0;
    }
    let Some(near) = near else {
        ui.text_disabled("No vehicle");
        return;
    };
    let (Some(chassis), Some(controls)) = (&near.def.chassis, near.controls.as_deref()) else {
        ui.text_disabled("The nearest vehicle does not drive.");
        return;
    };
    // The lights to each of their states, through the same function as
    // the switch.
    let lit = u8::from(controls.lights) + u8::from(controls.lights && controls.high_beam);
    ui.text("Lights");
    for (to, name) in ["off", "dim", "bright"].into_iter().enumerate() {
        ui.same_line();
        if ui.radio_button_bool(name, usize::from(lit) == to) {
            let (entity, to) = (near.entity, to as u8);
            commands.queue(move |world: &mut World| {
                let _ = operate_in_world(world, entity, Operate::LightsTo(to));
            });
        }
    }
    if ui.collapsing_header("Driver and cab", TreeNodeFlags::DEFAULT_OPEN)
        && let (Some((drivetrain, _, auto)), Some(cab), Some(gear)) =
            (near.train, near.cab, near.gear.as_deref())
    {
        readouts::driving(
            ui,
            near.def,
            chassis,
            (controls, cab, gear),
            (drivetrain, auto.0),
        );
    }
}

/// The Doors and seats page: what opens, and who sits where.
fn doors_page(ui: &Ui, commands: &mut Commands, near: &Near) {
    let (def, entity) = (near.def, near.entity);
    if ui.collapsing_header("What opens", TreeNodeFlags::DEFAULT_OPEN) {
        if let Some((panels, _)) = near.aboard
            && !def.panels.is_empty()
        {
            begin_table(ui, "opens", &["", "state", "open", ""]);
            for (at, (panel, named)) in panels.0.iter().zip(&def.panels).enumerate() {
                let _id = ui.push_id_usize(at);
                let state = match (panel.moving(), panel.open) {
                    (false, true) => "open",
                    (false, false) => "closed",
                    (true, true) => "opening",
                    (true, false) => "closing",
                };
                cells(
                    ui,
                    [
                        named.id.clone(),
                        state.to_owned(),
                        format!("{:.2}", panel.fraction()),
                    ],
                );
                // Whatever it needs to open.
                if ui.small_button(if panel.open { "Close" } else { "Open" }) {
                    commands.queue(move |world: &mut World| {
                        if let Some(mut panels) = world.get_mut::<Panels>(entity) {
                            panels.0[at].toggle();
                        }
                    });
                }
                ui.next_column();
            }
            end_table(ui);
        }
        if def.panels.is_empty() {
            ui.text_disabled("Nothing of it opens.");
        }
    }
    if ui.collapsing_header("Seats", TreeNodeFlags::DEFAULT_OPEN) {
        if def.seats.is_empty() {
            ui.text_disabled("It has no seats.");
            return;
        }
        let occupants = near.aboard.map(|(_, occupants)| occupants);
        for (at, seat) in def.seats.iter().enumerate() {
            let taken = occupants.is_some_and(|occupants| !occupants.is_free(at));
            // Without the door.
            if ui.button(format!("Sit in {}", seat.id)) {
                commands.queue(move |world: &mut World| {
                    let mut players = world.query_filtered::<Entity, With<Player>>();
                    if let Ok(who) = players.single(world)
                        && let Err(why) = seat::put_in(world, who, entity, at)
                    {
                        warn!("vehicle: seat: {why}");
                    }
                });
            }
            if taken {
                ui.same_line();
                ui.text("taken");
            }
        }
        if ui.button("Put the player out") {
            commands.queue(|world: &mut World| {
                let mut players = world.query_filtered::<Entity, With<Player>>();
                if let Ok(who) = players.single(world) {
                    seat::eject(world, who);
                }
            });
        }
        if let Some(occupants) = occupants {
            let seated = def
                .seats
                .iter()
                .zip(&occupants.0)
                .filter_map(|(seat, occupant)| {
                    Some(format!("{} {:.0} kg", seat.id, occupant.as_ref()?.mass_kg))
                })
                .collect::<Vec<_>>();
            ui.text(format!(
                "Aboard: {}   {:.0} kg in all",
                if seated.is_empty() {
                    "nobody".to_owned()
                } else {
                    seated.join(", ")
                },
                def.mass_kg + occupants.mass(),
            ));
        }
    }
}

/// The Pose page: every moving part by hand, and the clips.
fn pose_page(
    ui: &Ui,
    panel: &mut Panel,
    near: &mut Near,
    (rigs, players): (&Query<&LevelRig>, &mut Query<&mut AnimationPlayer>),
) {
    let def = near.def;
    if ui.button("Whole pose to rest") && *near.pose != VehiclePose::rest(def) {
        *near.pose = VehiclePose::rest(def);
    }
    if !def.parts.is_empty() && ui.collapsing_header("Parts", TreeNodeFlags::DEFAULT_OPEN) {
        for (part, named) in def.parts.iter().enumerate() {
            let _id = ui.push_id_usize(part);
            let (low, high) = named.range;
            let now = near.pose.parts[part];
            if ui.small_button("Rest") && now != 0.0 {
                near.pose.set_part(def, part, 0.0);
            }
            ui.same_line();
            let mut to = now;
            if ui
                .slider_config(&named.node, low, high)
                .display_format("%.1f")
                .build(&mut to)
                && to != now
            {
                near.pose.set_part(def, part, to);
            }
        }
    }
    if !def.wheels.nodes.is_empty() && ui.collapsing_header("Wheels", TreeNodeFlags::DEFAULT_OPEN) {
        if let Some(controls) = near.controls.as_mut() {
            let now = controls.steer;
            if ui.small_button("Centre") && now != 0.0 {
                controls.steer = 0.0;
            }
            ui.same_line();
            // Left is positive; the slider's right steers right.
            let mut right = -now;
            if ui
                .slider_config("Steer", -1.0, 1.0)
                .display_format("%.2f")
                .build(&mut right)
                && right != -now
            {
                controls.steer = (-right).clamp(-1.0, 1.0);
            }
        }
        let inner = near.pose.steer.iter().fold(0.0f32, |most, &angle| {
            if angle.abs() > most.abs() {
                angle
            } else {
                most
            }
        });
        ui.text(format!("The steered wheel is at {inner:.1} deg"));
        if let Some(gear) = near.gear.as_mut() {
            let now = gear
                .wheels
                .first()
                .map_or(0.0, |wheel| wheel.angle.to_degrees());
            if ui.small_button("Zero") {
                for wheel in &mut gear.wheels {
                    wheel.angle = 0.0;
                }
            }
            ui.same_line();
            // Every wheel turns by what the first is dragged by.
            let mut to = now;
            if Drag::new("Wheel spin")
                .speed(SPIN_SPEED)
                .display_format("%.1f deg")
                .build(ui, &mut to)
                && to != now
            {
                let by = (to - now).to_radians();
                for wheel in &mut gear.wheels {
                    wheel.angle += by;
                }
            }
        }
    }
    if !def.clips.is_empty() && ui.collapsing_header("Clips", TreeNodeFlags::DEFAULT_OPEN) {
        panel.clip = panel.clip.min(def.clips.len() - 1);
        ui.set_next_item_width(240.0);
        ui.combo_simple_string("##clip", &mut panel.clip, &def.clips);
        ui.same_line();
        // Only the full-detail scene has the clips.
        let clips = near
            .lod
            .holder(0)
            .and_then(|holder| rigs.get(holder).ok())
            .and_then(|rig| rig.clips.as_ref());
        if ui.button("Play")
            && let Some(clips) = clips
        {
            clips.play(panel.clip, players);
        }
    }
}

/// The sliders of the fluids' levels and the battery's charge. Says
/// whether one was moved.
pub(super) fn fluids(ui: &Ui, def: &VehicleDef, parts: &mut Mut<Parts>) -> bool {
    let Some(fittings) = &def.fittings else {
        return false;
    };
    let tanks = def.chassis.as_ref().map_or([0.0; 2], |chassis| {
        [chassis.powertrain.tank(0), chassis.powertrain.tank(1)]
    });
    let full = [
        tanks[0],
        tanks[1],
        fittings.fluids.coolant_l,
        fittings.fluids.oil_l,
        100.0,
    ];
    let mut moved = false;
    for (which, (name, written)) in FLUIDS.into_iter().enumerate() {
        let now = match which {
            0 | 1 => parts.fuel[which],
            2 => parts.coolant,
            3 => parts.oil,
            _ => parts.charge * 100.0,
        };
        let mut to = now;
        if !ui
            .slider_config(name, 0.0, full[which])
            .display_format(written)
            .build(&mut to)
            || to == now
        {
            continue;
        }
        let to = to.clamp(0.0, full[which]);
        match which {
            0 | 1 => parts.fuel[which] = to,
            2 => parts.coolant = to,
            3 => parts.oil = to,
            _ => parts.charge = to / 100.0,
        }
        moved = true;
    }
    moved
}

/// The Parts page: what is fitted and what is in the tanks.
fn parts_page(ui: &Ui, commands: &mut Commands, near: &mut Near, waived: bool) {
    let (def, entity) = (near.def, near.entity);
    let (Some(parts), Some(fittings), true) =
        (near.parts.as_mut(), &def.fittings, def.chassis.is_some())
    else {
        ui.text_disabled("The nearest vehicle has no parts to fit.");
        return;
    };
    let mut changed = false;
    for (at, (name, preset)) in PRESETS.iter().enumerate() {
        if at > 0 {
            ui.same_line();
        }
        if ui.button(name) {
            **parts = Parts::new(def, preset);
            changed = true;
            // Complete it has its tools, bare it has none.
            let complete = *preset == Preset::Complete;
            commands.queue(move |world: &mut World| {
                let Some(def) = world.get::<Vehicle>(entity).map(|vehicle| vehicle.def) else {
                    return;
                };
                world.resource_scope(|world, mut items: Mut<Items>| {
                    let def = world.resource::<Definitions>().get(def);
                    let item_defs = world.resource::<ItemDefs>();
                    for place in 0..def.cargo.as_ref().map_or(0, |cargo| cargo.stowage.len()) {
                        set_tool(&mut items, item_defs, def, entity, place, complete);
                    }
                });
            });
        }
    }
    let mut needed = !waived;
    if ui.checkbox("Work on parts needs its tools", &mut needed) {
        commands.queue(move |world: &mut World| {
            world.resource_mut::<ToolsWaived>().0 = !needed;
        });
    }
    // The tools, cans and one of each part.
    if ui.button("Put the kit on the ground") {
        let at = near.place.compute_transform();
        commands.queue(move |world: &mut World| spawn_kit(world, at));
    }
    if ui.collapsing_header("Fluids", TreeNodeFlags::DEFAULT_OPEN) {
        changed |= fluids(ui, def, parts);
    }
    if ui.collapsing_header(
        "Fitted, with no tools and no item",
        TreeNodeFlags::DEFAULT_OPEN,
    ) {
        for (slot, place) in fittings.slots.iter().enumerate() {
            let _id = ui.push_id_usize(slot);
            let mut fitted = parts.slots[slot].is_some();
            if ui.checkbox(&place.id, &mut fitted) {
                parts.set(slot, fitted);
                changed = true;
            }
        }
    }
    if changed {
        commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
    }
}

use crate::vehicle::definition::powertrain::Gear as Top;

/// The nearest vehicle, as the Checks page has it: what it is and the
/// check it has run.
type Checked<'a> = (Entity, &'a VehicleDef, Option<&'a CheckRun>);

/// The Checks page: the test course, the checks, and what the nearest
/// vehicle's check has measured.
fn checks_page(
    ui: &Ui,
    commands: &mut Commands,
    panel: &mut Panel,
    start: &mut ResMut<StartCheck>,
    pieces: &Query<Entity, With<CoursePiece>>,
    (meshes, materials): (&mut Assets<Mesh>, &mut Assets<StandardMaterial>),
    (near, listed, make): (
        Option<Checked>,
        Option<&VehicleDef>,
        Option<crate::vehicle::DefId>,
    ),
) {
    let run = near.and_then(|(.., run)| run);
    let near = near.map(|(entity, def, _)| (entity, def));
    let mut there = !pieces.is_empty();
    if ui.checkbox("Test course", &mut there) {
        if there {
            course::spawn(commands, meshes, materials);
        } else {
            for piece in pieces {
                commands.entity(piece).despawn();
            }
        }
    }
    // The checks, and one more for each gear the vehicle has past the
    // fourth (handoff VT1): the nearest vehicle's, or the spawn list's
    // where there is none.
    let of = near.map(|(_, def)| def).or(listed);
    let top = of
        .and_then(|def| def.chassis.as_ref())
        .map_or(Top::Fourth, |chassis| chassis.powertrain.gearbox.top());
    let checks: Vec<Check> = Check::ALL
        .into_iter()
        .chain((5..=top.number()).map(|gear| Check::GearLimit(Top::numbered(gear))))
        .collect();
    let names: Vec<String> = checks.iter().map(|check| check.name()).collect();
    panel.check = panel.check.min(checks.len() - 1);
    ui.set_next_item_width(280.0);
    ui.combo_simple_string("##check", &mut panel.check, &names);
    ui.same_line();
    if ui.button("Run check") {
        start.check = Some(checks[panel.check]);
        start.on = near.map(|(entity, _)| entity);
        start.make = make;
    }
    ui.text_wrapped(
        "A check is run on the nearest vehicle that can drive, on the course; where there \
         is none, the vehicle chosen on the Vehicles page is made for it.",
    );
    ui.separator();
    let Some(run) = run else {
        ui.text_disabled("The nearest vehicle has run no check.");
        return;
    };
    let state = if run.done { "done" } else { "running" };
    ui.text(format!(
        "Check {} {state}, {:.1} s",
        run.check.name(),
        run.time
    ));
    begin_table(ui, "measured", &["measured", "value"]);
    for (name, value) in &run.values {
        cells(ui, [(*name).to_owned(), format!("{value:.3}")]);
    }
    end_table(ui);
}

/// The Tune page: the numbers of the chassis, a group under each header.
/// Hands back those that were changed, by their place in `tunables`.
fn tune_page(ui: &Ui, panel: &mut Panel, def: &VehicleDef) -> Vec<(usize, f32)> {
    let mut tuned = Vec::new();
    let Some(chassis) = &def.chassis else {
        ui.text_disabled("The nearest vehicle has no chassis.");
        return tuned;
    };
    if ui.button("Write to file") {
        panel.saved = match save::save(def) {
            Ok(()) => format!("written to {}", def.source.display()),
            Err(reason) => format!("not written: {reason}"),
        };
        info!("vehicle: chassis of {} {}", def.id, panel.saved);
    }
    ui.same_line();
    ui.text(&panel.saved);
    let list = tunables(chassis);
    for group in groups(&list) {
        if !ui.collapsing_header(group, TreeNodeFlags::empty()) {
            continue;
        }
        for (at, tunable) in list
            .iter()
            .enumerate()
            .filter(|(_, tunable)| tunable.group == group)
        {
            let _id = ui.push_id_usize(at);
            let now = (tunable.read)(chassis);
            let mut to = now;
            ui.set_next_item_width(160.0);
            // A pixel is a step.
            if Drag::new(tunable.label)
                .speed(tunable.step)
                .range(0.0, TUNE_MOST)
                .display_format(format!("%.{}f", decimals(tunable.step)))
                .build(ui, &mut to)
                && to != now
            {
                tuned.push((at, to.max(0.0)));
            }
        }
    }
    tuned
}

/// The Readouts page: what the nearest vehicle is doing, what was said
/// and what the player looks at.
fn readouts_page(
    ui: &Ui,
    near: Option<&Near>,
    cost: &mut ResMut<StepCost>,
    said: &Said,
    interact: Option<&Interact>,
) {
    match near {
        Some(near) => {
            let (def, controls) = (near.def, near.controls.as_deref());
            if let Some(gear) = near.gear.as_deref()
                && ui.collapsing_header("Body and wheels", TreeNodeFlags::DEFAULT_OPEN)
            {
                readouts::body(ui, def, gear, controls, cost);
            }
            if let (Some((drivetrain, engine, auto)), Some(chassis)) = (near.train, &def.chassis) {
                if ui.collapsing_header("Powertrain", TreeNodeFlags::DEFAULT_OPEN) {
                    // Each battery's place, and what is in it.
                    let batteries: Vec<(String, Option<f32>)> = def
                        .fittings
                        .iter()
                        .flat_map(|fittings| {
                            fittings
                                .roles(crate::vehicle::definition::parts::Role::Battery)
                                .map(|slot| (fittings.slots[slot].name.clone(), slot))
                        })
                        .map(|(name, slot)| {
                            let fit = near
                                .parts
                                .as_deref()
                                .and_then(|parts| parts.slots[slot].as_ref());
                            (name, fit.map(|fit| fit.condition))
                        })
                        .collect();
                    readouts::powertrain(ui, chassis, drivetrain, engine, auto.0, &batteries);
                }
                if let (Some(controls), Some(cab), Some(gear)) =
                    (controls, near.cab, near.gear.as_deref())
                    && ui.collapsing_header("Driver and cab", TreeNodeFlags::empty())
                {
                    readouts::driving(
                        ui,
                        def,
                        chassis,
                        (controls, cab, gear),
                        (drivetrain, auto.0),
                    );
                }
            }
        }
        None => ui.text_disabled("No vehicle"),
    }
    if ui.collapsing_header("What was said", TreeNodeFlags::DEFAULT_OPEN) {
        said.log(ui, "said", SAID_LINES, None);
    }
    if let Some(interact) = interact
        && ui.collapsing_header("Look", TreeNodeFlags::DEFAULT_OPEN)
    {
        readouts::look(ui, interact);
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::IntoSystem;

    use super::*;

    /// What the tab's system reads and what it changes do not clash:
    /// were they to, this is where it would stop.
    #[test]
    fn the_tab_can_have_all_it_asks_for() {
        let mut world = World::new();
        let mut system = IntoSystem::into_system(draw);
        system.initialize(&mut world);
    }

    #[test]
    fn a_number_is_written_with_the_places_of_its_step() {
        assert_eq!(decimals(500.0), 4);
        assert_eq!(decimals(0.25), 4);
        assert_eq!(decimals(0.001), 4);
        assert_eq!(decimals(0.00005), 5);
    }

    #[test]
    fn every_step_of_the_chassis_fits_what_it_is_written_with() {
        let chassis = crate::vehicle::tests::jeep_def().chassis.as_ref().unwrap();
        for tunable in tunables(chassis) {
            let places = decimals(tunable.step) as i32;
            let scaled = tunable.step * 10f32.powi(places);
            assert!(
                (scaled - scaled.round()).abs() < 1e-3 && scaled >= 1.0,
                "{}",
                tunable.label
            );
        }
    }
}
