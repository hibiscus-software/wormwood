/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vehicle's sound as asked for: a jeep with its state set by hand,
//! its messages sent, and the [`Mix`] read. Nothing is played, so none
//! of it needs the sound files or an audio device.

use std::time::Duration;

use bevy::{prelude::*, time::TimeUpdateStrategy};

use super::{Ear, Layer, Loop, Mix, Sounding, cues, voices};
use crate::{
    audio::{engine::SoundBank, weather::rain::CabCover},
    vehicle::{
        Cab, Definitions, EngineState, Occupants, Panels, Parts, Preset, RunningGear, Vehicle,
        VehicleControls, VehicleDef,
        controls::{
            Control, HandbrakeReleased, HandbrakeSet, HornStarted, HornStopped, IgnitionTurned,
            IndicatorTick, SwitchClicked, TransferShifted, hands::Key,
        },
        definition::{
            audio::{Class, Held},
            parts::Reservoir,
            powertrain::Gear,
        },
        parts::{
            PartFitted, PartRemoved, PartWorkEnded, PartWorkStarted, PourStarted, PourStopped,
            SiphonStarted, SiphonStopped, WheelOnHub, work::Job,
        },
        powertrain::{
            Backfire, EngineStalled, EngineStarted, EngineStopped, GearChanged, GearGrind,
        },
        wear::{
            EngineSeized, ImpactTaken, Misfire, RepairEnded, RepairStarted, StarterClick,
            TyrePunctured, WearState, impact::Zone,
        },
    },
    world::terrain::Surface,
};

const FRAME: f32 = 1.0 / 60.0;
/// Beside the jeep, outside it, within reach of everything it plays.
const BESIDE: Vec3 = Vec3::new(-3.0, 1.5, 0.0);

fn app_heard_from(ear: Vec3) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            FRAME,
        )))
        .insert_resource(Definitions::load());
    super::build_mix(&mut app);
    app.insert_resource(Ear(Some(ear)));
    app
}

fn def(app: &App) -> &VehicleDef {
    let defs = app.world().resource::<Definitions>();
    defs.get(defs.find("uaz469").expect("uaz469 is defined"))
}

/// A complete jeep standing at `at` with its engine off, seen once so
/// that what it already is plays nothing.
fn jeep(app: &mut App, at: Vec3) -> Entity {
    let defs = app.world().resource::<Definitions>();
    let id = defs.find("uaz469").expect("uaz469 is defined");
    let def = defs.get(id);
    let mut gear = RunningGear::new(def);
    let rest = def.mass_kg * super::GRAVITY / gear.wheels.len() as f32;
    for wheel in &mut gear.wheels {
        wheel.grounded = true;
        wheel.load = rest;
        wheel.surface = Some(Surface::Tarmac);
    }
    let bundle = (
        Vehicle { def: id, finish: 0 },
        GlobalTransform::from_translation(at),
        EngineState::default(),
        WearState::default(),
        gear,
        VehicleControls::default(),
        Cab::default(),
        Panels::closed(def),
        Occupants::empty(def),
        Parts::new(def, &Preset::Complete),
    );
    let jeep = app.world_mut().spawn(bundle).id();
    app.update();
    app.update();
    app.world_mut().resource_mut::<Mix>().shots.clear();
    jeep
}

fn frames(app: &mut App, seconds: f32) {
    for _ in 0..(seconds / FRAME).ceil() as usize {
        app.update();
    }
}

/// The IDs of the one-shots asked for since the last look.
fn shots(app: &mut App) -> Vec<&'static str> {
    let mut mix = app.world_mut().resource_mut::<Mix>();
    mix.shots.drain(..).map(|shot| shot.sound.id).collect()
}

fn loops(app: &App) -> Vec<Loop> {
    app.world().resource::<Mix>().loops.clone()
}

fn looped(app: &App, layer: Layer) -> Option<Loop> {
    loops(app)
        .into_iter()
        .find(|playing| playing.layer == layer)
}

fn slot(app: &App, id: &str) -> usize {
    let fittings = def(app).fittings.as_ref().expect("the jeep has fittings");
    fittings
        .slots
        .iter()
        .position(|slot| slot.id == id)
        .expect("the slot")
}

fn panel(app: &App, id: &str) -> usize {
    def(app)
        .panels
        .iter()
        .position(|panel| panel.id == id)
        .expect("the panel")
}

/// Sends a message, runs a frame and says what was asked for.
fn said<M: Message>(app: &mut App, message: M) -> Vec<&'static str> {
    app.world_mut().write_message(message);
    app.update();
    shots(app)
}

