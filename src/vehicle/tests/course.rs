/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoff V2, run headless on the test course with the real
//! UAZ-469 data, driven through handoff V3's engine and gears (its own
//! checks are in `super::engine`). Each prints what it measured (`cargo test vehicle::tests
//! -- --nocapture`); the numbers in
//! `docs/decisions/0027-suspension-tyres.md` are these.

use std::time::{Duration, Instant};

use avian3d::prelude::*;
use bevy::{mesh::MeshPlugin, prelude::*, time::TimeUpdateStrategy};

use crate::{
    physics::{FIXED_HZ, GRAVITY},
    vehicle::{
        AutoClutch, Definitions, Drivetrain, Occupants, RunningGear, VehicleControls, body,
        debug::{
            checks::{self, Check, CheckRun, Parked},
            course,
        },
        definition::{parts::Role, powertrain::Gear},
        dynamics::{self, StepCost},
        parts::Parts,
        powertrain,
        tests::jeep_def,
        vehicle,
    },
    world::terrain::{Surface, ground::SurfaceWater},
};

/// The course with nothing drawn, and the vehicle's systems.
pub(super) fn course_app(frames_a_second: f64) -> App {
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
        1.0 / frames_a_second,
    )))
    .insert_resource(Definitions::load());
    body::build(&mut app);
    dynamics::build(&mut app);
    powertrain::build(&mut app);
    crate::vehicle::wear::build(&mut app);
    crate::vehicle::parts::build(&mut app);
    crate::vehicle::access::build(&mut app);
    checks::build(&mut app);
    for piece in course::pieces() {
        app.world_mut().spawn(course::body(&piece, Vec3::ZERO));
    }
    app.finish();
    app.cleanup();
    // The first update only initialises time.
    app.update();
    app
}

thread_local! {
    /// The vehicle the next rigs and runs are of: the jeep, unless a
    /// test of another says so with [`of`] (handoff VT1).
    pub(super) static VEHICLE: std::cell::Cell<&'static str> =
        const { std::cell::Cell::new("uaz469") };
}

