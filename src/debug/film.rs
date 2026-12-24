/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Films the player doing what a script says, for the videos under
//! `docs/screenshots/`: a capture run (`debug::capture`) that presses the
//! player's keys at set times and saves every frame.
//!
//! `WORMWOOD_FILM=<directory>` (with `WORMWOOD_CAPTURE` set, whose window,
//! time of day, weather and quality apply) starts the film once the
//! capture's warm-up is over, saves each frame as `<directory>/NNNNN.png`
//! and ends the run when the script does. Time is stepped a fixed amount
//! a frame (`WORMWOOD_FILM_FPS`, default 30), so the film runs at its
//! true speed however long a frame takes to save.
//! `tools/film/encode.py` turns the frames into a video.
//!
//! `WORMWOOD_FILM_SCRIPT=<file>`: one command a line, `<seconds> <command>`,
//! in order of time; `#` starts a comment.
//!
//! - `move <right> <forward>`: hold the movement keys (-1 to 1 each)
//! - `sprint <0|1>`: hold or let go of sprint
//! - `jump`, `crouch` (a tap), `prone`, `walk`, `interact`, `inventory`:
//!   press that key
//! - `quick <1 to 0>`: press that Quick Use key
//! - `vitals`: open or close the vitals panel (F9)
//! - `vehicles`: open or close the vehicle panel (F10)
//! - `panel <up|down|left|right|enter|delete|backspace>`: press that key
//!   of the open debug panel
//! - `leap <metres>`: a jump that high, for a fall the level ground does
//!   not offer
//! - `scroll <notches>`: turn the wheel with the crouch key held
//! - `wheel <notches>`: turn the bare wheel (the selector's highlight; in
//!   the view round a vehicle, the camera's distance)
//! - `hold_interact <seconds>`: hold the interact key that long (in a
//!   seat a hold gets out, where `interact` is a tap)
//! - `hud <seconds>`: hold the check HUD key that long (a tap shows the
//!   hidden parts for a while; a hold keeps them)
//! - `view`: press the view key (in a seat: out of it and back)
//! - `seat <name|out>`: put the player in that seat of the nearest
//!   vehicle without the door, or out of the seat they are in
//! - `stand <x> <z>`: stand the player on the ground at that place in
//!   the nearest vehicle's own frame (metres: +X its right, +Z behind it)
//! - `aim <x> <y> <z>`: turn the view to that point of the nearest
//!   vehicle, in its own frame, from on foot or from a seat
//! - `aim <name>`: turn the view to that part of the nearest vehicle as
//!   it is posed: the middle of a collision shape, or a node's origin
//! - `wall <x> <z> <yaw> <length> <height>`: stand a plain wall by the
//!   nearest vehicle, in its own frame (0.3 m thick, `length` along the
//!   wall's own X turned `yaw` degrees, centred on the place): something
//!   for a door to open against, an exit to be blocked by and a camera
//!   to be kept out of
//! - `look <azimuth> <pitch> [seconds]`: turn the view there (degrees,
//!   azimuth clockwise from north), over that long. In a seat the
//!   azimuth is from the way the seat faces; in the view round a vehicle
//!   it is from the vehicle's heading and the pitch is the camera's
//! - `check <name> [seconds]`: start that vehicle check on the debug
//!   course (`vehicle::debug::checks`), with the first vehicle on wheels
//!   there is, after holding it at the check's start for that long
//! - `course <x> <z> <yaw>`: stand the first vehicle on wheels on the
//!   debug course (spawning it) at that place of it (metres; the pad is
//!   60 m wide about x 0 from z 60 to z -700, the strip is along x -44),
//!   turned `yaw` degrees from -Z, stopped, cold, handbrake on
//! - `drive <right> <forward> [brake] [gear]`: hold the first vehicle's
//!   steering (-1 to 1), throttle and brake (0 to 1 each) there with that
//!   gear's lever (r, n, 1 to 4; first if none is given), as the debug
//!   drive's keys would. The key is on, the starter is held until the
//!   engine runs and the automatic clutch works the clutch. From then
//!   on the script has the controls and the driving keys do nothing
//! - `set <handbrake|front|low|lights|high_beam|key|starter|tank> <0|1>`:
//!   that lever or switch of the vehicle `drive` holds
//! - `keys <right> <forward> [brake] [clutch]`: hold the driving keys of
//!   whoever is at the wheel (the player in the driving seat, or the
//!   debug drive): the steering keys (-1 left, 1 right, 0 neither), the
//!   throttle, brake and clutch keys (0 or 1 each). Unlike `drive` this
//!   goes through the keys, so the pedals' and the wheel's rates apply
//! - `tap <handbrake|lights|wipers|left|right|front|range|ignition>`:
//!   press that driving key
//! - `hold <ignition|horn|shifter|clutch> <0|1>`: hold that driving key
//!   or let it go (the ignition key held is the starter)
//! - `shift <r|n|1 to 4>`: hold the shifter key and move the mouse to walk
//!   the knob along the gate to that gear, then let the key go
//! - `drag <r|n|1 to 4>`: the same with the mouse dragged straight
//!   towards that gear, across the gate's walls
//! - `clutch_always <0|1>`: the setting `automatic_clutch_always`
//! - `automatic <0|1>`: the setting `automatic_gearbox`
//! - `use <ignition|lights|wipers|hazard|tank_l|tank_r|choke|throttle>`:
//!   works that control of the first vehicle as F on it would (for a
//!   camera that F cannot be aimed from)
//! - `battery <percent>`: the charge of the first vehicle's battery
//! - `heat <celsius>`: the temperature of the first vehicle's coolant
//! - `kit`: put the tools, a can of each fluid and one of each part on
//!   the ground beside the nearest vehicle (the F10 panel's kit)
//! - `give <item> [petrol|water|oil]`: hand the player a new item of
//!   that id, a can full of that: into both hands if it is carried so
//!   and they are empty, else into a pocket or the pack
//! - `tools <0|1>`: whether work on parts asks for its tools
//! - `near <item>`: stand the player by the nearest thing of that id
//!   lying in the world, on the side they came from, looking at it
//!   (things fall and roll, so a script cannot know where one lies)
//! - `gear <command>`: a command for the Gear screen, as its own
//!   scripts have them (`debug::gear`): `gear open`, `gear at <ID>
//!   carried`, `gear down`, `gear pointer 900 400 0.5`, `gear up`
//! - `fluid <left|right|coolant|oil> <litres>`: what is in the nearest
//!   vehicle's tank, radiator or engine
//! - `part <slot> <0|1>`: that part of the nearest vehicle fitted or
//!   gone, without the work
//! - `open <panel> <0|1>`: a door, lid or the windshield of the nearest
//!   vehicle open or closed, whatever it needs (as the F10 panel does)
//! - `dash <live|low|half|high|free>`: what the dashboards show
//!   (`vehicle::dash::DashTest`)
//! - `watch <right> <up> <back>`: film the checked vehicle from a camera
//!   that keeps that offset from it (metres, along the course's axes:
//!   right is +X, back is +Z) and follows its height loosely; it films a
//!   vehicle that `drive` holds the same way
//! - `tripod <x> <y> <z>`: film the checked vehicle from a camera standing
//!   at that place on the course, turning to keep it in view
//! - `cab <x> <y> <z> <to x> <to y> <to z>`: film from a camera fixed to
//!   the vehicle at that place in its own frame (metres: +X its right, +Y
//!   up, -Z ahead), looking at that point of it: the dashboard, the
//!   levers, the pedals
//! - `cab <seat>`: film from a camera fixed to the vehicle where the eyes
//!   of someone in that seat are, looking the way the seat faces
//! - `end_checked <seconds>`: the film is over that long after the check
//!   is
//! - `end`: the film is over
//!
//! `WORMWOOD_FILM_CAMERA=<right>,<up>,<back>` films from a free camera
//! that keeps that offset from the player's feet (metres, in the frame of
//! the view at the start) and looks at the body; without it the film is
//! in first person. `WORMWOOD_FILM_OVERLAY=1` keeps the F3 overlay in the
//! picture.

use std::{path::PathBuf, time::Duration};

use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    time::TimeUpdateStrategy,
    transform::TransformSystems,
};