/// Every message in the handoff's table that is a one-shot asks for its
/// sound, once, in the frame it is sent (which is what keeps the relay's
/// tick with its lamp).
#[test]
fn every_message_plays_its_sound_once() {
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let (battery, radiator, wheel) = (
        slot(&app, "battery"),
        slot(&app, "radiator"),
        slot(&app, "wheel_fl"),
    );
    let app = &mut app;

    assert_eq!(said(app, StarterClick { vehicle }), ["V03"]);
    assert_eq!(said(app, EngineStarted { vehicle }), ["V04"]);
    assert_eq!(said(app, EngineStopped { vehicle }), ["V10"]);
    assert_eq!(said(app, EngineStalled { vehicle }), ["V11"]);
    assert_eq!(said(app, EngineSeized { vehicle }), ["V11"]);
    assert_eq!(said(app, Backfire { vehicle }), ["V13"]);
    assert_eq!(said(app, Misfire { vehicle, turns: 1 }), ["V13"]);
    let gear = |gear: Gear, low_range: bool| GearChanged {
        vehicle,
        gear,
        low_range,
        four_wheel_drive: false,
    };
    assert_eq!(said(app, gear(Gear::First, false)), ["V14"]);
    // The same message for the transfer case alone is the transfer's.
    assert!(said(app, gear(Gear::First, true)).is_empty());
    assert_eq!(said(app, gear(Gear::Second, true)), ["V14"]);
    let grind = GearGrind {
        vehicle,
        gear: Gear::Reverse,
    };
    assert_eq!(said(app, grind), ["V15"]);
    let shifted = TransferShifted {
        vehicle,
        front_drive: true,
        low_range: false,
    };
    assert_eq!(said(app, shifted), ["V16"]);
    assert_eq!(said(app, HandbrakeSet { vehicle }), ["V17"]);
    assert_eq!(said(app, HandbrakeReleased { vehicle }), ["V18"]);
    let hit = ImpactTaken {
        vehicle,
        zone: Zone::Front,
        strength: 30.0,
    };
    assert_eq!(said(app, hit), ["V28"]);
    let click = SwitchClicked {
        vehicle,
        control: Control::Lights,
    };
    assert_eq!(said(app, click), ["V37"]);
    assert_eq!(said(app, IndicatorTick { vehicle, lit: true }), ["V36"]);
    assert_eq!(
        said(
            app,
            IndicatorTick {
                vehicle,
                lit: false
            }
        ),
        ["V36"]
    );
    for to in [Key::On, Key::Starting, Key::Off] {
        assert_eq!(said(app, IgnitionTurned { vehicle, to }), ["V39"]);
    }
    assert_eq!(said(app, WheelOnHub { vehicle, wheel: 2 }), ["V48"]);
    let fit = |slot: usize| PartFitted { vehicle, slot };
    assert_eq!(said(app, fit(battery)), ["V47"]);
    assert_eq!(said(app, fit(radiator)), ["V47"]);
    let removed = PartRemoved {
        vehicle,
        slot: battery,
    };
    assert_eq!(said(app, removed), ["V47"]);
    // A wheel going on is heard as its own message.
    assert!(said(app, fit(wheel)).is_empty());
    // A burst borrows the knock; a slow puncture is not heard.
    let puncture = |slow: bool| TyrePunctured {
        vehicle,
        wheel: 1,
        slow,
    };
    assert_eq!(said(app, puncture(false)), ["V28"]);
    assert!(said(app, puncture(true)).is_empty());
    // Two in one frame are two.
    app.world_mut().write_message(HandbrakeSet { vehicle });
    assert_eq!(said(app, Backfire { vehicle }), ["V13", "V17"]);
    // A message about a vehicle that is not there is nothing.
    let nobody = Entity::PLACEHOLDER;
    assert!(said(app, Backfire { vehicle: nobody }).is_empty());
}

/// A run of misfires dips the loops for each and pops only now and
/// then; a misfire is quieter than a backfire.
#[test]
fn misfires_dip_the_engine_and_do_not_pop_every_time() {
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let mut state = app.world_mut().get_mut::<EngineState>(vehicle).unwrap();
    state.running = true;
    state.rpm = 700.0;
    frames(&mut app, 3.0);
    let steady = looped(&app, Layer::Engine(0)).expect("the idle").gain;

    assert_eq!(said(&mut app, Misfire { vehicle, turns: 1 }), ["V13"]);
    let dipped = looped(&app, Layer::Engine(0)).expect("the idle").gain;
    let engine = &def(&app).audio.as_ref().unwrap().engine;
    assert!(
        (dipped / steady - engine.misfire_gain).abs() < 0.02,
        "{dipped} of {steady}"
    );
    // The next frame's misfire is inside the pause between pops.
    assert!(said(&mut app, Misfire { vehicle, turns: 1 }).is_empty());
    frames(&mut app, 0.3);
    let back = looped(&app, Layer::Engine(0)).expect("the idle").gain;
    assert!((back / steady - 1.0).abs() < 0.02);

    app.world_mut().write_message(Misfire { vehicle, turns: 1 });
    app.update();
    let pop = app.world().resource::<Mix>().shots[0].gain;
    shots(&mut app);
    app.world_mut().write_message(Backfire { vehicle });
    app.update();
    let bang = app.world().resource::<Mix>().shots[0].gain;
    assert!(pop < 0.5 * bang, "{pop} against {bang}");
}

