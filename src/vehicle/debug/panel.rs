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
//! shows what the player's look rests on and is offered. From handoff V5
//! it shows what the driver asks (pedals, wheel, lever, key), the
//! steering's limit and rate at this speed, the automatic clutch, every
//! switch and what the battery gives, sets the lights to each of their
//! states and switches `automatic_clutch_always`; with the dashboard
//! "left alone" the switches and wipers can be posed by hand like any
//! part, to find the poses stored in the data file. Up and down choose
//! a row, left and right change it, Enter does it; Delete puts the row's
//! part back at rest and Backspace the whole pose. It shares the arrow
//! keys with the other debug panels, so only one is open at a time.

use std::fmt::Write;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    core::Settings,
    input::{Actions, OpenPanel},
    inventory::{
        Definitions as ItemDefs, Items,
        defs::Fluid,
        instance::Contents,
        world::{WorldItems, spawn_in_world},
    },
    player::{
        Player,
        carry::{CarryEnded, CarryStarted},
        interact::Interact,
        seat,
    },
    render::MainCamera,
    world::terrain::Heightmap,
};

use super::wear;
use super::{
    super::{
        AutoClutch, Cab, DefId, Definitions, Drivetrain, EngineState, LevelRig, Occupants, Panels,
        Parts, Preset, RunningGear, Vehicle, VehicleControls, VehicleDef, VehicleLod, VehiclePose,
        controls::{
            HandbrakeReleased, HandbrakeSet, HornStarted, HornStopped, IgnitionTurned,
            IndicatorTick, Operate, SwitchClicked, TransferShifted, WiperPass, hands,
            operate_in_world,
        },
        dash::DashTest,
        definition::{
            BodyKind,
            chassis::{Chassis, Tunable, groups, tunables},
            save,
        },
        dynamics::{StepCost, steering},
        parts::{
            JackLowered, JackRaised, PartFitted, PartRemoved, PartWorkEnded, PartWorkStarted,
            PourStarted, PourStopped, SiphonStarted, SiphonStopped, ToolsWaived, WheelOnHub,
        },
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
    /// The settings' `automatic_clutch_always`.
    ClutchAlways,
    /// The lights: off, dim, bright.
    Lights,
    /// The dashboard: live, its needles held along their dials, or left
    /// to be posed by hand.
    Needles,
    /// Makes the nearest vehicle complete or bare.
    Preset,
    /// One of the fittings' slots: its part on or off, with no tools and
    /// no item.
    Slot,
    /// A fluid's level or the battery's charge: the two tanks, the
    /// coolant, the oil, the charge.
    Fluid(usize),
    /// One of the wear's rows (handoff V7, `wear`).
    Wear(usize),
    /// Whether work on parts asks for its tools.
    Tools,
    /// Puts the tools, cans and one of each part on the ground.
    Kit,
    /// Stands the vehicle back on its wheels where it is.
    Upright,
    /// The test course, there or not.
    Course,
    /// Runs a check on the course.
    Check,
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
    /// Which preset and which slot the rows are on.
    preset: usize,
    slot: usize,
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

/// The presets the row offers.
const PRESETS: [(&str, Preset); 2] = [("complete", Preset::Complete), ("bare", Preset::Bare)];

/// The fluid rows: what each is called and the step a press changes it
/// by.
const FLUIDS: [(&str, f32); 5] = [
    ("Left tank", 1.0),
    ("Right tank", 1.0),
    ("Coolant", 1.0),
    ("Oil", 0.5),
    ("Battery", 0.05),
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

/// How many of the powertrain's messages the panel keeps, and for how
/// long, seconds.
const SAID: usize = 5;
const SAID_FOR: f32 = 8.0;

/// What the powertrain last said, newest last, with when.
#[derive(Resource, Default)]
pub(super) struct Said(Vec<(f32, String)>);

/// What can be spawned: every definition in each of its finishes.
#[derive(Resource, Default)]
struct SpawnList(Vec<(DefId, usize)>);

pub(super) fn build(app: &mut App) {
    app.init_resource::<Panel>()
        .init_resource::<SpawnList>()
        .init_resource::<Said>()
        .add_systems(Startup, (spawn_panel, list))
        .add_systems(
            Update,
            (
                toggle_panel,
                steer,
                listen,
                listen_to_cab,
                listen_to_parts,
                show_panel,
            )
                .chain(),
        );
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
            Row::ClutchAlways,
            Row::Lights,
            Row::Needles,
            Row::Upright,
            Row::Course,
            Row::Check,
        ]);
        if def.fittings.is_some() {
            rows.extend([Row::Preset, Row::Slot]);
            rows.extend((0..FLUIDS.len()).map(Row::Fluid));
            if def.wear.is_some() {
                rows.extend((0..wear::ROWS).map(Row::Wear));
            }
            rows.extend([Row::Tools, Row::Kit]);
        }
        rows.push(Row::Group);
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
    said.hear(now, heard);
}

impl Said {
    /// Keeps the newest lines and drops the old.
    pub(super) fn hear(&mut self, now: f32, heard: Vec<String>) {
        let old = self
            .0
            .iter()
            .take_while(|(at, _)| now - at > SAID_FOR)
            .count();
        if old == 0 && heard.is_empty() {
            return;
        }
        self.0.drain(..old);
        self.0.extend(heard.into_iter().map(|line| (now, line)));
        let over = self.0.len().saturating_sub(SAID);
        self.0.drain(..over);
    }
}

/// The readers of the messages of the work on parts and of carrying.
type PartsSaid<'w, 's> = (
    MessageReader<'w, 's, PartWorkStarted>,
    MessageReader<'w, 's, PartWorkEnded>,
    MessageReader<'w, 's, PartFitted>,
    MessageReader<'w, 's, PartRemoved>,
    MessageReader<'w, 's, JackRaised>,
    MessageReader<'w, 's, JackLowered>,
    MessageReader<'w, 's, WheelOnHub>,
    MessageReader<'w, 's, PourStarted>,
    MessageReader<'w, 's, PourStopped>,
    MessageReader<'w, 's, SiphonStarted>,
    MessageReader<'w, 's, SiphonStopped>,
    MessageReader<'w, 's, CarryStarted>,
    MessageReader<'w, 's, CarryEnded>,
);

/// Keeps what the work on parts and the carrying say (handoff V6), for
/// the sounds of handoff V9.
fn listen_to_parts(
    time: Res<Time>,
    mut said: ResMut<Said>,
    (
        mut began,
        mut ended,
        mut fitted,
        mut removed,
        mut raised,
        mut lowered,
        mut on_hub,
        mut pouring,
        mut poured,
        mut siphoning,
        mut siphoned,
        mut carried,
        mut put_down,
    ): PartsSaid,
) {
    let mut heard: Vec<String> = Vec::new();
    heard.extend(
        began
            .read()
            .map(|said| format!("{} work started: {:?}", said.vehicle, said.job)),
    );
    heard.extend(ended.read().map(|said| {
        format!(
            "{} work ended: {:?}, {}",
            said.vehicle,
            said.job,
            if said.done { "done" } else { "given up" }
        )
    }));
    heard.extend(
        fitted
            .read()
            .map(|said| format!("{} part fitted: slot {}", said.vehicle, said.slot)),
    );
    heard.extend(
        removed
            .read()
            .map(|said| format!("{} part removed: slot {}", said.vehicle, said.slot)),
    );
    heard.extend(
        raised
            .read()
            .map(|said| format!("{} jack raised: wheel {}", said.vehicle, said.wheel)),
    );
    heard.extend(
        lowered
            .read()
            .map(|said| format!("{} jack lowered: wheel {}", said.vehicle, said.wheel)),
    );
    heard.extend(
        on_hub
            .read()
            .map(|said| format!("{} wheel on hub: {}", said.vehicle, said.wheel)),
    );
    heard.extend(
        pouring
            .read()
            .map(|said| format!("{} pour started: {:?}", said.vehicle, said.job)),
    );
    heard.extend(
        poured
            .read()
            .map(|said| format!("{} pour stopped: {:?}", said.vehicle, said.job)),
    );
    heard.extend(
        siphoning
            .read()
            .map(|said| format!("{} siphon started: tank {}", said.vehicle, said.tank)),
    );
    heard.extend(
        siphoned
            .read()
            .map(|said| format!("{} siphon stopped: tank {}", said.vehicle, said.tank)),
    );
    heard.extend(
        carried
            .read()
            .map(|said| format!("carry started: {:?}", said.item)),
    );
    heard.extend(
        put_down
            .read()
            .map(|said| format!("carry ended: {:?}", said.item)),
    );
    said.hear(time.elapsed_secs(), heard);
}

/// The readers of the cab's messages.
type CabSaid<'w, 's> = (
    MessageReader<'w, 's, HornStarted>,
    MessageReader<'w, 's, HornStopped>,
    MessageReader<'w, 's, SwitchClicked>,
    MessageReader<'w, 's, IndicatorTick>,
    MessageReader<'w, 's, WiperPass>,
    MessageReader<'w, 's, HandbrakeSet>,
    MessageReader<'w, 's, HandbrakeReleased>,
    MessageReader<'w, 's, IgnitionTurned>,
    MessageReader<'w, 's, TransferShifted>,
);

/// Keeps what the cab says (handoff V5), with the powertrain's. The
/// indicator's ticks and the wipers' passes are counted, not listed:
/// they would crowd everything else out.
fn listen_to_cab(
    time: Res<Time>,
    mut said: ResMut<Said>,
    (
        mut horn_on,
        mut horn_off,
        mut clicked,
        mut ticks,
        mut passes,
        mut set,
        mut released,
        mut turned,
        mut shifted,
    ): CabSaid,
    mut counted: Local<(u32, u32)>,
) {
    let mut heard: Vec<String> = Vec::new();
    heard.extend(
        horn_on
            .read()
            .map(|said| format!("{} horn started", said.vehicle)),
    );
    heard.extend(
        horn_off
            .read()
            .map(|said| format!("{} horn stopped", said.vehicle)),
    );
    heard.extend(
        clicked
            .read()
            .map(|said| format!("{} switch clicked: {:?}", said.vehicle, said.control)),
    );
    heard.extend(
        set.read()
            .map(|said| format!("{} handbrake set", said.vehicle)),
    );
    heard.extend(
        released
            .read()
            .map(|said| format!("{} handbrake released", said.vehicle)),
    );
    heard.extend(
        turned
            .read()
            .map(|said| format!("{} ignition turned to {:?}", said.vehicle, said.to)),
    );
    heard.extend(shifted.read().map(|said| {
        format!(
            "{} transfer shifted: front axle {}, {} range",
            said.vehicle,
            if said.front_drive { "in" } else { "free" },
            if said.low_range { "low" } else { "high" },
        )
    }));
    let mut last = None;
    for tick in ticks.read().filter(|tick| tick.lit) {
        counted.0 += 1;
        last = Some(tick.vehicle);
    }
    for pass in passes.read().filter(|pass| pass.parked) {
        counted.1 += 1;
        last = Some(pass.vehicle);
    }
    if let Some(vehicle) = last {
        heard.push(format!(
            "{vehicle} indicator ticks {}, wiper sweeps {}",
            counted.0, counted.1
        ));
    }
    said.hear(time.elapsed_secs(), heard);
}

/// What the driver asks and what the cab is doing (handoff V5).
fn driving(
    out: &mut String,
    def: &VehicleDef,
    chassis: &Chassis,
    (controls, cab, gear): (&VehicleControls, &Cab, &RunningGear),
    (drivetrain, auto): (&Drivetrain, bool),
) {
    let centres = &def.rig.wheel_centres;
    let (front, rear) = (&chassis.axles[0], &chassis.axles[1]);
    let wheelbase = (centres[rear.left].z - centres[front.left].z).abs();
    let track = (centres[front.right].x - centres[front.left].x).abs();
    let (front_grip, ..) = crate::vehicle::controls::standing(chassis, gear, front);
    let limit = hands::steer_limit(
        &chassis.steering,
        &chassis.controls.steering,
        (gear.speed, front_grip),
        wheelbase,
        track,
    );
    let inner = steering::wheel_angle(
        steering::curvature(&chassis.steering, limit, wheelbase, track),
        wheelbase,
        -0.5 * track,
    );
    // Locks a second: what a step of a second would turn it by.
    let rate = steering::turn_towards(&chassis.steering, 0.0, 1.0, gear.speed, 1.0).min(2.0);
    let on = |on: bool| if on { "on" } else { "off" };
    let _ = writeln!(
        out,
        "Driver: throttle {:.2}  brake {:.2}  clutch {:.2}  steer asked {:>5.2} (is {:>5.2})           lever {}  key {:?}{}",
        controls.throttle,
        controls.brake,
        controls.clutch,
        controls.steer,
        gear.steer,
        controls.gear.name(),
        cab.key,
        if cab.knob.is_some() {
            "  shifter held"
        } else {
            ""
        },
    );
    let _ = writeln!(
        out,
        "Steering: limit {:.2} of lock ({:.1} deg inner wheel), {:.2} locks/s            automatic clutch {} ({:?})",
        limit,
        inner.to_degrees(),
        rate,
        on(auto),
        drivetrain.helper,
    );
    let _ = writeln!(
        out,
        "Switches: handbrake {}  front axle {}  range {}  lights {}  wipers {} ({:.2})           indicator {:?}{}  hazard {}  horn {}",
        on(controls.handbrake),
        if controls.front_drive { "in" } else { "free" },
        if controls.low_range { "low" } else { "high" },
        ["off", "dim", "bright"][usize::from(cab.head).min(2)],
        on(controls.wipers),
        cab.wiper_sweep,
        controls.indicator,
        if cab.turn_lit.0 || cab.turn_lit.1 {
            " lit"
        } else {
            ""
        },
        on(controls.hazard),
        on(cab.horn),
    );
    let electrics = &chassis.powertrain.electrics;
    let _ = writeln!(
        out,
        "Tank {}  choke {:.1}  hand throttle {:.2}  lamps at {:.0} % of full           battery {:+.1} A, {:.1} Ah left",
        if controls.tank == 0 { "left" } else { "right" },
        controls.choke,
        controls.hand_throttle,
        cab.lamp_share * 100.0,
        drivetrain.amps,
        electrics.battery_ah * drivetrain_charge(drivetrain, cab),
    );
}

/// The battery's charge, 0 to 1: the panel's rows have the supplies, the
/// cab's lamps follow them.
fn drivetrain_charge(_: &Drivetrain, cab: &Cab) -> f32 {
    cab.charge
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
    Option<&'a mut Parts>,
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
    (mut panel, mut start, mut needles, mut settings): (
        ResMut<Panel>,
        ResMut<StartCheck>,
        ResMut<DashTest>,
        ResMut<Settings>,
    ),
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
            // The lights to each of their states, through the same
            // function as the switch.
            Row::Lights if press.x != 0 => {
                let now = vehicles
                    .get(entity)
                    .ok()
                    .and_then(|(.., controls, _, _)| controls)
                    .map_or(0, |controls| {
                        i32::from(controls.lights)
                            + i32::from(controls.lights && controls.high_beam)
                    });
                let to = (now + press.x).clamp(0, 2) as u8;
                commands.queue(move |world: &mut World| {
                    let _ = operate_in_world(world, entity, Operate::LightsTo(to));
                });
            }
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
        Row::ClutchAlways if accept || press.x != 0 => {
            let controls = &mut settings.controls;
            controls.automatic_clutch_always = !controls.automatic_clutch_always;
        }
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
    let Ok((_, vehicle, place, mut lod, mut pose, mut controls, mut gear, parts)) =
        vehicles.get_mut(entity)
    else {
        return;
    };
    if let (Some(mut parts), Some(fittings)) = (parts, &defs.get(vehicle.def).fittings) {
        let def = defs.get(vehicle.def);
        let tank = def
            .chassis
            .as_ref()
            .map_or(0.0, |chassis| chassis.powertrain.fuel.tank_l);
        let mut changed = true;
        match row {
            Row::Preset if press.x != 0 => {
                panel.preset = cycle(panel.preset, press.x, PRESETS.len());
                changed = false;
            }
            Row::Preset if accept => *parts = Parts::new(def, &PRESETS[panel.preset].1),
            Row::Slot if press.x != 0 => {
                panel.slot = cycle(panel.slot, press.x, fittings.slots.len());
                changed = false;
            }
            Row::Slot if accept => {
                let fitted = parts.slots[panel.slot].is_some();
                parts.set(panel.slot, !fitted);
            }
            Row::Fluid(which) if press.x != 0 => {
                let (level, full) = match which {
                    0 => (&mut parts.fuel[0], tank),
                    1 => (&mut parts.fuel[1], tank),
                    2 => (&mut parts.coolant, fittings.fluids.coolant_l),
                    3 => (&mut parts.oil, fittings.fluids.oil_l),
                    _ => (&mut parts.charge, 1.0),
                };
                let step = FLUIDS[which].1;
                // Whole steps, and the ends exactly.
                let steps = (*level / step).round() + turn;
                *level = (steps * step).clamp(0.0, full);
            }
            _ => changed = false,
        }
        if changed {
            commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
        }
    }
    if let Row::Wear(which) = row
        && (accept || press.x != 0)
    {
        let slot = panel.slot;
        commands.queue(move |world: &mut World| {
            wear::press(world, entity, which, (turn, accept), slot);
        });
    }
    match row {
        Row::Tools if accept || press.x != 0 => commands.queue(|world: &mut World| {
            let mut waived = world.resource_mut::<ToolsWaived>();
            waived.0 = !waived.0;
        }),
        Row::Kit if accept => {
            let at = place.compute_transform();
            commands.queue(move |world: &mut World| spawn_kit(world, at));
        }
        _ => {}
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
    Option<&'a Cab>,
    Option<&'a Parts>,
);

/// The player's look.
type Looking<'a> = (Entity, &'a Interact);
/// What is open and who is in.
type Aboard<'a> = (&'a Panels, &'a Occupants);

/// What else the panel shows.
type Besides<'w> = (
    Res<'w, DashTest>,
    Res<'w, Said>,
    Res<'w, Settings>,
    Res<'w, ToolsWaived>,
    Res<'w, wear::WearPanel>,
);