thread_local! {
    /// The cargo the next rigs' and runs' vehicles carry, kg, at the
    /// cargo's socket (handoff V8).
    pub(super) static LOAD: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Runs `run` with its rigs and checks carrying `kg` of cargo.
pub(super) fn laden<T>(kg: f32, run: impl FnOnce() -> T) -> T {
    LOAD.set(kg);
    let out = run();
    LOAD.set(0.0);
    out
}

/// Runs `run` with its rigs and checks made of the named vehicle.
pub(super) fn of<T>(vehicle: &'static str, run: impl FnOnce() -> T) -> T {
    VEHICLE.set(vehicle);
    let out = run();
    VEHICLE.set("uaz469");
    out
}

/// A UAZ-469 (or the vehicle a test asked for) on the course, where `at`
/// puts it.
pub(super) fn jeep(app: &mut App, at: Transform) -> Entity {
    let defs = app.world().resource::<Definitions>();
    let def = defs.find(VEHICLE.get()).unwrap();
    let bundle = vehicle(defs, def, 0, at);
    let kg = LOAD.get();
    let cargo = (kg > 0.0).then(|| crate::vehicle::cargo::Cargo {
        store: crate::vehicle::cargo::store_of(Entity::PLACEHOLDER),
        kg,
        loads: vec![(defs.get(def).rig.cargo.at, kg)],
        stowed: Vec::new(),
        open: false,
    });
    let entity = app.world_mut().spawn(bundle).id();
    if let Some(cargo) = cargo {
        app.world_mut().entity_mut(entity).insert(cargo);
    }
    entity
}

/// Soaked: rain on wet ground.
pub(super) const SOAKED: SurfaceWater = SurfaceWater {
    soak: 1.0,
    film: 1.0,
    puddles: 0.5,
    rain: 1.0,
};

/// Runs a check to its end at `frames_a_second` and hands back the run.
pub(super) fn run_at(check: Check, frames_a_second: f64, water: Option<SurfaceWater>) -> CheckRun {
    run_laden(check, frames_a_second, water, &[])
}

/// Runs a check with someone of `kg` in each of the named seats.
pub(super) fn run_laden(
    check: Check,
    frames_a_second: f64,
    water: Option<SurfaceWater>,
    aboard: &[(&str, f32)],
) -> CheckRun {
    run_prepared(check, frames_a_second, water, aboard, &|_| {})
}

/// Runs a check on a jeep whose parts `prepare` has seen to first: worn,
/// holed or short of something (handoff V7).
pub(super) fn run_prepared(
    check: Check,
    frames_a_second: f64,
    water: Option<SurfaceWater>,
    aboard: &[(&str, f32)],
    prepare: &dyn Fn(&mut Parts),
) -> CheckRun {
    let mut app = course_app(frames_a_second);
    if let Some(water) = water {
        app.insert_resource(water);
    }
    let entity = jeep(&mut app, check.station());
    app.update();
    if !aboard.is_empty() {
        let world = app.world_mut();
        let seats: Vec<(usize, f32, Entity)> = {
            let defs = world.resource::<Definitions>();
            let def = defs.get(defs.find(VEHICLE.get()).unwrap());
            aboard
                .iter()
                .map(|(seat, kg)| (def.seat(seat).unwrap(), *kg))
                .collect::<Vec<_>>()
                .into_iter()
                .map(|(seat, kg)| (seat, kg, world.spawn_empty().id()))
                .collect()
        };
        let mut occupants = world.get_mut::<Occupants>(entity).unwrap();
        for (seat, kg, who) in seats {
            assert!(occupants.take(seat, who, kg));
        }
        app.update();
        let def_mass = {
            let defs = app.world().resource::<Definitions>();
            defs.get(defs.find(VEHICLE.get()).unwrap()).mass_kg
        };
        let laden = app.world().get::<Mass>(entity).unwrap().0;
        let added: f32 = aboard.iter().map(|(_, kg)| kg).sum();
        assert!(
            (laden - def_mass - added).abs() < 1e-3,
            "the body weighs {laden}"
        );
    }
    let world = app.world_mut();
    let def = {
        let defs = world.resource::<Definitions>();
        defs.get(defs.find(VEHICLE.get()).unwrap()).clone()
    };
    checks::begin(
        &mut world.commands(),
        entity,
        &def,
        check,
        Vec3::ZERO,
        false,
    );
    world.flush();
    // The check makes the jeep complete: what is wrong with it comes
    // after.
    prepare(&mut world.get_mut::<Parts>(entity).unwrap());
    // Five minutes of the course's time at most.
    for _ in 0..(300.0 * frames_a_second) as usize {
        app.update();
        let run = app.world().get::<CheckRun>(entity).unwrap();
        if run.done {
            let wet = if water.is_some() { " (soaked)" } else { "" };
            println!("{}{wet}: {}", check.name(), run.summary());
            return run.clone();
        }
    }
    panic!("{} did not finish", check.name());
}

pub(super) fn run(check: Check) -> CheckRun {
    run_at(check, FIXED_HZ, None)
}

pub(super) fn value(run: &CheckRun, name: &str) -> f32 {
    run.value(name)
        .unwrap_or_else(|| panic!("{} measured no {name}", run.check.name()))
}

/// Rest: level, 0.300 m under the axles, no jitter, asleep within 3 s.
#[test]
fn rests_level_and_sleeps() {
    let run = run(Check::Rest);
    let asleep = value(&run, "asleep_s");
    assert!(asleep > 0.0 && asleep <= 3.0, "asleep after {asleep} s");
    assert!((value(&run, "clearance_m") - 0.300).abs() < 0.002);
    assert!(value(&run, "tilt_deg") < 0.1);
    assert!(value(&run, "moved_mm") < 2.0);
    assert!(value(&run, "fastest_mm_s") < 20.0, "it jittered");
}

/// Dropped from 0.5 m and 1.5 m: one overshoot, settled within 1.5 s.
#[test]
fn settles_after_a_drop() {
    let runs = [0.5, 1.5].map(|height| (height, run(Check::Drop(height))));
    for (height, run) in runs {
        assert!(
            value(&run, "overshoots") <= 1.0,
            "from {height} m it overshot {} times",
            value(&run, "overshoots")
        );
        assert!(
            value(&run, "settled_s") <= 1.5,
            "from {height} m it took {} s to settle",
            value(&run, "settled_s")
        );
        // The hull's lowest point is 0.510 m up: it never reaches the
        // ground.
        assert!(value(&run, "lowest_mm") > -300.0);
        assert!(value(&run, "rests_mm").abs() < 3.0);
        assert!(value(&run, "tilt_deg") < 0.2);
    }
}

/// Coasting in neutral from 50 km/h on flat tarmac: the distance is
/// recorded. Rolling resistance 0.015 and the drag of 1.0 on 2.9 m²
/// (handoff V3's, tuned for the top speed) stop 1,650 kg in 411 m (the two
/// forces integrated by hand); the four wheels' spin adds 4 % to what has
/// to be stopped, which makes it about 428 m, and the last metres are
/// rolled at a crawl. The model is held to that.
#[test]
fn rolls_down_from_50() {
    let run = run(Check::RollDown);
    let distance = value(&run, "distance_m");
    assert!((distance - 432.0).abs() < 20.0, "{distance} m");
}

/// Braking from 60 km/h on each surface, dry and soaked: the distance is
/// recorded, the fronts lock before the rears, and it stops straight.
#[test]
fn brakes_from_60() {
    let mut dry_tarmac = 0.0;
    for surface in [
        Surface::Tarmac,
        Surface::Gravel,
        Surface::Grass,
        Surface::Mud,
        Surface::Sand,
    ] {
        for water in [None, Some(SOAKED)] {
            // Wet is asked for on tarmac only; the loose lanes are run wet
            // as well to show their factor.
            let run = run_at(Check::Brake(surface), FIXED_HZ, water);
            let (front, rear) = (value(&run, "front_locked_s"), value(&run, "rear_locked_s"));
            assert!(
                rear < 0.0 || (front >= 0.0 && front <= rear),
                "{surface:?}: rears locked at {rear} s, fronts at {front} s"
            );
            assert!(value(&run, "yawed_deg") < 10.0, "{surface:?}: it turned");
            let distance = value(&run, "distance_at_60_m");
            if surface == Surface::Tarmac && water.is_none() {
                dry_tarmac = distance;
                // Peak 0.8 g: 17.7 m from 60 km/h if held all the way.
                assert!(value(&run, "peak_g") <= 0.9);
                assert!((15.0..24.0).contains(&distance), "{distance} m");
            } else {
                assert!(distance > dry_tarmac, "{surface:?}: {distance} m");
            }
        }
    }
}

/// The 20 m circle: it slides, tips, or (an open differential and a
/// lightened inner wheel) spins its power away, whichever the chassis
/// does; the result is recorded, with the rear axle driving and with
/// both.
#[test]
fn circles_until_it_slides_or_tips() {
    for four in [false, true] {
        let run = run(Check::Circle { four });
        let ended = value(&run, "ended");
        assert!(ended > 0.0, "it neither slid nor tipped nor ran out");
        let most = value(&run, "most_g");
        assert!((0.6..0.95).contains(&most), "{most} g");
    }
}

/// The slalom at 40 and 60 km/h: it rolls, recovers, and does not flip at
/// 40.
#[test]
fn slaloms() {
    let slow = run(Check::Slalom(40.0));
    assert_eq!(value(&slow, "flipped"), 0.0);
    assert_eq!(value(&slow, "spun"), 0.0);
    assert!(value(&slow, "most_roll_deg") > 0.5, "the body did not roll");
    assert!(value(&slow, "roll_after_deg") < 1.0, "it did not recover");
    assert!(value(&slow, "nearest_cone_m") > 1.0, "it hit a cone");
    let fast = run(Check::Slalom(60.0));
    assert_eq!(value(&fast, "flipped"), 0.0);
    assert_eq!(value(&fast, "spun"), 0.0);
    assert!(value(&fast, "most_roll_deg") > value(&slow, "most_roll_deg"));
    assert!(value(&fast, "roll_after_deg") < 1.0, "it did not recover");
}

/// The slalom at 40 km/h with five aboard (400 kg at the seats' sockets,
/// above the centre of mass): it leans more than empty and stays on its
/// wheels (handoff V4).
#[test]
fn slaloms_with_five_aboard() {
    let empty = run(Check::Slalom(40.0));
    let five = [
        ("driver", 80.0),
        ("passenger", 80.0),
        ("rear_left", 80.0),
        ("rear_middle", 80.0),
        ("rear_right", 80.0),
    ];
    let laden = run_laden(Check::Slalom(40.0), FIXED_HZ, None, &five);
    assert_eq!(value(&laden, "flipped"), 0.0, "it went over");
    assert_eq!(value(&laden, "spun"), 0.0);
    assert!(value(&laden, "roll_after_deg") < 1.0, "it did not recover");
    assert!(
        value(&laden, "most_roll_deg") > value(&empty, "most_roll_deg"),
        "five people did not make it lean more"
    );
}

/// One wheel over 0.15 m at 20 km/h: the axle tilts, the body follows by
/// less.
#[test]
fn one_wheel_bump_tilts_the_axle() {
    let run = run(Check::Bump);
    let (front, rear) = (
        value(&run, "front_axle_tilt_deg"),
        value(&run, "rear_axle_tilt_deg"),
    );
    let body = value(&run, "body_roll_deg");
    // 0.15 m across a 1.442 m track is 5.9 degrees.
    assert!(front > 3.0 && rear > 3.0, "axles tilted {front} and {rear}");
    assert!(body > 0.3 && body < front, "the body rolled {body}");
    assert!(value(&run, "roll_after_deg") < 1.0);
}

/// Down 30 degrees of dirt, and along 20 degrees of side slope. (Up it is
/// handoff V3's: `super::engine`.)
#[test]
fn descends_and_crosses_slopes() {
    let descent = run(Check::Descent);
    assert_eq!(value(&descent, "down"), 1.0);
    assert!(value(&descent, "fastest_kmh") < 20.0, "it ran away");
    assert!(value(&descent, "yawed_deg") < 10.0);
    let side = run(Check::SideSlope);
    assert_eq!(value(&side, "tipped"), 0.0);
    assert!(value(&side, "along_m") > 60.0);
    assert!(value(&side, "least_uphill_load_n") > 0.0);
}

/// Parked on 25 degrees of tarmac on the handbrake: no creep in 30 s. The
/// handbrake is on the transmission, so with the rear axle alone this is
/// nose up the slope. (The other ways of parking are in `super::engine`.)
#[test]
fn parks_on_25_degrees() {
    let run = run(Check::Park {
        nose_down: false,
        with: Parked::Handbrake,
    });
    assert_eq!(value(&run, "held"), 1.0);
    assert!(
        value(&run, "moved_mm") < 1.0,
        "{} mm",
        value(&run, "moved_mm")
    );
}

/// People get into a jeep standing nose up on 25 degrees on its handbrake,
/// four seconds in: it stays. The body settles on its springs under them
/// (a few millimetres along the slope); from four seconds after that to
/// the end of the 30 it does not move. Hands back what it moved while
/// settling and after, millimetres. (The check's own `held` counts the
/// settling as movement.)
fn parks_with(aboard: &[(&str, f32)]) -> (f32, f32) {
    let mut app = course_app(FIXED_HZ);
    let check = Check::Park {
        nose_down: false,
        with: Parked::Handbrake,
    };
    let entity = jeep(&mut app, check.station());
    app.update();
    let world = app.world_mut();
    let def = {
        let defs = world.resource::<Definitions>();
        defs.get(defs.find("uaz469").unwrap()).clone()
    };
    checks::begin(
        &mut world.commands(),
        entity,
        &def,
        check,
        Vec3::ZERO,
        false,
    );
    world.flush();
    let place = |app: &App| app.world().get::<Transform>(entity).unwrap().translation;
    let (mut before, mut settled) = (Vec3::ZERO, Vec3::ZERO);
    for frame in 0..(300.0 * FIXED_HZ) as usize {
        if frame == 240 {
            before = place(&app);
            let world = app.world_mut();
            for (seat, kg) in aboard {
                let who = world.spawn_empty().id();
                let seat = def.seat(seat).unwrap();
                let mut occupants = world.get_mut::<Occupants>(entity).unwrap();
                assert!(occupants.take(seat, who, *kg));
            }
        }
        if frame == 480 {
            settled = place(&app);
        }
        app.update();
        let run = app.world().get::<CheckRun>(entity).unwrap();
        if run.done {
            let settling = settled.distance(before) * 1000.0;
            let after = place(&app).distance(settled) * 1000.0;
            println!(
                "park, {} aboard: {}  settled_mm {settling:.3}  after_mm {after:.3}",
                aboard.len(),
                run.summary()
            );
            return (settling, after);
        }
    }
    panic!("the check did not finish");
}

/// The driver gets into a jeep parked on 25 degrees (handoff V4's fault,
/// fixed in V5: the handbrake holds a torque, and the tyres of an axle
/// hold the ground together as their differential makes them).
#[test]
fn parks_on_25_degrees_with_someone_aboard() {
    let (settling, after) = parks_with(&[("driver", 80.0)]);
    assert!(
        settling < 10.0,
        "it slid {settling} mm as the driver got in"
    );
    assert!(after < 1.0, "it crept {after} mm");
}

/// The same with five aboard, 400 kg.
#[test]
fn parks_on_25_degrees_with_five_aboard() {
    let five = [
        ("driver", 80.0),
        ("passenger", 80.0),
        ("rear_left", 80.0),
        ("rear_middle", 80.0),
        ("rear_right", 80.0),
    ];
    let (settling, after) = parks_with(&five);
    assert!(settling < 25.0, "it slid {settling} mm as they got in");
    assert!(after < 1.0, "it crept {after} mm");
}

/// A 0.15 m kerb at walking pace: up without stopping.
#[test]
fn climbs_a_kerb() {
    let run = run(Check::Kerb);
    assert_eq!(value(&run, "climbed"), 1.0);
    assert!(value(&run, "slowest_kmh") > 0.5, "it snagged");
}

/// The step is the fixed one: braking and the circle come out the same at
/// 30, 60 and 144 frames a second (the circle to within 3.5 %).
#[test]
fn results_do_not_depend_on_the_frame_rate() {
    for (check, name) in [
        (Check::Brake(Surface::Tarmac), "distance_m"),
        (Check::Circle { four: false }, "most_g"),
    ] {
        let results: Vec<f32> = [30.0, 60.0, 144.0]
            .into_iter()
            .map(|rate| value(&run_at(check, rate, None), name))
            .collect();
        println!(
            "{} at 30, 60, 144 frames a second: {results:?}",
            check.name()
        );
        let (low, high) = results
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), &value| {
                (low.min(value), high.max(value))
            });
        // The circle's figure is where a slide begins, which a step's
        // difference in when the driver's hands move shifts: every rate
        // up to the step's gives one number and every rate above it
        // another, 1.2 % apart in handoff V3 and 2.9 % since V5's hold.
        assert!(
            (high - low) / low <= 0.035,
            "{}: {results:?} differ by more than 3.5 %",
            check.name()
        );
    }
}