/// The loops that are held while something goes on: on with the message
/// that starts it, at the right sound, and off with the one that ends
/// it.
#[test]
fn held_loops_follow_their_messages() {
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let (battery, wheel) = (slot(&app, "battery"), slot(&app, "wheel_rl"));
    let held = |app: &App, held: Held| looped(app, Layer::Held(held)).map(|held| held.sound.id);
    let app = &mut app;

    said(app, HornStarted { vehicle });
    app.update();
    assert_eq!(held(app, Held::Horn), Some("V35"));
    said(app, HornStopped { vehicle });
    app.update();
    assert_eq!(held(app, Held::Horn), None);

    let cases = [
        (Job::Fit(battery), Held::Wrench, "V42"),
        (Job::Remove(battery), Held::Wrench, "V42"),
        (Job::Fit(wheel), Held::WheelNuts, "V43"),
        (Job::Remove(wheel), Held::WheelNuts, "V43"),
        (Job::Jack { wheel: 0, up: true }, Held::Jack, "V44"),
        (
            Job::Jack {
                wheel: 0,
                up: false,
            },
            Held::Jack,
            "V44",
        ),
    ];
    for (job, which, id) in cases {
        said(app, PartWorkStarted { vehicle, job });
        app.update();
        assert_eq!(held(app, which), Some(id), "{job:?}");
        let ended = PartWorkEnded {
            vehicle,
            job,
            done: true,
        };
        said(app, ended);
        app.update();
        assert_eq!(held(app, which), None, "{job:?}");
    }

    for job in [Job::RepairEngine, Job::PatchTyre(wheel)] {
        said(app, RepairStarted { vehicle, job });
        app.update();
        assert_eq!(held(app, Held::Wrench), Some("V42"), "{job:?}");
        let ended = RepairEnded {
            vehicle,
            job,
            done: false,
        };
        said(app, ended);
        app.update();
        assert_eq!(held(app, Held::Wrench), None, "{job:?}");
    }

    let pours = [
        (Job::Pour(Reservoir::Fuel(0)), Held::PourFuel, "V45"),
        (Job::Pour(Reservoir::Coolant), Held::PourWater, "V46"),
        (Job::Pour(Reservoir::Oil), Held::PourWater, "V46"),
        (Job::Drain, Held::PourWater, "V46"),
    ];
    for (job, which, id) in pours {
        said(app, PourStarted { vehicle, job });
        app.update();
        assert_eq!(held(app, which), Some(id), "{job:?}");
        said(app, PourStopped { vehicle, job });
        app.update();
        assert_eq!(held(app, which), None, "{job:?}");
    }

    // The siphon is the fuel's pour, quieter.
    said(
        app,
        PourStarted {
            vehicle,
            job: Job::Pour(Reservoir::Fuel(1)),
        },
    );
    app.update();
    let pour = looped(app, Layer::Held(Held::PourFuel)).unwrap().gain;
    said(
        app,
        PourStopped {
            vehicle,
            job: Job::Pour(Reservoir::Fuel(1)),
        },
    );
    said(app, SiphonStarted { vehicle, tank: 1 });
    app.update();
    let siphon = looped(app, Layer::Held(Held::Siphon)).expect("the siphon");
    assert_eq!(siphon.sound.id, "V45");
    assert!(siphon.gain < 0.6 * pour);
    said(app, SiphonStopped { vehicle, tank: 1 });
    app.update();
    assert_eq!(held(app, Held::Siphon), None);

    // Steam is as loud as there is steam.
    app.world_mut().get_mut::<WearState>(vehicle).unwrap().steam = 1.0;
    app.update();
    let full = looped(app, Layer::Held(Held::Steam)).expect("steam");
    assert_eq!(full.sound.id, "V12");
    app.world_mut().get_mut::<WearState>(vehicle).unwrap().steam = 0.5;
    app.update();
    let half = looped(app, Layer::Held(Held::Steam)).expect("steam").gain;
    assert!((half / full.gain - 0.5).abs() < 1e-3);
    app.world_mut().get_mut::<WearState>(vehicle).unwrap().steam = 0.0;
    app.update();
    assert_eq!(held(app, Held::Steam), None);
    assert!(shots(app).is_empty(), "a held loop is not a one-shot");
}