use super::{gear::GearCommand, overlay::DebugOverlay, profile::FrameReport};
use crate::{
    core::Settings,
    input::{Actions, VehicleActions},
    inventory::{
        Definitions as ItemDefs, Items,
        actions::receive,
        defs::Fluid,
        instance::{Contents, Holder, Location},
        storage::Ground,
        world::WorldItem,
    },
    player::{CameraMode, Movement, Player, PlayerCamera, PlayerLook, Puppet, seat::Seated},
    vehicle::{
        AtTheWheel, AutoClutch, Cab, Definitions, EngineState, Panels, Parts, RunningGear, Vehicle,
        VehicleControls, VehiclePose,
        access::seat_frame,
        controls::{
            HornStarted, IgnitionTurned, Operate, SwitchClicked, TransferShifted, gate,
            operate_in_world,
        },
        dash::DashTest,
        debug::{
            checks::{Check, CheckRun, Staged, StartCheck, put_on_course},
            course::COURSE_ORIGIN,
            panel::spawn_kit,
        },
        definition::Shape,
        definition::powertrain::Gear,
        parts::ToolsWaived,
        powertrain::{EngineStalled, EngineStarted, EngineStopped, GearGrind},
    },
    world::terrain::Heightmap,
};

const FILM_ENV_VAR: &str = "WORMWOOD_FILM";
const SCRIPT_ENV_VAR: &str = "WORMWOOD_FILM_SCRIPT";
const FPS_ENV_VAR: &str = "WORMWOOD_FILM_FPS";
const CAMERA_ENV_VAR: &str = "WORMWOOD_FILM_CAMERA";
const OVERLAY_ENV_VAR: &str = "WORMWOOD_FILM_OVERLAY";

/// How high above the feet the free camera looks, metres.
const LOOK_AT_HEIGHT: f32 = 0.9;
/// Seconds the vehicle camera takes to follow a change of height.
const WATCH_HEIGHT_S: f32 = 0.8;
/// Real seconds between the player appearing and the film starting: the
/// body's textures are still arriving when it first shows.
const SETTLE_S: f32 = 12.0;
/// Frames stepped, unfilmed, before the script starts.
const LEAD_IN_FRAMES: usize = 90;
/// Seconds between the lines the log has of a driven vehicle.
const LOG_EVERY_S: f32 = 0.25;
/// Seconds a tap of the ignition key holds it.
const KEY_TAP_S: f32 = 0.1;
/// How fast the hand moves the gear lever's knob, degrees of lean a
/// second, how long the shifter key is held once the knob is there, and
/// when a shift that is going nowhere is given up, seconds.
const SHIFT_HAND: f32 = 35.0;
const SHIFT_DWELL_S: f32 = 0.6;
const SHIFT_GIVEN_UP_S: f32 = 3.0;
/// Frames to wait for the last pictures to be written before giving up.
const SAVE_TIMEOUT_FRAMES: usize = 600;

/// A lever or switch a script sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Switch {
    Handbrake,
    Front,
    Low,
    Lights,
    HighBeam,
    Key,
    Starter,
    Tank,
}

/// A driving key a script presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tap {
    Handbrake,
    Lights,
    Wipers,
    Left,
    Right,
    Front,
    Range,
    Ignition,
}