/// A corner without its wheel drops onto its brake drum.
#[test]
fn a_corner_without_its_wheel_stands_on_its_drum() {
    let mut app = course_app(FIXED_HZ);
    let entity = jeep(&mut app, Transform::from_xyz(0.0, 0.0, 20.0));
    app.update();
    let slot = jeep_def()
        .fittings
        .as_ref()
        .and_then(|fittings| fittings.role(Role::Wheel(0)))
        .unwrap();
    app.world_mut()
        .get_mut::<Parts>(entity)
        .unwrap()
        .set(slot, false);
    for _ in 0..(4.0 * FIXED_HZ) as usize {
        app.update();
    }
    let world = app.world();
    let gear = world.get::<RunningGear>(entity).unwrap();
    let place = world.get::<Transform>(entity).unwrap();
    // The front left corner: the drum is 0.244 m shorter than the tyre.
    // A stiff body on four springs cannot twist to follow one low corner,
    // so the springs take up about a quarter of that and the corner comes
    // down by the rest.
    let corner = place.transform_point(Vec3::new(-0.721, 0.0, -1.19));
    println!(
        "wheel off: the corner stands {:.3} m lower, the drum carries {:.0} N",
        -corner.y, gear.wheels[0].load
    );
    assert!(gear.wheels[0].grounded && gear.wheels[0].load > 1000.0);
    // (Less since handoff V3: the rear axle's roll stop keeps the body
    // from leaning over the low corner as far as it did.)
    assert!((-0.20..-0.12).contains(&corner.y), "corner at {}", corner.y);
    assert!(world.get::<LinearVelocity>(entity).unwrap().length() < 0.05);
}