/// What is seen and not told: a door opens with its latch at once and
/// closes with a slam timed to meet the end of its travel, a seat
/// creaks when it is taken, and each sweep of the wipers is one sound.
#[test]
fn panels_seats_and_wipers_are_heard_as_they_move() {
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let (door, hood) = (panel(&app, "door_fl"), panel(&app, "hood"));
    let seconds = |app: &App, panel: usize| def(app).panels[panel].seconds;
    let set = |app: &mut App, panel: usize, open: bool| {
        app.world_mut().get_mut::<Panels>(vehicle).unwrap().0[panel].set(open);
        app.update();
    };
    let travel = |app: &mut App, panel: usize| {
        let seconds = def(app).panels[panel].seconds;
        let mut panels = app.world_mut().get_mut::<Panels>(vehicle).unwrap();
        while panels.0[panel].step(FRAME, seconds).is_none() {}
        app.update();
    };
    let lands = |app: &App| app.world().resource::<Mix>().shots[0].lands_in;

    set(&mut app, door, true);
    assert_eq!(lands(&app), None, "the latch, as it begins");
    assert_eq!(shots(&mut app), ["V29"]);
    travel(&mut app, door);
    assert!(shots(&mut app).is_empty(), "nothing more for arriving");
    set(&mut app, door, false);
    let slam = lands(&app).expect("the slam is timed");
    assert!((slam - seconds(&app, door)).abs() < 1e-3, "{slam}");
    assert_eq!(shots(&mut app), ["V30"]);
    travel(&mut app, door);

    set(&mut app, hood, true);
    assert_eq!(shots(&mut app), ["V31"]);
    travel(&mut app, hood);
    set(&mut app, hood, false);
    let slam = lands(&app).expect("the hood's slam is timed");
    assert!((slam - seconds(&app, hood)).abs() < 1e-3, "{slam}");
    assert_eq!(shots(&mut app), ["V32"]);

    // Turned round a third of the way open, the slam comes sooner.
    let mut panels = app.world_mut().get_mut::<Panels>(vehicle).unwrap();
    panels.0[door].set(true);
    for _ in 0..12 {
        panels.0[door].step(FRAME, 0.6);
    }
    app.update();
    shots(&mut app);
    set(&mut app, door, false);
    let sooner = lands(&app).expect("timed");
    assert!(
        sooner > 0.0 && sooner < 0.5 * seconds(&app, door),
        "{sooner}"
    );
    shots(&mut app);

    let who = app.world_mut().spawn_empty().id();
    let mut seats = app.world_mut().get_mut::<Occupants>(vehicle).unwrap();
    assert!(seats.take(0, who, 80.0));
    app.update();
    assert_eq!(shots(&mut app), ["V41"]);
    app.world_mut()
        .get_mut::<Occupants>(vehicle)
        .unwrap()
        .leave(who);
    app.update();
    assert!(shots(&mut app).is_empty(), "leaving a seat is silent");

    // 0 parked; a sweep out to 0.5 and one back.
    let mut wipe = |phase: f32| {
        app.world_mut().get_mut::<Cab>(vehicle).unwrap().wiper_phase = phase;
        app.update();
        shots(&mut app)
    };
    assert_eq!(wipe(0.02), ["V38"], "leaving the rest");
    assert!(wipe(0.3).is_empty());
    assert_eq!(wipe(0.51), ["V38"], "turning at the far end");
    assert!(wipe(0.9).is_empty());
    assert_eq!(wipe(0.01), ["V38"], "round again");
    assert!(wipe(0.4).is_empty());
    assert_eq!(wipe(0.6), ["V38"]);
    assert!(wipe(0.0).is_empty(), "parked");
    assert!(wipe(0.0).is_empty());
}

/// The starter at speed 1.0, 0.7 and 0.55: which loop and what pitch;
/// below that it does not turn and the click is all there is.
#[test]
fn the_starter_drags_on_a_weak_battery() {
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let mut crank = |speed: f32| {
        app.world_mut()
            .get_mut::<EngineState>(vehicle)
            .unwrap()
            .cranking = speed > 0.0;
        app.world_mut()
            .get_mut::<WearState>(vehicle)
            .unwrap()
            .starter_speed = speed;
        app.update();
        let strong = looped(&app, Layer::StarterStrong);
        let weak = looped(&app, Layer::StarterWeak);
        (strong, weak)
    };
    let (strong, weak) = crank(1.0);
    let strong = strong.expect("the strong loop");
    assert_eq!((strong.sound.id, strong.pitch), ("V01", 1.0));
    assert!(weak.is_none());

    let (strong, weak) = crank(0.7);
    let (strong, weak) = (strong.expect("both"), weak.expect("both"));
    assert_eq!(weak.sound.id, "V02");
    assert!(strong.pitch < 1.0 && strong.pitch == weak.pitch);

    let (strong, weak) = crank(0.55);
    let weak = weak.expect("the weak loop");
    assert!(strong.is_none());
    assert!((weak.pitch - 0.8).abs() < 1e-4);

    let (strong, weak) = crank(0.0);
    assert!(strong.is_none() && weak.is_none());
    assert_eq!(said(&mut app, StarterClick { vehicle }), ["V03"]);
    assert!(loops(&app).is_empty());
}