/// A driving key a script holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Ignition,
    Horn,
    Shifter,
    Clutch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Move(Vec2),
    Sprint(bool),
    Jump,
    Leap(f32),
    Crouch,
    Prone,
    Walk,
    Interact,
    Inventory,
    Quick(u8),
    Vitals,
    Vehicles,
    Panel(Press),
    Scroll(f32),
    Wheel(f32),
    HoldInteract(f32),
    Hud(f32),
    View,
    /// A seat by name, or out.
    Seat(Option<&'static str>),
    Stand(Vec2),
    Wall([f32; 5]),
    Aim(Vec3),
    AimAt(&'static str),
    CabSeat(&'static str),
    Check(Check, f32),
    Course([f32; 3]),
    Drive(Vec2, f32, Gear),
    Set(Switch, bool),
    /// Steering (right positive), throttle, brake, clutch keys.
    Keys(f32, bool, bool, bool),
    Tap(Tap),
    Hold(Hold, bool),
    Shift(Gear),
    Drag(Gear),
    Heat(f32),
    Automatic(bool),
    ClutchAlways(bool),
    Use(Operate),
    Battery(f32),
    Kit,
    Give(&'static str, Option<Fluid>),
    Tools(bool),
    Near(&'static str),
    Gear(&'static str),
    Fluid(usize, f32),
    Part(&'static str, bool),
    Open(&'static str, bool),
    Dash(DashTest),
    Watch(Vec3),
    Tripod(Vec3),
    Cab(Vec3, Vec3),
    EndChecked(f32),
    Look {
        azimuth: f32,
        pitch: f32,
        seconds: f32,
    },
    End,
}

/// A key of the debug panels.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Axis(IVec2),
    Accept,
    Clear,
    ClearAll,
}

/// Where the camera that films a checked vehicle is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Watch {
    /// Right, up, back from the vehicle.
    Beside(Vec3),
    /// A place on the course.
    Tripod(Vec3),
    /// Fixed to the vehicle: where, and the point looked at, both in its
    /// own frame.
    Cab(Vec3, Vec3),
    /// Fixed to the vehicle at the eyes of a seat.
    Seat(&'static str),
}

/// A film being made.
#[derive(Resource, Debug)]
pub(super) struct Film {
    directory: PathBuf,
    /// Seconds a frame.
    step: f32,
    script: Vec<(f32, Command)>,
    /// Right, up, back from the player's feet.
    camera: Option<Vec3>,
    /// What the script holds a vehicle's controls at.
    drive: Option<VehicleControls>,
    /// The film works the starter and the clutch for `drive`.
    crank: bool,
    /// The driving keys the script holds.
    keys: VehicleActions,
    /// The ignition key is held until then, for a tap.
    key_until: Option<f32>,
    /// The gear the mouse is walking the knob to, since when, and when
    /// it got there.
    shift: Option<(Gear, f32, Option<f32>)>,
    /// The hand goes straight for the gear, not along the gate.
    straight: bool,
    /// How the checked vehicle is filmed, once a script says.
    watch: Option<Watch>,
    /// The height the vehicle camera has followed to.
    watch_height: Option<f32>,
    /// Seconds after the check that the film ends, and when the check was
    /// seen to be over.
    end_checked: Option<f32>,
    checked_at: Option<f32>,
    overlay: bool,
    /// The next command to run.
    next: usize,
    /// Seconds into the film; `None` until it starts.
    at: Option<f32>,
    /// The height of a jump as the game has it, while a leap has changed
    /// it.
    jump_height: Option<f32>,
    /// The yaw the camera's offset is measured from.
    start_yaw: f32,
    held: Vec2,
    sprint: bool,
    /// The interact key is held until then.
    interact_until: Option<f32>,
    /// When the check HUD key is let go.
    hud_until: Option<f32>,
    /// A turn of the view under way: from, to (yaw, pitch), started, how
    /// long.
    turn: Option<(Vec2, Vec2, f32, f32)>,
    ended: bool,
    asked: usize,
    saved: usize,
    waited: usize,
    /// Frames stepped before the first picture.
    led_in: usize,
}

fn parse(text: &str) -> Vec<(f32, Command)> {
    let number = |word: Option<&str>, line: &str| -> f32 {
        word.and_then(|word| word.parse().ok())
            .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: a number is missing in {line:?}"))
    };
    let mut script = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut words = line.split_whitespace();
        let at = number(words.next(), line);
        let command = match words.next() {
            Some("move") => Command::Move(Vec2::new(
                number(words.next(), line),
                number(words.next(), line),
            )),
            Some("sprint") => Command::Sprint(number(words.next(), line) != 0.0),
            Some("jump") => Command::Jump,
            Some("leap") => Command::Leap(number(words.next(), line)),
            Some("crouch") => Command::Crouch,
            Some("prone") => Command::Prone,
            Some("walk") => Command::Walk,
            Some("interact") => Command::Interact,
            Some("inventory") => Command::Inventory,
            // Key `1` is slot 0, key `0` slot 9.
            Some("quick") => Command::Quick((number(words.next(), line) as u8 + 9) % 10),
            Some("vitals") => Command::Vitals,
            Some("vehicles") => Command::Vehicles,
            Some("panel") => Command::Panel(match words.next() {
                Some("up") => Press::Axis(IVec2::Y),
                Some("down") => Press::Axis(IVec2::NEG_Y),
                Some("left") => Press::Axis(IVec2::NEG_X),
                Some("right") => Press::Axis(IVec2::X),
                Some("enter") => Press::Accept,
                Some("delete") => Press::Clear,
                Some("backspace") => Press::ClearAll,
                _ => panic!("{SCRIPT_ENV_VAR}: no such panel key in {line:?}"),
            }),
            Some("scroll") => Command::Scroll(number(words.next(), line)),
            Some("wheel") => Command::Wheel(number(words.next(), line)),
            Some("hold_interact") => Command::HoldInteract(number(words.next(), line)),
            Some("hud") => Command::Hud(number(words.next(), line)),
            Some("view") => Command::View,
            Some("stand") => Command::Stand(Vec2::new(
                number(words.next(), line),
                number(words.next(), line),
            )),
            Some("wall") => Command::Wall(std::array::from_fn(|_| number(words.next(), line))),
            Some("aim") => {
                let rest: Vec<&str> = words.by_ref().collect();
                match rest[..] {
                    [name] if name.parse::<f32>().is_err() => {
                        Command::AimAt(name.to_owned().leak())
                    }
                    _ => {
                        let mut numbers = rest.into_iter();
                        Command::Aim(Vec3::new(
                            number(numbers.next(), line),
                            number(numbers.next(), line),
                            number(numbers.next(), line),
                        ))
                    }
                }
            }
            Some("seat") => Command::Seat(match words.next() {
                Some("out") => None,
                Some(name) => Some(name.to_owned().leak()),
                None => panic!("{SCRIPT_ENV_VAR}: which seat in {line:?}"),
            }),
            Some("check") => Command::Check(
                words
                    .next()
                    .and_then(Check::parse)
                    .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: no such check in {line:?}")),
                words.next().map_or(0.0, |held| number(Some(held), line)),
            ),
            Some("course") => Command::Course(std::array::from_fn(|_| number(words.next(), line))),
            Some("drive") => Command::Drive(
                Vec2::new(number(words.next(), line), number(words.next(), line)),
                words.next().map_or(0.0, |brake| number(Some(brake), line)),
                words.next().map_or(Gear::First, |name| {
                    Gear::ALL
                        .into_iter()
                        .find(|gear| gear.name().eq_ignore_ascii_case(name))
                        .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: no such gear in {line:?}"))
                }),
            ),
            Some("set") => Command::Set(
                match words.next() {
                    Some("handbrake") => Switch::Handbrake,
                    Some("front") => Switch::Front,
                    Some("low") => Switch::Low,
                    Some("lights") => Switch::Lights,
                    Some("high_beam") => Switch::HighBeam,
                    Some("key") => Switch::Key,
                    Some("starter") => Switch::Starter,
                    Some("tank") => Switch::Tank,
                    _ => panic!("{SCRIPT_ENV_VAR}: no such switch in {line:?}"),
                },
                number(words.next(), line) != 0.0,
            ),
            Some("keys") => Command::Keys(
                number(words.next(), line),
                number(words.next(), line) > 0.0,
                words
                    .next()
                    .is_some_and(|word| number(Some(word), line) > 0.0),
                words
                    .next()
                    .is_some_and(|word| number(Some(word), line) > 0.0),
            ),
            Some("tap") => Command::Tap(match words.next() {
                Some("handbrake") => Tap::Handbrake,
                Some("lights") => Tap::Lights,
                Some("wipers") => Tap::Wipers,
                Some("left") => Tap::Left,
                Some("right") => Tap::Right,
                Some("front") => Tap::Front,
                Some("range") => Tap::Range,
                Some("ignition") => Tap::Ignition,
                _ => panic!("{SCRIPT_ENV_VAR}: no such driving key in {line:?}"),
            }),
            Some("hold") => Command::Hold(
                match words.next() {
                    Some("ignition") => Hold::Ignition,
                    Some("horn") => Hold::Horn,
                    Some("shifter") => Hold::Shifter,
                    Some("clutch") => Hold::Clutch,
                    _ => panic!("{SCRIPT_ENV_VAR}: no such driving key in {line:?}"),
                },
                number(words.next(), line) != 0.0,
            ),
            Some("shift") => Command::Shift(
                words
                    .next()
                    .and_then(|name| {
                        Gear::ALL
                            .into_iter()
                            .find(|gear| gear.name().eq_ignore_ascii_case(name))
                    })
                    .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: no such gear in {line:?}")),
            ),
            Some("drag") => Command::Drag(
                words
                    .next()
                    .and_then(|name| {
                        Gear::ALL
                            .into_iter()
                            .find(|gear| gear.name().eq_ignore_ascii_case(name))
                    })
                    .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: no such gear in {line:?}")),
            ),
            Some("automatic") => Command::Automatic(number(words.next(), line) != 0.0),
            Some("clutch_always") => Command::ClutchAlways(number(words.next(), line) != 0.0),
            Some("use") => Command::Use(match words.next() {
                Some("ignition") => Operate::Ignition,
                Some("lights") => Operate::Lights,
                Some("wipers") => Operate::Wipers,
                Some("hazard") => Operate::Hazard,
                Some("tank_l") => Operate::Tank(0),
                Some("tank_r") => Operate::Tank(1),
                Some("choke") => Operate::Choke,
                Some("throttle") => Operate::HandThrottle,
                _ => panic!("{SCRIPT_ENV_VAR}: no such control in {line:?}"),
            }),
            Some("battery") => Command::Battery(number(words.next(), line) / 100.0),
            Some("heat") => Command::Heat(number(words.next(), line)),
            Some("kit") => Command::Kit,
            Some("give") => Command::Give(
                words
                    .next()
                    .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: which item in {line:?}"))
                    .to_owned()
                    .leak(),
                match words.next() {
                    None => None,
                    Some("petrol") => Some(Fluid::Petrol),
                    Some("water") => Some(Fluid::Water),
                    Some("oil") => Some(Fluid::Oil),
                    _ => panic!("{SCRIPT_ENV_VAR}: no such fluid in {line:?}"),
                },
            ),
            Some("tools") => Command::Tools(number(words.next(), line) != 0.0),
            Some("near") => Command::Near(
                words
                    .next()
                    .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: which item in {line:?}"))
                    .to_owned()
                    .leak(),
            ),
            Some("gear") => Command::Gear(words.collect::<Vec<_>>().join(" ").leak()),
            Some("fluid") => Command::Fluid(
                match words.next() {
                    Some("left") => 0,
                    Some("right") => 1,
                    Some("coolant") => 2,
                    Some("oil") => 3,
                    _ => panic!("{SCRIPT_ENV_VAR}: no such fluid in {line:?}"),
                },
                number(words.next(), line),
            ),
            Some("part") => Command::Part(
                words
                    .next()
                    .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: which slot in {line:?}"))
                    .to_owned()
                    .leak(),
                number(words.next(), line) != 0.0,
            ),
            Some("open") => Command::Open(
                words
                    .next()
                    .unwrap_or_else(|| panic!("{SCRIPT_ENV_VAR}: which panel in {line:?}"))
                    .to_owned()
                    .leak(),
                number(words.next(), line) != 0.0,
            ),
            Some("dash") => Command::Dash(match words.next() {
                Some("live") => DashTest::Live,
                Some("low") => DashTest::At(0.0),
                Some("half") => DashTest::At(0.5),
                Some("high") => DashTest::At(1.0),
                Some("free") => DashTest::Free,
                _ => panic!("{SCRIPT_ENV_VAR}: no such dashboard mode in {line:?}"),
            }),
            Some("watch") => Command::Watch(Vec3::new(
                number(words.next(), line),
                number(words.next(), line),
                number(words.next(), line),
            )),
            Some("tripod") => Command::Tripod(Vec3::new(
                number(words.next(), line),
                number(words.next(), line),
                number(words.next(), line),
            )),
            Some("cab") => {
                let rest: Vec<&str> = words.by_ref().collect();
                match rest[..] {
                    [seat] if seat.parse::<f32>().is_err() => {
                        Command::CabSeat(seat.to_owned().leak())
                    }
                    _ => {
                        let mut numbers = rest.into_iter();
                        let mut three = || {
                            Vec3::new(
                                number(numbers.next(), line),
                                number(numbers.next(), line),
                                number(numbers.next(), line),
                            )
                        };
                        Command::Cab(three(), three())
                    }
                }
            }
            Some("end_checked") => Command::EndChecked(number(words.next(), line)),
            Some("look") => Command::Look {
                azimuth: number(words.next(), line),
                pitch: number(words.next(), line),
                seconds: words.next().map_or(0.0, |word| number(Some(word), line)),
            },
            Some("end") => Command::End,
            _ => panic!("{SCRIPT_ENV_VAR}: no such command in {line:?}"),
        };
        assert!(
            script.last().is_none_or(|(last, _)| *last <= at),
            "{SCRIPT_ENV_VAR}: {line:?} is out of order"
        );
        script.push((at, command));
    }
    assert!(
        matches!(script.last(), Some((_, Command::End))),
        "{SCRIPT_ENV_VAR}: the script must finish with `end`"
    );
    script
}

/// Reads the film's settings, if a film is asked for.
pub(super) fn from_env() -> Option<Film> {
    let directory = PathBuf::from(std::env::var_os(FILM_ENV_VAR)?);
    std::fs::create_dir_all(&directory)
        .unwrap_or_else(|error| panic!("{FILM_ENV_VAR}: {}: {error}", directory.display()));
    let path = std::env::var_os(SCRIPT_ENV_VAR)
        .unwrap_or_else(|| panic!("{FILM_ENV_VAR} needs {SCRIPT_ENV_VAR}"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{SCRIPT_ENV_VAR}: {}: {error}", path.display()));
    let fps = std::env::var(FPS_ENV_VAR).map_or(30.0, |fps| {
        fps.trim()
            .parse::<f32>()
            .ok()
            .filter(|fps| *fps > 0.0)
            .unwrap_or_else(|| panic!("{FPS_ENV_VAR} must be frames a second, got {fps:?}"))
    });
    let camera = std::env::var(CAMERA_ENV_VAR).ok().map(|camera| {
        let parts: Vec<f32> = camera
            .split(',')
            .map(|part| part.trim().parse::<f32>())
            .collect::<Result<_, _>>()
            .unwrap_or_else(|_| panic!("{CAMERA_ENV_VAR}: numbers expected, got {camera:?}"));
        match parts[..] {
            [right, up, back] => Vec3::new(right, up, back),
            _ => panic!("{CAMERA_ENV_VAR} must be <right>,<up>,<back>, got {camera:?}"),
        }
    });
    Some(Film {
        directory,
        step: 1.0 / fps,
        script: parse(&text),
        camera,
        drive: None,
        crank: false,
        keys: VehicleActions::default(),
        key_until: None,
        shift: None,
        straight: false,
        watch: None,
        watch_height: None,
        end_checked: None,
        checked_at: None,
        overlay: std::env::var_os(OVERLAY_ENV_VAR).is_some(),
        next: 0,
        at: None,
        jump_height: None,
        start_yaw: 0.0,
        held: Vec2::ZERO,
        sprint: false,
        interact_until: None,
        hud_until: None,
        turn: None,
        ended: false,
        asked: 0,
        saved: 0,
        waited: 0,
        led_in: 0,
    })
}

/// Adds the film to a capture run; `warmed_up` says when the capture's
/// warm-up is over.
pub(super) fn build<M>(app: &mut App, film: Film, warmed_up: impl SystemCondition<M>) {
    app.insert_resource(film)
        .add_systems(Last, (start.run_if(warmed_up), roll).chain())
        .add_systems(
            PostUpdate,
            (follow.before(TransformSystems::Propagate), hear, weigh),
        );
}

/// Writes a vehicle body's mass, as the physics has it, to the log when
/// it changes: what is fitted and poured in is checked against it.
fn weigh(
    film: Res<Film>,
    bodies: Query<
        &avian3d::prelude::ComputedMass,
        (With<Vehicle>, Changed<avian3d::prelude::ComputedMass>),
    >,
) {
    let Some(at) = film.at else {
        return;
    };
    for mass in &bodies {
        info!("film: {at:.2} s body mass {:.1} kg", mass.value());
    }
}

/// What the powertrain and the cab say, for the film's log.
type Heard<'w, 's> = (
    MessageReader<'w, 's, EngineStarted>,
    MessageReader<'w, 's, EngineStopped>,
    MessageReader<'w, 's, EngineStalled>,
    MessageReader<'w, 's, GearGrind>,
    MessageReader<'w, 's, SwitchClicked>,
    MessageReader<'w, 's, IgnitionTurned>,
    MessageReader<'w, 's, TransferShifted>,
    MessageReader<'w, 's, HornStarted>,
);

/// Writes what the vehicles say and what their controls refuse to the
/// log, with the film's time: the checks are read from it.
fn hear(
    film: Res<Film>,
    (
        mut started,
        mut stopped,
        mut stalled,
        mut ground,
        mut clicked,
        mut turned,
        mut shifted,
        mut horn,
    ): Heard,
    cabs: Query<&Cab>,
    mut told: Local<f32>,
) {
    let Some(at) = film.at else {
        return;
    };
    for _ in started.read() {
        info!("film: {at:.2} s engine started");
    }
    for _ in stopped.read() {
        info!("film: {at:.2} s engine stopped");
    }
    for _ in stalled.read() {
        info!("film: {at:.2} s engine stalled");
    }
    for grind in ground.read() {
        info!("film: {at:.2} s gears ground at {}", grind.gear.name());
    }
    for click in clicked.read() {
        info!("film: {at:.2} s switch clicked: {:?}", click.control);
    }
    for turn in turned.read() {
        info!("film: {at:.2} s ignition turned to {:?}", turn.to);
    }
    for shift in shifted.read() {
        info!(
            "film: {at:.2} s transfer shifted: front axle {}, low range {}",
            shift.front_drive, shift.low_range
        );
    }
    for _ in horn.read() {
        info!("film: {at:.2} s horn started");
    }
    for refused in cabs.iter().filter_map(|cab| cab.refused.as_ref()) {
        if refused.until != *told {
            *told = refused.until;
            info!("film: {at:.2} s refused: {}", refused.text);
        }
    }
}

/// Starts the film once there is a player: from here time is stepped a
/// frame at a time.
fn start(
    mut film: ResMut<Film>,
    mut strategy: ResMut<TimeUpdateStrategy>,
    look: Res<PlayerLook>,
    mut puppet: ResMut<Puppet>,
    player: Query<(), With<Player>>,
    real: Res<Time<Real>>,
    mut appeared: Local<Option<f32>>,
) {
    if film.at.is_some() || player.is_empty() {
        return;
    }
    // The world has only just appeared: let the picture settle.
    let appeared = *appeared.get_or_insert(real.elapsed_secs());
    if real.elapsed_secs() - appeared < SETTLE_S {
        return;
    }
    film.at = Some(0.0);
    film.start_yaw = look.yaw;
    *strategy = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(film.step));
    puppet.0 = true;
    info!(
        "film: {} commands at {:.0} frames a second into {}",
        film.script.len(),
        1.0 / film.step,
        film.directory.display()
    );
}

/// The vehicles a script checks and drives.
#[derive(SystemParam)]
pub(super) struct Vehicles<'w, 's> {
    check: ResMut<'w, StartCheck>,
    runs: Query<'w, 's, &'static CheckRun>,
    driven: Query<'w, 's, Driven, (Without<CheckRun>, Without<Staged>)>,
    dash: ResMut<'w, DashTest>,
    commands: Commands<'w, 's>,
    places: Query<'w, 's, &'static Transform, With<Vehicle>>,
    seated: Query<'w, 's, &'static mut Seated, With<Player>>,
    mode: Res<'w, CameraMode>,
    wheel: ResMut<'w, AtTheWheel>,
    defs: Res<'w, Definitions>,
    settings: Option<Res<'w, Settings>>,
}

/// What a script drives a vehicle through.
type Driven = (
    &'static mut VehicleControls,
    &'static mut AutoClutch,
    &'static EngineState,
    &'static Vehicle,
    &'static Cab,
    &'static RunningGear,
);

/// Presses the keys the script says are down this frame. Runs after the
/// capture has cleared the frame's input.
pub(super) fn act(
    film: Option<ResMut<Film>>,
    time: Res<Time<Virtual>>,
    mut actions: ResMut<Actions>,
    mut look: ResMut<PlayerLook>,
    mut movement: ResMut<Movement>,
    mut vehicles: Vehicles,
) {
    let Some(mut film) = film else {
        return;
    };
    let film = &mut *film;
    let Some(at) = film.at else {
        return;
    };
    while let Some(&(when, command)) = film.script.get(film.next)
        && when <= at
    {
        film.next += 1;
        match command {
            Command::Move(held) => film.held = held.clamp_length_max(1.0),
            Command::Sprint(held) => film.sprint = held,
            Command::Jump => {
                if let Some(height) = film.jump_height.take() {
                    movement.jump.height = height;
                }
                actions.jump_pressed_at = Some(time.elapsed_secs_f64());
            }
            Command::Leap(height) => {
                film.jump_height.get_or_insert(movement.jump.height);
                movement.jump.height = height;
                actions.jump_pressed_at = Some(time.elapsed_secs_f64());
            }
            Command::Crouch => actions.crouch_tap = true,
            Command::Prone => actions.prone = true,
            Command::Walk => actions.toggle_walk = true,
            Command::Interact => {
                actions.interact = true;
                // What the key is pressed on, for the film's log.
                vehicles.commands.queue(|world: &mut World| {
                    let mut players = world.query::<&crate::player::interact::Interact>();
                    for interact in players.iter(world) {
                        match &interact.target {
                            Some(target) => info!(
                                "film: interact on {} ({}) at {:.2} m: {}",
                                target.name,
                                target.kind,
                                target.distance,
                                target.offers[interact.highlight.min(target.offers.len() - 1)].verb
                            ),
                            None => info!("film: interact on nothing"),
                        }
                    }
                });
            }
            Command::Inventory => actions.toggle_inventory = true,
            Command::Quick(slot) => actions.quick_use = Some(slot),
            Command::Vitals => actions.toggle_vitals_panel = true,
            Command::Vehicles => actions.toggle_vehicle_panel = true,
            Command::Panel(Press::Axis(axis)) => actions.panel_axis = axis,
            Command::Panel(Press::Accept) => actions.panel_accept = true,
            Command::Panel(Press::Clear) => actions.panel_clear = true,
            Command::Panel(Press::ClearAll) => actions.panel_clear_all = true,
            Command::Scroll(notches) => actions.crouch_scroll = notches,
            Command::Wheel(notches) => actions.scroll = notches,
            Command::HoldInteract(seconds) => {
                actions.interact = true;
                film.interact_until = Some(at + seconds);
            }
            Command::Hud(seconds) => film.hud_until = Some(at + seconds),
            Command::View => actions.view = true,
            Command::Seat(name) => vehicles.commands.queue(move |world: &mut World| {
                if let Err(why) = seat(world, name) {
                    warn!("film: seat {}: {why}", name.unwrap_or("out"));
                }
            }),
            Command::Stand(at) => vehicles
                .commands
                .queue(move |world: &mut World| stand(world, at)),
            Command::Aim(at) => {
                film.turn = None;
                vehicles
                    .commands
                    .queue(move |world: &mut World| aim(world, at));
            }
            Command::Wall(wall) => {
                vehicles
                    .commands
                    .queue(move |world: &mut World| stand_wall(world, wall));
            }
            Command::AimAt(name) => {
                film.turn = None;
                vehicles
                    .commands
                    .queue(move |world: &mut World| match part_place(world, name) {
                        Some(at) => aim(world, at),
                        None => warn!("film: aim: the nearest vehicle has no {name}"),
                    });
            }
            Command::CabSeat(name) => film.watch = Some(Watch::Seat(name)),
            Command::Check(asked, hold) => {
                vehicles.check.check = Some(asked);
                vehicles.check.hold = hold;
            }
            Command::Course(place) => vehicles
                .commands
                .run_system_cached_with(put_on_course, place),
            Command::Drive(held, brake, gear) => {
                let held = held.clamp(Vec2::NEG_ONE, Vec2::ONE);
                // The levers and switches stay as a script set them.
                let was = film.drive.unwrap_or(VehicleControls {
                    ignition: true,
                    ..default()
                });
                film.drive = Some(VehicleControls {
                    // Left is positive.
                    steer: -held.x,
                    throttle: held.y.max(0.0),
                    brake: brake.clamp(0.0, 1.0),
                    gear,
                    ..was
                });
                film.crank = true;
            }
            Command::Set(switch, on) => {
                let held = film.drive.get_or_insert(VehicleControls {
                    ignition: true,
                    ..default()
                });
                match switch {
                    Switch::Handbrake => held.handbrake = on,
                    Switch::Front => held.front_drive = on,
                    Switch::Low => held.low_range = on,
                    Switch::Lights => held.lights = on,
                    Switch::HighBeam => held.high_beam = on,
                    Switch::Key => held.ignition = on,
                    Switch::Starter => {
                        held.starter = on;
                        // The script has the starter itself.
                        film.crank = false;
                    }
                    Switch::Tank => held.tank = usize::from(on),
                }
            }
            Command::Keys(right, throttle, brake, clutch) => {
                // Left is positive.
                film.keys.steer = -right.clamp(-1.0, 1.0).round();
                film.keys.throttle = throttle;
                film.keys.brake = brake;
                film.keys.clutch = clutch;
            }
            Command::Tap(key) => {
                let keys = &mut actions.vehicle;
                match key {
                    Tap::Handbrake => keys.handbrake = true,
                    Tap::Lights => keys.lights = true,
                    Tap::Wipers => keys.wipers = true,
                    Tap::Left => keys.indicator_left = true,
                    Tap::Right => keys.indicator_right = true,
                    Tap::Front => keys.front_axle = true,
                    Tap::Range => keys.range = true,
                    Tap::Ignition => film.key_until = Some(at + KEY_TAP_S),
                }
            }
            Command::Hold(key, held) => match key {
                Hold::Ignition => film.keys.key = held,
                Hold::Horn => film.keys.horn = held,
                Hold::Shifter => film.keys.shifter = held,
                Hold::Clutch => film.keys.clutch = held,
            },
            Command::Shift(gear) => {
                film.shift = Some((gear, at, None));
                film.straight = false;
            }
            Command::Drag(gear) => {
                film.shift = Some((gear, at, None));
                film.straight = true;
            }
            Command::Automatic(on) => vehicles.commands.queue(move |world: &mut World| {
                world.resource_mut::<Settings>().controls.automatic_gearbox = on;
            }),
            Command::ClutchAlways(on) => vehicles.commands.queue(move |world: &mut World| {
                world
                    .resource_mut::<Settings>()
                    .controls
                    .automatic_clutch_always = on;
            }),
            Command::Use(what) => vehicles.commands.queue(move |world: &mut World| {
                let mut found = world.query_filtered::<Entity, With<Parts>>();
                if let Some(vehicle) = found.iter(world).next()
                    && let Err(why) = operate_in_world(world, vehicle, what)
                {
                    info!("film: refused: {why}");
                }
            }),
            Command::Heat(celsius) => vehicles.commands.queue(move |world: &mut World| {
                let mut trains = world.query::<&mut crate::vehicle::Drivetrain>();
                if let Some(mut train) = trains.iter_mut(world).next() {
                    train.temperature = celsius;
                }
            }),
            Command::Battery(charge) => vehicles.commands.queue(move |world: &mut World| {
                let mut parts = world.query::<&mut Parts>();
                if let Some(mut parts) = parts.iter_mut(world).next() {
                    parts.charge = charge.clamp(0.0, 1.0);
                }
            }),
            Command::Kit => vehicles.commands.queue(|world: &mut World| {
                if let Some((_, _, _, place)) = nearest_vehicle(world) {
                    spawn_kit(world, place);
                }
            }),
            Command::Give(item, fill) => vehicles.commands.queue(move |world: &mut World| {
                give(world, item, fill);
            }),
            Command::Near(item) => {
                film.turn = None;
                vehicles
                    .commands
                    .queue(move |world: &mut World| stand_near(world, item));
            }
            Command::Gear(command) => vehicles.commands.queue(move |world: &mut World| {
                world.write_message(GearCommand(command.to_owned()));
            }),
            Command::Tools(needed) => vehicles.commands.queue(move |world: &mut World| {
                world.resource_mut::<ToolsWaived>().0 = !needed;
            }),
            Command::Fluid(which, litres) => vehicles.commands.queue(move |world: &mut World| {
                let Some((_, _, vehicle, _)) = nearest_vehicle(world) else {
                    return;
                };
                if let Some(mut parts) = world.get_mut::<Parts>(vehicle) {
                    match which {
                        0 | 1 => parts.fuel[which] = litres,
                        2 => parts.coolant = litres,
                        _ => parts.oil = litres,
                    }
                }
            }),
            Command::Part(name, fitted) => vehicles.commands.queue(move |world: &mut World| {
                let Some((_, _, vehicle, _)) = nearest_vehicle(world) else {
                    return;
                };
                let slot = world.get::<Vehicle>(vehicle).and_then(|kind| {
                    let def = world.resource::<Definitions>().get(kind.def);
                    def.fittings.as_ref()?.slot(name)
                });
                match (slot, world.get_mut::<Parts>(vehicle)) {
                    (Some(slot), Some(mut parts)) => parts.set(slot, fitted),
                    _ => warn!("film: part: the nearest vehicle has no slot {name}"),
                }
            }),
            Command::Open(name, open) => vehicles.commands.queue(move |world: &mut World| {
                let Some((_, _, vehicle, _)) = nearest_vehicle(world) else {
                    return;
                };
                let panel = world
                    .get::<Vehicle>(vehicle)
                    .and_then(|kind| world.resource::<Definitions>().get(kind.def).panel(name));
                match (panel, world.get_mut::<Panels>(vehicle)) {
                    (Some(panel), Some(mut panels)) => panels.0[panel].set(open),
                    _ => warn!("film: open: the nearest vehicle has no {name}"),
                }
            }),
            Command::Dash(mode) => *vehicles.dash = mode,
            Command::Watch(offset) => {
                film.watch = Some(Watch::Beside(offset));
                film.watch_height = None;
            }
            Command::Tripod(place) => film.watch = Some(Watch::Tripod(place)),
            Command::Cab(from, to) => film.watch = Some(Watch::Cab(from, to)),
            Command::EndChecked(seconds) => film.end_checked = Some(seconds),
            Command::Look {
                azimuth,
                pitch,
                seconds,
            } => {
                // In a seat the turn is to an angle from the seat's
                // ahead (or the vehicle's heading), from where the view
                // is now.
                let from = match vehicles.seated.single() {
                    Ok(seated) if *vehicles.mode == CameraMode::ThirdPerson => {
                        let heading = vehicles.places.get(seated.vehicle).map_or(0.0, |place| {
                            let ahead = place.rotation * Vec3::NEG_Z;
                            (-ahead.x).atan2(-ahead.z)
                        });
                        seated.orbit.map_or(Vec2::ZERO, |orbit| {
                            Vec2::new(orbit.yaw - heading, -orbit.elevation)
                        })
                    }
                    Ok(seated) => seated.look,
                    Err(_) => Vec2::new(look.yaw, look.pitch),
                };
                // Yaw turns -Z (north) towards -X (west); azimuth turns it
                // east. The short way round.
                let yaw = (-azimuth).to_radians();
                let turn = (yaw - from.x + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                let to = Vec2::new(from.x + turn, pitch.to_radians());
                film.turn = Some((from, to, at, seconds));
            }
            Command::End => film.ended = true,
        }
    }
    // The driving keys: what is held, a tap of the ignition key, and the
    // mouse on the shifter.
    let mut keys = film.keys;
    if let Some(until) = film.key_until {
        keys.key = true;
        if at >= until {
            film.key_until = None;
        }
    }
    if let Some((gear, since, reached)) = film.shift {
        keys.shifter = true;
        let hand = vehicles
            .wheel
            .vehicle()
            .and_then(|vehicle| vehicles.driven.get(vehicle).ok())
            .and_then(|(controls, _, _, kind, cab, _)| {
                let chassis = vehicles.defs.get(kind.def).chassis.as_ref()?;
                let shape = gate::Shape::of(&chassis.dash.gear);
                let knob = cab.knob.unwrap_or_else(|| shape.rest(controls.gear));
                let to = shape.rest(gear);
                let step = SHIFT_HAND * film.step;
                // Out of a slot of another plane to the channel, along
                // it, then into the slot.
                let by = if film.straight {
                    // One drag of the hand towards the gear, wherever
                    // the gate's walls are.
                    let hand = cab.grip.unwrap_or(knob);
                    Vec2::new(to.across - hand.across, to.fore - hand.fore).clamp_length_max(step)
                } else if (knob.across - to.across).abs() > 1e-3 {
                    let out = shape.neutral.fore - knob.fore;
                    if out.abs() > 1e-3 {
                        Vec2::new(0.0, out.clamp(-step, step))
                    } else {
                        Vec2::new((to.across - knob.across).clamp(-step, step), 0.0)
                    }
                } else {
                    Vec2::new(0.0, (to.fore - knob.fore).clamp(-step, step))
                };
                let sensitivity = vehicles
                    .settings
                    .as_ref()
                    .map_or(1.0, |settings| settings.controls.shifter_sensitivity);
                let per_count = shape.per_count(&chassis.controls.gate) * sensitivity;
                Some(Vec2::new(-by.x, by.y) / per_count)
            });
        match (hand, reached) {
            (Some(counts), None) if counts.length() > 1e-3 && at - since < SHIFT_GIVEN_UP_S => {
                keys.shift = counts;
            }
            // There, or stopped at the mouth of a slot: the key is held
            // a moment longer, for the clutch to finish.
            (_, None) => film.shift = Some((gear, since, Some(at))),
            (_, Some(reached)) if at - reached >= SHIFT_DWELL_S => film.shift = None,
            _ => {}
        }
    }
    let presses = actions.vehicle;
    actions.vehicle = VehicleActions {
        throttle: keys.throttle,
        brake: keys.brake,
        clutch: keys.clutch,
        steer: keys.steer,
        shifter: keys.shifter,
        shift: keys.shift,
        key: keys.key,
        horn: keys.horn,
        ..presses
    };
    // What the driven vehicle is doing, four times a second, for the
    // film's log: the measurements are read from it.
    if (at / LOG_EVERY_S).floor() != ((at - film.step) / LOG_EVERY_S).floor()
        && let Some(vehicle) = vehicles.wheel.vehicle()
        && let Ok((controls, auto, engine, _, cab, gear)) = vehicles.driven.get(vehicle)
    {
        let place = vehicles
            .places
            .get(vehicle)
            .map_or(Vec3::ZERO, |place| place.translation);
        info!(
            "film: drive {at:.2} s  {:.1} km/h  gear {} (lever {})  {:.0} rpm  clutch {:.2}  \
             throttle {:.2}  brake {:.2}  steer {:.2} of {:.2}  side {:.2} g  helper {}  key {:?}  \
             lights {}  battery {:.0} %  at {:.0} {:.0} {:.0}  coolant {:.1} C",
            gear.speed * 3.6,
            engine.gear.name(),
            controls.gear.name(),
            engine.rpm,
            engine.clutch,
            controls.throttle,
            controls.brake,
            gear.steer,
            controls.steer,
            gear.accel_g.x,
            auto.0,
            cab.key,
            cab.head,
            engine.battery * 100.0,
            place.x,
            place.y,
            place.z,
            engine.temperature,
        );
    }
    // A script that holds the controls has them to itself.
    if vehicles.wheel.scripted != film.drive.is_some() {
        vehicles.wheel.scripted = film.drive.is_some();
    }
    if let Some(mut held) = film.drive
        && let Some((mut controls, mut auto, engine, ..)) = vehicles.driven.iter_mut().next()
    {
        if film.crank {
            // The starter until it runs, out of gear; the helper has the
            // clutch.
            held.starter = held.ignition && !engine.running;
            if held.starter {
                held.gear = Gear::Neutral;
            }
            if !auto.0 {
                auto.0 = true;
            }
        }
        if *controls != held {
            *controls = held;
        }
    }
    if let Some(seconds) = film.end_checked
        && vehicles.runs.iter().any(|run| run.done)
    {
        let checked = *film.checked_at.get_or_insert(at);
        if at - checked >= seconds {
            film.ended = true;
        }
    }
    actions.movement = film.held;
    actions.sprint = film.sprint;
    if let Some(until) = film.hud_until {
        actions.check_hud = at < until;
        if at >= until {
            film.hud_until = None;
        }
    }
    if let Some(until) = film.interact_until {
        actions.interact_held = at < until;
        if at >= until {
            actions.interact_released = true;
            film.interact_until = None;
        }
    }
    if let Some((from, to, started, seconds)) = film.turn {
        let share = if seconds > 0.0 {
            ((at - started) / seconds).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let now = from.lerp(to, share * share * (3.0 - 2.0 * share));
        match vehicles.seated.single_mut() {
            // In a seat the view is the seat's: the turn is from the way
            // it faces, or round the vehicle from its heading.
            Ok(mut seated) => {
                let turn = (now.x + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                if *vehicles.mode == CameraMode::ThirdPerson {
                    let heading = vehicles.places.get(seated.vehicle).map_or(0.0, |place| {
                        let ahead = place.rotation * Vec3::NEG_Z;
                        (-ahead.x).atan2(-ahead.z)
                    });
                    if let Some(orbit) = &mut seated.orbit {
                        orbit.turn_to(heading + turn, -now.y);
                    }
                } else {
                    seated.look = Vec2::new(turn, now.y);
                }
            }
            Err(_) => {
                look.yaw = now.x.rem_euclid(std::f32::consts::TAU);
                look.pitch = now.y;
            }
        }
        if share >= 1.0 {
            film.turn = None;
        }
    }
}

/// The player and the vehicle nearest it.
fn nearest_vehicle(world: &mut World) -> Option<(Entity, Transform, Entity, Transform)> {
    let mut players = world.query_filtered::<(Entity, &Transform), With<Player>>();
    let (who, at) = players.single(world).map(|(who, at)| (who, *at)).ok()?;
    let mut vehicles = world.query_filtered::<(Entity, &Transform), With<Vehicle>>();
    let (vehicle, place) = vehicles.iter(world).min_by(|a, b| {
        let distance = |place: &Transform| place.translation.distance_squared(at.translation);
        distance(a.1).total_cmp(&distance(b.1))
    })?;
    Some((who, at, vehicle, *place))
}

/// How far from a thing lying in the world `near` stands the player,
/// metres.
const NEAR: f32 = 0.9;

/// Stands the player by the nearest thing of that id lying in the world
/// and turns the view to it.
fn stand_near(world: &mut World, item: &str) {
    let Some((who, at, _, place)) = nearest_vehicle(world) else {
        return;
    };
    let Some(def) = world.resource::<ItemDefs>().find(item) else {
        warn!("film: near: no item {item}");
        return;
    };
    // The middle of its box: a model's origin may be at its foot.
    let mut lying = world.query::<(
        &WorldItem,
        &GlobalTransform,
        Option<&avian3d::prelude::ColliderAabb>,
    )>();
    let items = world.resource::<Items>();
    let found = lying
        .iter(world)
        .filter(|(body, ..)| {
            items
                .get(body.0)
                .is_some_and(|instance| instance.def == def)
        })
        .map(|(_, place, bounds)| bounds.map_or(place.translation(), |bounds| bounds.center()))
        .min_by(|a, b| {
            a.distance_squared(at.translation)
                .total_cmp(&b.distance_squared(at.translation))
        });
    let Some(thing) = found else {
        warn!("film: near: no {item} lies in the world");
        return;
    };
    // Already beside it: only the look is turned, so that a second
    // `near` a moment later corrects the first once the body has settled.
    let apart = (at.translation - thing).with_y(0.0);
    if apart.length() <= NEAR + 0.2 {
        aim(
            world,
            place.compute_affine().inverse().transform_point3(thing),
        );
        return;
    }
    let away = apart.normalize_or(Vec3::X);
    let over = thing + away * NEAR;
    let ground = world
        .get_resource::<Heightmap>()
        .map_or(over.y, |heightmap| heightmap.height_at(over.x, over.z));
    let feet = over.with_y(ground + 0.02);
    if let Some(mut transform) = world.get_mut::<Transform>(who) {
        transform.translation = feet;
    }
    if let Some(mut position) = world.get_mut::<avian3d::prelude::Position>(who) {
        position.0 = feet;
    }
    aim(
        world,
        place.compute_affine().inverse().transform_point3(thing),
    );
}

/// Hands the player a new item: into both hands if it is carried so
/// and they are empty, else into a pocket or the pack, else onto the
/// ground. A can comes full of `fill`.
fn give(world: &mut World, item: &str, fill: Option<Fluid>) {
    let mut players = world.query_filtered::<(&Holder, &Ground), With<Player>>();
    let Ok((holder, ground)) = players
        .single(world)
        .map(|(holder, ground)| (*holder, ground.clone()))
    else {
        return;
    };
    world.resource_scope(|world, mut items: Mut<Items>| {
        let defs = world.resource::<ItemDefs>();
        let Some(def) = defs.find(item) else {
            warn!("film: give: no item {item}");
            return;
        };
        let id = items.create(defs, def, 0, Location::World);
        if let (Some(fluid), Some(holds)) = (fill, &defs.get(def).holds) {
            let litres = holds.litres;
            items.set_contents(defs, id, Some(Contents { fluid, litres }));
        }
        if let Some(instance) = items.take(id) {
            receive(&mut items, defs, &ground, holder, instance);
        }
    });
}

/// Stands the player on the ground at a place in the nearest vehicle's
/// frame.
fn stand(world: &mut World, at: Vec2) {
    let Some((who, _, _, place)) = nearest_vehicle(world) else {
        return;
    };
    let over = place.transform_point(Vec3::new(at.x, 0.0, at.y));
    let ground = world
        .get_resource::<Heightmap>()
        .map_or(over.y, |heightmap| heightmap.height_at(over.x, over.z));
    let feet = over.with_y(ground + 0.02);
    if let Some(mut transform) = world.get_mut::<Transform>(who) {
        transform.translation = feet;
    }
    if let Some(mut position) = world.get_mut::<avian3d::prelude::Position>(who) {
        position.0 = feet;
    }
}

/// How thick a film's wall is, and how far it goes into the ground,
/// metres.
const WALL_THICK: f32 = 0.3;
const WALL_SUNK: f32 = 1.0;

/// Stands a wall by the nearest vehicle: x, z, yaw (degrees), length and
/// height, in the vehicle's frame.
fn stand_wall(world: &mut World, [x, z, yaw, length, height]: [f32; 5]) {
    let Some((_, _, _, place)) = nearest_vehicle(world) else {
        return;
    };
    let size = Vec3::new(length, height + WALL_SUNK, WALL_THICK);
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::from_size(size));
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.45, 0.43, 0.40),
            perceptual_roughness: 0.9,
            ..default()
        });
    let middle = Vec3::new(x, (height - WALL_SUNK) * 0.5, z);
    world.spawn((
        Name::new("Film wall"),
        Mesh3d(mesh),
        MeshMaterial3d(material),
        avian3d::prelude::RigidBody::Static,
        avian3d::prelude::Collider::cuboid(size.x, size.y, size.z),
        crate::physics::GameLayer::terrain(),
        Transform::from_translation(place.transform_point(middle))
            .with_rotation(place.rotation * Quat::from_rotation_y(yaw.to_radians())),
    ));
}

/// Where a part of the nearest vehicle is as it is posed, in the
/// vehicle's frame: the middle of a collision shape, or a node's origin.
fn part_place(world: &mut World, name: &str) -> Option<Vec3> {
    let (_, _, vehicle, _) = nearest_vehicle(world)?;
    let def = world
        .resource::<Definitions>()
        .get(world.get::<Vehicle>(vehicle)?.def);
    let node = def.model.index(name)?;
    let middle = match &def.model.nodes[node].shape {
        Some(Shape::Hull(points)) if !points.is_empty() => {
            let (low, high) = points.iter().fold(
                (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
                |(low, high), point| (low.min(*point), high.max(*point)),
            );
            (low + high) * 0.5
        }
        _ => Vec3::ZERO,
    };
    let pose = world.get::<VehiclePose>(vehicle)?;
    Some(pose.to_root(def, node).transform_point(middle))
}

/// Turns the view to a point of the nearest vehicle, in its frame.
fn aim(world: &mut World, at: Vec3) {
    let Some((who, root, _, place)) = nearest_vehicle(world) else {
        return;
    };
    let eye = world
        .get::<crate::player::Eye>(who)
        .map_or(root.translation, |eye| root.transform_point(eye.point));
    let Some(towards) = (place.transform_point(at) - eye).try_normalize() else {
        return;
    };
    let angles = |towards: Vec3| {
        Vec2::new(
            crate::player::seat::yaw_of(towards),
            towards.y.clamp(-1.0, 1.0).asin(),
        )
    };
    let def = world.get::<Vehicle>(world.get::<Seated>(who).map_or(who, |s| s.vehicle));
    let frame = def.zip(world.get::<Seated>(who)).map(|(vehicle, seated)| {
        let def = world.resource::<Definitions>().get(vehicle.def);
        place.rotation * seat_frame(def, seated.seat).rotation
    });
    match (frame, world.get_mut::<Seated>(who)) {
        (Some(frame), Some(mut seated)) => seated.look = angles(frame.inverse() * towards),
        _ => {
            let mut look = world.resource_mut::<PlayerLook>();
            let turned = angles(towards);
            look.yaw = turned.x.rem_euclid(std::f32::consts::TAU);
            look.pitch = turned.y;
        }
    }
}

/// Puts the player in a seat of the nearest vehicle that has it, or out.
fn seat(world: &mut World, name: Option<&str>) -> Result<(), String> {
    let mut players = world.query_filtered::<(Entity, &Transform), With<Player>>();
    let (who, at) = players
        .single(world)
        .map(|(who, at)| (who, at.translation))
        .map_err(|_| "no player".to_owned())?;
    let Some(name) = name else {
        crate::player::seat::eject(world, who);
        return Ok(());
    };
    let mut vehicles = world.query::<(Entity, &Vehicle, &Transform)>();
    let defs = world.resource::<Definitions>();
    let (vehicle, seat, _) = vehicles
        .iter(world)
        .filter_map(|(entity, vehicle, place)| {
            let seat = defs.get(vehicle.def).seat(name)?;
            Some((entity, seat, place.translation.distance_squared(at)))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .ok_or("no vehicle has it")?;
    crate::player::seat::put_in(world, who, vehicle, seat)
}

/// A vehicle the film may watch: where it is, what it is, and whether a
/// check has it.
type Filmed<'a> = (&'a Transform, &'a Vehicle, Has<CheckRun>, Has<Staged>);

/// How far above the hips the eyes of someone seated are, metres.
const SEATED_EYES: f32 = 0.66;

/// Keeps the free camera where the film wants it.
fn follow(
    mut commands: Commands,
    mut film: ResMut<Film>,
    mut mode: ResMut<CameraMode>,
    defs: Res<Definitions>,
    player: Single<&Transform, (With<Player>, Without<PlayerCamera>)>,
    vehicles: Query<Filmed, (With<RunningGear>, Without<PlayerCamera>)>,
    camera: Single<(Entity, &mut Transform), With<PlayerCamera>>,
) {
    if film.at.is_none() {
        return;
    }
    // The vehicle being checked, or the one the script drives.
    // A camera that watches a vehicle wants one whoever drives: the
    // script's own keys in the seat do as well as its `drive`.
    let driven = film.drive.is_some() || film.watch.is_some();
    let vehicle = vehicles
        .iter()
        .filter(|&(.., checked, staged)| checked || staged || driven)
        .max_by_key(|&(.., checked, staged)| checked || staged)
        .map(|(place, vehicle, ..)| (place, vehicle));
    let def = vehicle.map(|(_, vehicle)| defs.get(vehicle.def));
    let vehicle = vehicle.map(|(place, _)| place);
    let watched = film.watch.zip(vehicle);
    if watched.is_none() && film.camera.is_none() {
        return;
    }
    let (entity, mut transform) = camera.into_inner();
    if *mode != CameraMode::FreeFly {
        commands.entity(entity).remove::<ChildOf>();
        *mode = CameraMode::FreeFly;
    }
    match (watched, film.camera) {
        (Some((Watch::Beside(offset), vehicle)), _) => {
            // The body's bounce is the picture: the camera keeps its own
            // height and follows the vehicle's loosely.
            let at = vehicle.translation;
            let height = film.watch_height.unwrap_or(at.y);
            let height = height + (at.y - height) * (film.step / WATCH_HEIGHT_S).min(1.0);
            film.watch_height = Some(height);
            let level = at.with_y(height);
            transform.translation = level + offset;
            transform.look_at(level + Vec3::Y * LOOK_AT_HEIGHT, Vec3::Y);
        }
        (Some((Watch::Tripod(place), vehicle)), _) => {
            transform.translation = COURSE_ORIGIN + place;
            transform.look_at(vehicle.translation + Vec3::Y * LOOK_AT_HEIGHT, Vec3::Y);
        }
        (Some((Watch::Cab(from, to), vehicle)), _) => {
            transform.translation = vehicle.transform_point(from);
            transform.look_at(vehicle.transform_point(to), vehicle.up());
        }
        (Some((Watch::Seat(name), vehicle)), _) => {
            let Some(frame) = def.and_then(|def| Some(seat_frame(def, def.seat(name)?))) else {
                return;
            };
            let eyes = frame.translation + Vec3::Y * SEATED_EYES;
            transform.translation = vehicle.transform_point(eyes);
            let ahead = eyes + frame.rotation * Vec3::new(0.0, -0.1, -1.0);
            transform.look_at(vehicle.transform_point(ahead), vehicle.up());
        }
        (None, Some(offset)) => {
            let frame = Quat::from_rotation_y(film.start_yaw);
            let feet = player.translation;
            transform.translation = feet + frame * Vec3::new(offset.x, offset.y, offset.z);
            transform.look_at(feet + Vec3::Y * LOOK_AT_HEIGHT, Vec3::Y);
        }
        (None, None) => {}
    }
}

/// Saves the frame and steps the film on; ends the run once the script is
/// over and every picture is written.
fn roll(
    mut commands: Commands,
    mut film: ResMut<Film>,
    mut exit: MessageWriter<AppExit>,
    mut overlay: Query<&mut Visibility, With<DebugOverlay>>,
) {
    let film = &mut *film;
    let Some(at) = film.at else {
        return;
    };
    if !film.overlay {
        for mut visibility in &mut overlay {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }
    // The film's camera and its clock have only just taken over: the
    // first frames (a body seen for the first time, the view not yet
    // turned) are not for the film. The script waits at its start.
    if film.led_in < LEAD_IN_FRAMES {
        film.led_in += 1;
        return;
    }
    if film.ended {
        if film.waited == 0 {
            // With `WORMWOOD_PROFILE`, what the run cost is logged.
            commands.insert_resource(FrameReport);
        }
        film.waited += 1;
        if film.saved >= film.asked || film.waited > SAVE_TIMEOUT_FRAMES {
            info!("film: {} frames, {:.2} s", film.saved, at);
            exit.write(AppExit::Success);
        }
        return;
    }
    let path = film.directory.join(format!("{:05}.png", film.asked));
    film.asked += 1;
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(|_: On<ScreenshotCaptured>, mut film: ResMut<Film>| {
            film.saved += 1;
        });
    film.at = Some(at + film.step);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_read() {
        let script = parse(
            "# a walk\n0 move 0 1\n1.5 scroll -2  # down two\n2 look 90 -10 1\n3 jump\n4 end\n",
        );
        assert_eq!(script.len(), 5);
        assert_eq!(script[0], (0.0, Command::Move(Vec2::Y)));
        assert_eq!(script[1], (1.5, Command::Scroll(-2.0)));
        assert_eq!(
            script[2].1,
            Command::Look {
                azimuth: 90.0,
                pitch: -10.0,
                seconds: 1.0
            }
        );
        assert_eq!(script[4].1, Command::End);
    }

    #[test]
    fn vehicle_checks_are_read() {
        let script = parse(
            "0 tripod 1 2 -3\n0 check brake_gravel 2.5\n0 end_checked 2\n1 watch 4 2 6\n\
             2 check rest\n9 end\n",
        );
        assert_eq!(script[0].1, Command::Tripod(Vec3::new(1.0, 2.0, -3.0)));
        assert!(
            matches!(script[1].1, Command::Check(check, 2.5) if check.name() == "brake_gravel")
        );
        assert_eq!(script[2].1, Command::EndChecked(2.0));
        assert_eq!(script[3].1, Command::Watch(Vec3::new(4.0, 2.0, 6.0)));
        assert!(matches!(script[4].1, Command::Check(check, 0.0) if check.name() == "rest"));
        let script = parse("0 drive -0.5 1\n1 drive 0 0 1\n2 end\n");
        assert_eq!(
            script[0].1,
            Command::Drive(Vec2::new(-0.5, 1.0), 0.0, Gear::First)
        );
        assert_eq!(script[1].1, Command::Drive(Vec2::ZERO, 1.0, Gear::First));
        let script = parse("0 drive 0 1 0 r\n1 set handbrake 1\n2 dash half\n3 end\n");
        assert_eq!(script[0].1, Command::Drive(Vec2::Y, 0.0, Gear::Reverse));
        assert_eq!(script[1].1, Command::Set(Switch::Handbrake, true));
        assert_eq!(script[2].1, Command::Dash(DashTest::At(0.5)));
    }
}