#[allow(clippy::too_many_arguments)]
fn show_panel(
    open: Res<OpenPanel>,
    list: Res<SpawnList>,
    defs: Res<Definitions>,
    state: Res<Panel>,
    (needles, said, settings, waived, worn): Besides,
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
                        "on: the nearest vehicle is driven by the driving keys, as from\n    \
                         its seat. Off for a vehicle with someone in its driving seat."
                    } else {
                        "off"
                    }
                );
            }
            (Row::ClutchAlways, _) => {
                let _ = write!(
                    out,
                    "Automatic clutch always {}",
                    if settings.controls.automatic_clutch_always {
                        "on"
                    } else {
                        "off: only while the shifter is held"
                    }
                );
            }
            (Row::Lights, _) => out.push_str("Lights          < off | dim | bright >"),
            (Row::Needles, _) => {
                let mode = NEEDLES
                    .iter()
                    .find(|(mode, _)| *mode == *needles)
                    .map_or("", |(_, name)| name);
                let _ = write!(out, "Dashboard       {mode}");
            }
            (Row::Preset, _) => {
                let _ = write!(out, "Make it         {}", PRESETS[state.preset].0);
            }
            (Row::Slot, Some(((.., Some(parts)), _))) => {
                let slot = def
                    .and_then(|def| def.fittings.as_ref())
                    .and_then(|fittings| fittings.slots.get(state.slot));
                let fitted = parts.slots.get(state.slot).is_some_and(Option::is_some);
                let _ = write!(
                    out,
                    "Part            {} {}",
                    slot.map_or("", |slot| slot.id.as_str()),
                    if fitted { "fitted" } else { "off" }
                );
            }
            (Row::Fluid(which), Some(((.., Some(parts)), _))) => {
                let (name, _) = FLUIDS[which];
                let _ = match which {
                    0 | 1 => write!(out, "{name:<15} {:.1} L", parts.fuel[which]),
                    2 => write!(out, "{name:<15} {:.1} L", parts.coolant),
                    3 => write!(out, "{name:<15} {:.1} L", parts.oil),
                    _ => write!(out, "{name:<15} {:.0}%", parts.charge * 100.0),
                };
            }
            (Row::Wear(which), Some(((.., Some(parts)), _))) => {
                if let Some(def) = def {
                    out.push_str(&wear::line(which, def, parts, &worn, state.slot));
                }
            }
            (Row::Tools, _) => {
                let _ = write!(
                    out,
                    "Tools           {}",
                    if waived.0 { "not asked for" } else { "needed" }
                );
            }
            (Row::Kit, _) => out.push_str("Put the kit on the ground"),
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
            Some((
                (entity, vehicle, _, lod, _, asleep, gear, controls, run, train, cab, _),
                distance,
            )),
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
                if let (Some(controls), Some(cab), Some(gear)) = (controls, cab, gear) {
                    driving(
                        &mut out,
                        def,
                        chassis,
                        (controls, cab, gear),
                        (drivetrain, auto.0),
                    );
                }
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