/// Starting: the catch over the loops, which come in under it after a
/// moment. Stopping: the loops go under the run-down. An engine that is
/// already running when it is first heard is simply running.
#[test]
fn the_engine_comes_in_under_the_catch_and_goes_under_the_stop() {
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let engine = def(&app).audio.as_ref().unwrap().engine.clone();
    let idle = |app: &App| looped(app, Layer::Engine(0)).map_or(0.0, |idle| idle.gain);
    let run = |app: &mut App, running: bool| {
        let mut state = app.world_mut().get_mut::<EngineState>(vehicle).unwrap();
        state.running = running;
        state.rpm = if running { 700.0 } else { 0.0 };
    };

    run(&mut app, true);
    assert_eq!(said(&mut app, EngineStarted { vehicle }), ["V04"]);
    frames(&mut app, engine.catch_delay_s - 0.1);
    assert_eq!(idle(&app), 0.0, "the catch alone at first");
    frames(&mut app, 0.1 + 0.5 * engine.catch_s);
    let rising = idle(&app);
    frames(&mut app, 0.5 * engine.catch_s + 0.3);
    let full = idle(&app);
    assert!(rising > 0.0 && rising < full, "{rising} of {full}");
    // The engine and the exhaust share its power.
    let pipe = looped(&app, Layer::Exhaust(0)).expect("the exhaust");
    let share = engine.exhaust_share;
    let both = full * full / (1.0 - share);
    assert!((pipe.gain * pipe.gain / both - share).abs() < 0.1 * share);

    run(&mut app, false);
    assert_eq!(said(&mut app, EngineStopped { vehicle }), ["V10"]);
    frames(&mut app, 0.5 * engine.stop_s);
    let falling = idle(&app);
    assert!(falling > 0.0 && falling < full);
    frames(&mut app, 0.5 * engine.stop_s + 0.1);
    assert!(loops(&app).is_empty(), "silent once it has stopped");

    // A stall cuts it quicker than switching it off.
    run(&mut app, true);
    frames(&mut app, engine.catch_delay_s + engine.catch_s + 0.2);
    run(&mut app, false);
    assert_eq!(said(&mut app, EngineStalled { vehicle }), ["V11"]);
    frames(&mut app, engine.stall_s + 0.05);
    assert!(loops(&app).is_empty());

    // Already running when first heard.
    let other = jeep(&mut app, Vec3::new(8.0, 0.0, 0.0));
    app.world_mut().entity_mut(other).remove::<Sounding>();
    let mut state = app.world_mut().get_mut::<EngineState>(other).unwrap();
    state.running = true;
    state.rpm = 700.0;
    frames(&mut app, 0.1);
    let running = loops(&app)
        .into_iter()
        .any(|playing| playing.vehicle == other && playing.layer == Layer::Engine(0));
    assert!(running);
    assert!(shots(&mut app).is_empty());
}