/// What the vehicle step costs: 1, 10 and 50 jeeps, moving and asleep.
/// Timed, so not part of the usual run:
/// `cargo test --release vehicle::tests::course::cost -- --ignored --nocapture`.
#[test]
#[ignore = "a timing; run it in release"]
fn cost() {
    cost_of("uaz469");
}

/// The same for every vehicle that drives (handoff VT1: one Ural-4320
/// beside one jeep):
/// `cargo test --release vehicle::tests::course::cost_of_each -- --ignored --nocapture`.
#[test]
#[ignore = "a timing; run it in release"]
fn cost_of_each() {
    let defs = Definitions::load();
    let driven: Vec<&'static str> = defs
        .iter()
        .filter(|(_, def)| def.chassis.is_some())
        .map(|(_, def)| &*def.id.clone().leak())
        .collect();
    for id in driven {
        of(id, || cost_of(id));
    }
}

fn cost_of(id: &'static str) {
    const STEPS: u32 = 600;
    let time = |count: usize, moving: bool| {
        let mut app = course_app(FIXED_HZ);
        let jeeps: Vec<Entity> = (0..count)
            .map(|i| {
                let (row, column) = (i / 10, i % 10);
                let at =
                    Transform::from_xyz(-27.0 + 6.0 * column as f32, 0.0, 40.0 - 8.0 * row as f32);
                jeep(&mut app, at)
            })
            .collect();
        app.update();
        // Engines running, the helper on the clutch.
        for &entity in &jeeps {
            let world = app.world_mut();
            let drivetrain = {
                let defs = world.resource::<Definitions>();
                let def = defs.get(defs.find(VEHICLE.get()).unwrap());
                Drivetrain::running(def.chassis.as_ref().unwrap(), def.wheels.nodes.len())
            };
            world
                .entity_mut(entity)
                .insert((drivetrain, AutoClutch(true)));
        }
        // Moving: about 30 km/h down the pad, weaving, so every tyre works
        // and no two meet.
        let drive = |app: &mut App, step: u32| {
            if !moving {
                return;
            }
            for &entity in &jeeps {
                let speed = app.world().get::<LinearVelocity>(entity).unwrap().length();
                *app.world_mut().get_mut::<VehicleControls>(entity).unwrap() = VehicleControls {
                    throttle: if speed < 8.0 { 0.6 } else { 0.2 },
                    steer: 0.3 * (step as f32 / FIXED_HZ as f32 * 1.5).sin(),
                    ignition: true,
                    gear: if moving { Gear::Second } else { Gear::Neutral },
                    ..default()
                };
            }
        };
        // Up to speed, or asleep.
        for step in 0..180 {
            drive(&mut app, step);
            app.update();
        }
        let awake = jeeps
            .iter()
            .filter(|&&entity| app.world().get::<Sleeping>(entity).is_none())
            .count();
        *app.world_mut().resource_mut::<StepCost>() = StepCost::default();
        let started = Instant::now();
        for step in 0..STEPS {
            drive(&mut app, 180 + step);
            app.update();
        }
        let whole = started.elapsed().as_secs_f64() * 1e6 / f64::from(STEPS);
        let cost = *app.world().resource::<StepCost>();
        let step = cost.time.as_secs_f64() * 1e6 / f64::from(cost.steps.max(1));
        (whole, step, awake)
    };
    let (empty, ..) = time(0, false);
    println!("no vehicles: {empty:.1} us a physics step in all");
    for count in [1, 10, 50] {
        for moving in [true, false] {
            let (whole, step, awake) = time(count, moving);
            println!(
                "{count} of {id} {}: vehicle step {step:.1} us, whole step {whole:.1} us \
                 ({:.1} us over none), {awake} awake",
                if moving { "moving" } else { "parked" },
                whole - empty,
            );
        }
    }
}