/// On the road: each kind of ground's loop on both axles, nothing when
/// stopped, the skid only with the wheels locked on hard ground, the
/// squeal only under the brake at a crawl, the canvas at speed.
#[test]
fn the_road_is_heard_through_the_tyres() {
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let radius = def(&app).wheels.radius;
    let mut drive = |surface: Surface, speed: f32, locked: bool, brake: f32| {
        let mut gear = app.world_mut().get_mut::<RunningGear>(vehicle).unwrap();
        gear.speed = speed;
        for wheel in &mut gear.wheels {
            wheel.surface = Some(surface);
            wheel.spin = if locked { 0.0 } else { speed / radius };
            wheel.slip_ratio = if locked { -1.0 } else { 0.0 };
        }
        app.world_mut()
            .get_mut::<VehicleControls>(vehicle)
            .unwrap()
            .brake = brake;
        app.update();
        loops(&app)
    };
    let tyres = |loops: &[Loop]| -> Vec<(usize, &'static str)> {
        let mut tyres: Vec<_> = loops
            .iter()
            .filter_map(|playing| match playing.layer {
                Layer::Tyre { axle, sound } => Some((axle, sound)),
                _ => None,
            })
            .collect();
        tyres.sort_unstable();
        tyres
    };
    let has = |loops: &[Loop], layer: Layer| loops.iter().any(|playing| playing.layer == layer);

    let cases = [
        (Surface::Tarmac, "V23"),
        (Surface::Gravel, "V24"),
        (Surface::Grass, "V25"),
        (Surface::Mud, "V26"),
    ];
    for (surface, id) in cases {
        let rolling = drive(surface, 12.0, false, 0.0);
        assert_eq!(tyres(&rolling), [(0, id), (1, id)], "{surface:?}");
        assert!(
            rolling
                .iter()
                .all(|playing| playing.class != Class::Rolling || playing.sound.id == id)
        );
        let stopped = drive(surface, 0.0, false, 0.0);
        assert!(tyres(&stopped).is_empty(), "{surface:?} stopped");
    }

    // Locked on tarmac at speed: the skid and no rolling. On gravel: the
    // gravel, thrown about, and no skid.
    let skid = drive(Surface::Tarmac, 12.0, true, 1.0);
    assert_eq!(tyres(&skid), [(0, "V27"), (1, "V27")]);
    let loose = drive(Surface::Gravel, 12.0, true, 1.0);
    assert_eq!(tyres(&loose), [(0, "V24"), (1, "V24")]);

    // The brakes squeal at a crawl and not at speed or with the pedal up.
    assert!(has(&drive(Surface::Tarmac, 2.0, false, 0.6), Layer::Squeal));
    assert!(!has(
        &drive(Surface::Tarmac, 12.0, false, 0.6),
        Layer::Squeal
    ));
    assert!(!has(
        &drive(Surface::Tarmac, 2.0, false, 0.0),
        Layer::Squeal
    ));

    // The canvas above 40 km/h, the rattle on rough ground at speed.
    assert!(!has(
        &drive(Surface::Tarmac, 9.0, false, 0.0),
        Layer::Canvas
    ));
    assert!(has(
        &drive(Surface::Tarmac, 22.0, false, 0.0),
        Layer::Canvas
    ));
    assert!(!has(
        &drive(Surface::Tarmac, 15.0, false, 0.0),
        Layer::Rattle
    ));
    for _ in 0..30 {
        drive(Surface::Mud, 15.0, false, 0.0);
    }
    assert!(has(&drive(Surface::Mud, 15.0, false, 0.0), Layer::Rattle));

    // A flat tyre's loop is lower.
    let pitch = |loops: &[Loop]| {
        let front = Layer::Tyre {
            axle: 0,
            sound: "V23",
        };
        let front = loops.iter().find(|playing| playing.layer == front);
        front.expect("the front tyres").pitch
    };
    let before = pitch(&drive(Surface::Tarmac, 10.0, false, 0.0));
    let wheel = slot(&app, "wheel_fl");
    let mut parts = app.world_mut().get_mut::<Parts>(vehicle).unwrap();
    let tyre = parts.slots[wheel].as_mut().expect("the wheel is fitted");
    tyre.puncture = Some(0.0);
    assert!(tyre.flat());
    app.update();
    assert!(pitch(&loops(&app)) < before);
}

/// A wheel that comes up hard against its load knocks once.
#[test]
fn a_hard_landing_knocks_once() {
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let rest = def(&app).mass_kg * super::GRAVITY / 4.0;
    let mut load = |times: f32| {
        app.world_mut()
            .get_mut::<RunningGear>(vehicle)
            .unwrap()
            .wheels[1]
            .load = rest * times;
        app.update();
        shots(&mut app)
    };
    assert!(load(1.5).is_empty());
    assert_eq!(load(3.0), ["V20"]);
    assert!(load(3.5).is_empty(), "still down on it");
    assert!(load(1.0).is_empty());
    assert!(load(3.0).is_empty(), "too soon after the last");
}

/// Inside against outside: with the doors shut and the top on the
/// engine is low-passed and quieter for who sits in the cab and the
/// switches are close; with a door open, or the top off, it is brighter.
/// The same cab is cover from the rain.
#[test]
fn the_cab_changes_what_is_heard() {
    // The driver's head.
    let head = {
        let app = app_heard_from(BESIDE);
        let def = def(&app);
        let node = def.model.index(&def.seats[0].socket).unwrap();
        def.model.to_root(node, |_, rest| *rest).translation + Vec3::Y * 0.65
    };
    let heard = |ear: Vec3, door: bool, top: bool| {
        let mut app = app_heard_from(ear);
        {
            let mut defs = app.world_mut().resource_mut::<Definitions>();
            let id = defs.find("uaz469").unwrap();
            defs.get_mut(id).audio.as_mut().unwrap().soft_top = top;
        }
        let vehicle = jeep(&mut app, Vec3::ZERO);
        let mut state = app.world_mut().get_mut::<EngineState>(vehicle).unwrap();
        state.running = true;
        state.rpm = 700.0;
        // Under load, so that the engine's own low-pass is out of the
        // way of the cab's.
        state.throttle = 1.0;
        state.load = 1.0;
        if door {
            let panel = panel(&app, "door_fl");
            let mut panels = app.world_mut().get_mut::<Panels>(vehicle).unwrap();
            panels.0[panel].set(true);
            while panels.0[panel].step(FRAME, 0.6).is_none() {}
        }
        frames(&mut app, 2.5);
        shots(&mut app);
        let engine = looped(&app, Layer::Engine(0)).expect("the idle");
        let click = SwitchClicked {
            vehicle,
            control: Control::Wipers,
        };
        app.world_mut().write_message(click);
        app.update();
        let switch = app.world().resource::<Mix>().shots[0];
        let sounding = app.world().get::<Sounding>(vehicle).unwrap();
        let cover = app.world().resource::<CabCover>().0;
        (engine, switch, sounding.inside, cover)
    };

    let (engine_in, switch_in, inside, cover) = heard(head, false, true);
    assert_eq!((inside, cover), (1.0, 1.0));
    let (engine_out, switch_out, outside, no_cover) = heard(BESIDE, false, true);
    assert_eq!((outside, no_cover), (0.0, 0.0));
    let muffle = def(&app_heard_from(BESIDE))
        .audio
        .as_ref()
        .unwrap()
        .cabin
        .clone();
    assert!((engine_in.cutoff_hz - muffle.outside_heard_inside.cutoff_hz).abs() < 1.0);
    assert!(engine_out.cutoff_hz > 2.0 * engine_in.cutoff_hz);
    let quieter = super::engine::amp(muffle.outside_heard_inside.gain_db);
    assert!((engine_in.gain / engine_out.gain - quieter).abs() < 1e-3);
    // The switch: close and clear inside, quiet and dull outside.
    assert_eq!(switch_in.cutoff_hz, super::cabin::OPEN_HZ);
    assert!((switch_out.cutoff_hz - muffle.inside_heard_outside.cutoff_hz).abs() < 1.0);
    assert!(switch_in.gain > 4.0 * switch_out.gain);

    let (engine_door, switch_door, ..) = heard(head, true, true);
    assert!(engine_door.cutoff_hz > engine_in.cutoff_hz);
    assert!(engine_door.gain > engine_in.gain);
    assert_eq!(switch_door.gain, switch_in.gain);
    let (_, through_door, ..) = heard(BESIDE, true, true);
    assert!(through_door.gain > switch_out.gain);
    assert!(through_door.cutoff_hz > switch_out.cutoff_hz);

    let (engine_topless, _, inside, cover) = heard(head, false, false);
    assert_eq!((inside, cover), (1.0, 0.0), "no top, no cover");
    assert!(engine_topless.cutoff_hz > engine_door.cutoff_hz);

    // Getting in is eased: half way after half the time.
    let mut app = app_heard_from(BESIDE);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    app.insert_resource(Ear(Some(head)));
    frames(&mut app, 0.5 * muffle.ease_s);
    let inside = app.world().get::<Sounding>(vehicle).unwrap().inside;
    assert!((inside - 0.5).abs() < 0.1, "{inside}");
}

/// Nothing is asked for beyond its class's cut-off, and a class fades
/// over the last tenth of the way there.
#[test]
fn nothing_plays_beyond_its_cut_off() {
    assert_eq!(super::carried(100.0, 89.0), 1.0);
    let fading = super::carried(100.0, 95.0);
    assert!(fading > 0.0 && fading < 1.0);
    assert_eq!(super::carried(100.0, 100.0), 0.0);

    let run = |distance: f32| {
        let mut app = app_heard_from(Vec3::new(distance, 1.5, 0.0));
        let vehicle = jeep(&mut app, Vec3::ZERO);
        let mut state = app.world_mut().get_mut::<EngineState>(vehicle).unwrap();
        state.running = true;
        state.rpm = 2_000.0;
        let radius = def(&app).wheels.radius;
        let mut gear = app.world_mut().get_mut::<RunningGear>(vehicle).unwrap();
        gear.speed = 15.0;
        gear.wheels
            .iter_mut()
            .for_each(|wheel| wheel.spin = 15.0 / radius);
        app.world_mut().write_message(HornStarted { vehicle });
        frames(&mut app, 2.0);
        shots(&mut app);
        let click = SwitchClicked {
            vehicle,
            control: Control::Lights,
        };
        app.world_mut().write_message(click);
        let hit = ImpactTaken {
            vehicle,
            zone: Zone::Rear,
            strength: 40.0,
        };
        let shots = said(&mut app, hit);
        let classes: Vec<Class> = loops(&app).iter().map(|playing| playing.class).collect();
        (shots, classes)
    };
    let reach = def(&app_heard_from(BESIDE))
        .audio
        .as_ref()
        .unwrap()
        .reach
        .clone();
    let cut = |class: Class| reach[&class].cut_off;

    let (shots, classes) = run(10.0);
    assert_eq!(shots, ["V37", "V28"]);
    assert!(classes.contains(&Class::Engine) && classes.contains(&Class::Rolling));
    // Past the cab's cut-off: no switch; the rest still.
    let (shots, classes) = run(cut(Class::Cab) + 5.0);
    assert_eq!(shots, ["V28"]);
    assert!(classes.contains(&Class::Rolling) && classes.contains(&Class::Horn));
    // Past the body's and the tyres': the engine and the horn only.
    let (shots, classes) = run(cut(Class::Rolling).max(cut(Class::Body)) + 5.0);
    assert!(shots.is_empty());
    assert!(
        classes
            .iter()
            .all(|class| matches!(class, Class::Engine | Class::Horn))
    );
    assert!(classes.contains(&Class::Engine));
    // Past the engine's: the horn alone, and past that nothing.
    let (_, classes) = run(cut(Class::Engine) + 5.0);
    assert!(!classes.is_empty() && classes.iter().all(|class| *class == Class::Horn));
    let (shots, classes) = run(cut(Class::Horn) + 5.0);
    assert!(shots.is_empty() && classes.is_empty());
}

/// A vehicle without an `audio` block is silent whatever it does.
#[test]
fn a_vehicle_without_the_block_is_silent() {
    let mut app = app_heard_from(BESIDE);
    {
        let mut defs = app.world_mut().resource_mut::<Definitions>();
        let id = defs.find("uaz469").unwrap();
        defs.get_mut(id).audio = None;
    }
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let mut state = app.world_mut().get_mut::<EngineState>(vehicle).unwrap();
    state.running = true;
    state.rpm = 2_000.0;
    app.world_mut().write_message(HornStarted { vehicle });
    assert!(said(&mut app, Backfire { vehicle }).is_empty());
    frames(&mut app, 0.5);
    assert!(loops(&app).is_empty());
    assert!(app.world().get::<Sounding>(vehicle).is_none());
}

/// The voices asked for with one jeep and with five, all running on a
/// gravel road with the listener among them: within the pool.
#[test]
fn five_jeeps_fit_the_pool() {
    let count = |jeeps: usize| {
        let mut app = app_heard_from(Vec3::new(0.0, 1.5, 6.0));
        let radius = def(&app).wheels.radius;
        for index in 0..jeeps {
            let vehicle = jeep(&mut app, Vec3::new(4.0 * index as f32 - 8.0, 0.0, 0.0));
            let mut state = app.world_mut().get_mut::<EngineState>(vehicle).unwrap();
            state.running = true;
            state.rpm = 2_000.0;
            state.throttle = 0.5;
            state.load = 0.5;
            state.gear = Gear::Third;
            state.clutch = 1.0;
            let mut gear = app.world_mut().get_mut::<RunningGear>(vehicle).unwrap();
            gear.speed = 17.0;
            for wheel in &mut gear.wheels {
                wheel.spin = 17.0 / radius;
                wheel.surface = Some(Surface::Gravel);
            }
            app.world_mut().write_message(HornStarted { vehicle });
        }
        frames(&mut app, 0.5);
        let started = std::time::Instant::now();
        frames(&mut app, 2.0);
        let cost = started.elapsed().as_secs_f64() / 120.0;
        let voices = loops(&app).len();
        println!(
            "{jeeps} jeeps: {voices} loops, {:.1} us a frame to mix",
            cost * 1e6
        );
        voices
    };
    let one = count(1);
    let five = count(5);
    // Two engine layers at the engine and the exhaust, two axles, the
    // rattle, the canvas and the horn.
    assert!(one <= 12, "{one}");
    assert_eq!(five, 5 * one);
    assert!(five <= 96, "{five} voices for a pool of 96");
}

/// With none of the files built everything is asked for and nothing is
/// played: no voice, no error.
#[test]
fn missing_files_are_silent() {
    let mut app = app_heard_from(BESIDE);
    app.insert_resource(SoundBank::load());
    voices::build_silent(&mut app);
    let vehicle = jeep(&mut app, Vec3::ZERO);
    let mut state = app.world_mut().get_mut::<EngineState>(vehicle).unwrap();
    state.running = true;
    state.rpm = 1_500.0;
    app.world_mut().write_message(HornStarted { vehicle });
    app.world_mut().write_message(Backfire { vehicle });
    frames(&mut app, 0.5);
    assert!(!loops(&app).is_empty(), "asked for");
    assert!(app.world().resource::<Mix>().shots.is_empty(), "taken");
    assert_eq!(app.world().resource::<super::debug::Desk>().voices, 0);
    let bank = app.world().resource::<SoundBank>();
    let nothing = crate::audio::engine::Sound::named("vehicle/none", "V99");
    assert!(!bank.present(nothing));
}

/// The loop a job is heard as.
#[test]
fn each_job_has_its_tool() {
    let app = app_heard_from(BESIDE);
    let def = def(&app);
    let spare = slot(&app, "wheel_fl");
    assert_eq!(cues::job_sound(def, Job::Fit(spare)).0, Held::WheelNuts);
    assert_eq!(cues::job_sound(def, Job::Siphon(0)).0, Held::Siphon);
    let (held, about) = cues::job_sound(def, Job::RepairEngine);
    assert_eq!(held, Held::Wrench);
    assert_eq!(about.slot, Some(slot(&app, "plugs")));
    // An impact is louder the faster it was.
    let audio = def.audio.as_ref().unwrap();
    let gain = |kmh: f32| cues::impact_gain(audio.impact_gain_db, audio.impact_kmh, kmh);
    assert!(gain(5.0) < gain(20.0) && gain(20.0) < gain(50.0));
    assert_eq!(gain(80.0), 1.0);
}
