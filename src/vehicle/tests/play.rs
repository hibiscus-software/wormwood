/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoff VT1c (faults found in play) that need a vehicle
//! on its wheels: it starts on the held key, it is left in neutral by a
//! driver the gearbox helps, its steering wheel turns about its own
//! middle, and it stands on the ground whatever is done to it. Each
//! prints what it measured
//! (`cargo test vehicle::tests::play -- --nocapture`); the numbers in
//! `docs/decisions/0053-vehicle-fixes-from-play.md` are these.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{mesh::MeshPlugin, prelude::*, time::TimeUpdateStrategy};

use super::course::{course_app, jeep};
use crate::{
    core::Settings,
    input::Actions,
    physics::{FIXED_HZ, GRAVITY, GameLayer},
    vehicle::{
        Cab, Definitions, Drivetrain, EngineState, Parts, RunningGear, VehicleControls, VehicleDef,
        VehiclePose, body,
        controls::{self, AtTheWheel},
        debug::{checks, course},
        definition::{parts::Role, powertrain::Gear},
        dynamics, parts, powertrain,
        tests::{jeep_def, on_vehicle},
        vehicle, wear,
    },
    weather::WeatherState,
    world::terrain::TerrainCollider,
};

const VEHICLES: [&str; 3] = ["uaz469", "gaz66", "ural4320"];
const DT: f32 = 1.0 / FIXED_HZ as f32;

/// A vehicle on the course's strip with somebody in its driving seat and
/// the settings as given: the keys reach it the way the player's do.
struct Seat {
    app: App,
    vehicle: Entity,
}

impl Seat {
    fn new(settings: Settings, air_c: f32) -> Self {
        let mut app = course_app(FIXED_HZ);
        controls::build_keys(&mut app);
        app.insert_resource(settings)
            .insert_resource(Actions::default())
            .insert_resource(WeatherState {
                temperature: air_c,
                ..default()
            });
        let vehicle = jeep(&mut app, Transform::from_xyz(course::STRIP_LINE, 0.0, 50.0));
        // Let down onto its springs.
        for _ in 0..90 {
            app.update();
        }
        app.world_mut().resource_mut::<AtTheWheel>().seated = Some(vehicle);
        Self { app, vehicle }
    }

    fn state(&self) -> EngineState {
        self.app
            .world()
            .get::<EngineState>(self.vehicle)
            .unwrap()
            .clone()
    }

    fn controls(&mut self) -> Mut<'_, VehicleControls> {
        self.app
            .world_mut()
            .get_mut::<VehicleControls>(self.vehicle)
            .unwrap()
    }

    fn keys(&mut self, set: impl FnOnce(&mut Actions)) {
        set(&mut self.app.world_mut().resource_mut::<Actions>());
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            self.app.update();
        }
    }

    /// Holds the ignition key until the engine runs; the seconds it
    /// took, if it did within ten, and what the prompt said on the way.
    fn start(&mut self) -> (Option<f32>, Vec<String>) {
        let mut said: Vec<String> = Vec::new();
        self.keys(|actions| actions.vehicle.key = true);
        for step in 0..(10.0 / DT) as usize {
            self.app.update();
            let cab = self.app.world().get::<Cab>(self.vehicle).unwrap();
            if let Some(refused) = &cab.refused
                && said.last() != Some(&refused.text)
            {
                said.push(refused.text.clone());
            }
            if self.state().running {
                self.keys(|actions| actions.vehicle.key = false);
                return (Some((step + 1) as f32 * DT), said);
            }
        }
        self.keys(|actions| actions.vehicle.key = false);
        (None, said)
    }
}

/// A new, complete vehicle with a driver in its seat starts on the held
/// ignition key, in neutral and in first, warm in under 2.5 s and cold
/// in 4 s at most (handoff VT1c, step 3b).
#[test]
fn every_vehicle_starts_on_the_held_key() {
    let mut failed = Vec::new();
    for id in VEHICLES {
        on_vehicle(id, || {
            let mild = WeatherState::default().temperature;
            // Engine and air, degrees; none leaves the engine as it is
            // made, in the default weather.
            for (name, engine_c, air_c, limit) in [
                ("as made", None, mild, 4.0),
                ("warm", Some(80.0), 10.0, 2.5),
                ("cold", Some(-5.0), -5.0, 4.0),
            ] {
                for gear in [Gear::Neutral, Gear::First] {
                    let mut seat = Seat::new(Settings::default(), air_c);
                    if let Some(engine_c) = engine_c {
                        let world = seat.app.world_mut();
                        world
                            .get_mut::<Drivetrain>(seat.vehicle)
                            .unwrap()
                            .temperature = engine_c;
                    }
                    seat.controls().gear = gear;
                    seat.run(0.5);
                    let (took, said) = seat.start();
                    let state = seat.state();
                    println!(
                        "{id:9} {name:8} ({:5.1} C, air {air_c:5.1}) in {:8}: {} {said:?}",
                        state.temperature,
                        gear.name(),
                        took.map_or("never".to_owned(), |took| format!("{took:.2} s")),
                    );
                    if took.is_none_or(|took| took > limit) {
                        failed.push(format!("{id} {name} in {}", gear.name()));
                    }
                }
            }
        });
    }
    assert!(failed.is_empty(), "too long or never: {failed:?}");
}

/// The driver is told why it does not start: with no battery, a flat
/// one and an empty tank the held key says so (handoff VT1c, step 3b).
#[test]
fn the_held_key_says_why_it_does_not_start() {
    for id in VEHICLES {
        on_vehicle(id, || {
            let def = jeep_def();
            let fittings = def.fittings.as_ref().unwrap();
            let batteries: Vec<usize> = fittings.roles(Role::Battery).collect();
            let hints = &def.chassis.as_ref().unwrap().controls.ignition.hints;
            // No battery at all.
            let mut seat = Seat::new(Settings::default(), 10.0);
            for &slot in &batteries {
                seat.app
                    .world_mut()
                    .get_mut::<Parts>(seat.vehicle)
                    .unwrap()
                    .slots[slot] = None;
            }
            let (took, said) = seat.start();
            println!("{id:9} no battery: {said:?}");
            assert_eq!(took, None);
            assert!(said.contains(&hints.no_battery), "{id}: {said:?}");
            // One of two.
            if batteries.len() > 1 {
                let mut seat = Seat::new(Settings::default(), 10.0);
                seat.app
                    .world_mut()
                    .get_mut::<Parts>(seat.vehicle)
                    .unwrap()
                    .slots[batteries[0]] = None;
                let (took, said) = seat.start();
                println!("{id:9} one battery out: {said:?}");
                assert_eq!(took, None);
                assert!(
                    said.iter().any(|line| line.ends_with(&hints.missing)),
                    "{id}: {said:?}"
                );
            }
            // Flat.
            let mut seat = Seat::new(Settings::default(), 10.0);
            seat.app
                .world_mut()
                .get_mut::<Parts>(seat.vehicle)
                .unwrap()
                .charge = 0.0;
            let (took, said) = seat.start();
            println!("{id:9} flat battery: {said:?}");
            assert_eq!(took, None);
            assert!(said.contains(&hints.battery_flat), "{id}: {said:?}");
            // No fuel anywhere.
            let mut seat = Seat::new(Settings::default(), 10.0);
            {
                let world = seat.app.world_mut();
                world.get_mut::<Parts>(seat.vehicle).unwrap().fuel = [0.0; 2];
                world.get_mut::<Drivetrain>(seat.vehicle).unwrap().bowl = 0.0;
            }
            let (took, said) = seat.start();
            println!("{id:9} no fuel: {said:?}");
            assert_eq!(took, None);
            assert!(said.contains(&hints.no_fuel), "{id}: {said:?}");
        });
    }
}

/// A driver the gearbox helps leaves it in neutral with the engine
/// running; one who shifts and declutches alone leaves it in gear, and
/// it stalls (handoff VT1c, step 5).
#[test]
fn a_helped_driver_leaves_it_in_neutral() {
    for id in VEHICLES {
        on_vehicle(id, || {
            let def = jeep_def();
            let chassis = def.chassis.as_ref().unwrap();
            let seated = |automatic: bool, always: bool| {
                let mut settings = Settings::default();
                settings.controls.automatic_gearbox = automatic;
                settings.controls.automatic_clutch_always = always;
                let mut seat = Seat::new(settings, 10.0);
                seat.app.world_mut().entity_mut(seat.vehicle).insert((
                    Drivetrain::running(chassis, def.wheels.nodes.len()),
                    VehicleControls {
                        ignition: true,
                        ..default()
                    },
                ));
                seat.run(0.5);
                seat
            };
            // The automatic gearbox: off, and to a stop in first.
            let mut seat = seated(true, true);
            seat.keys(|actions| actions.vehicle.throttle = true);
            seat.run(4.0);
            let moved = seat.state().speed.abs();
            seat.keys(|actions| {
                actions.vehicle.throttle = false;
                actions.vehicle.brake = true;
            });
            // The brake key held at rest would ask for reverse: it is
            // let go as the jeep stops.
            for _ in 0..(20.0 / DT) as usize {
                seat.app.update();
                if seat.state().speed.abs() < 0.3 {
                    break;
                }
            }
            seat.keys(|actions| actions.vehicle.brake = false);
            seat.run(2.0);
            let stopped_in = seat.state().gear;
            seat.app.world_mut().resource_mut::<AtTheWheel>().seated = None;
            seat.run(5.0);
            let state = seat.state();
            println!(
                "{id:9} automatic: reached {:.1} km/h, stopped in {}, left: {} at {:.0} rpm, {}",
                moved * 3.6,
                stopped_in.name(),
                state.gear.name(),
                state.rpm,
                if state.running { "running" } else { "stalled" },
            );
            assert!(moved > 1.0, "{id} did not set off");
            assert_eq!(stopped_in, Gear::First, "{id}");
            assert!(state.running, "{id} stalled when its driver left");
            assert_eq!(state.gear, Gear::Neutral, "{id}");

            // The automatic clutch alone, in first by hand.
            let mut seat = seated(false, true);
            seat.controls().gear = Gear::First;
            seat.keys(|actions| actions.vehicle.brake = true);
            seat.run(1.0);
            let before = seat.state().gear;
            seat.app.world_mut().resource_mut::<AtTheWheel>().seated = None;
            seat.run(5.0);
            let state = seat.state();
            println!(
                "{id:9} automatic clutch: in {}, left: {}, {}",
                before.name(),
                state.gear.name(),
                if state.running { "running" } else { "stalled" },
            );
            assert_eq!(before, Gear::First, "{id}");
            assert!(state.running && state.gear == Gear::Neutral, "{id}");

            // Nothing helps: in first on the clutch pedal, handbrake on.
            let mut seat = seated(false, false);
            seat.keys(|actions| actions.vehicle.clutch = true);
            seat.run(0.5);
            {
                let mut controls = seat.controls();
                controls.gear = Gear::First;
                controls.handbrake = true;
            }
            seat.run(0.5);
            let before = seat.state();
            seat.app.world_mut().resource_mut::<AtTheWheel>().seated = None;
            seat.run(5.0);
            let state = seat.state();
            println!(
                "{id:9} by hand: in {} ({}), left: {}, {}",
                before.gear.name(),
                if before.running { "running" } else { "stalled" },
                state.gear.name(),
                if state.running { "running" } else { "stalled" },
            );
            assert!(before.running && before.gear == Gear::First, "{id}");
            assert!(!state.running && state.gear == Gear::First, "{id}");
        });
    }
}

/// The points of a node's mesh in the node's own frame, read from the
/// first finish's full-detail model.
fn mesh_points(def: &VehicleDef, node: &str) -> Vec<Vec3> {
    let path = crate::core::tiered_textures::on_disk(&def.finishes[0].levels[0]);
    let text = std::fs::read_to_string(&path).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let index = |value: &serde_json::Value| value.as_u64().unwrap() as usize;
    let found = file["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == node)
        .unwrap();
    let mut points = Vec::new();
    for primitive in file["meshes"][index(&found["mesh"])]["primitives"]
        .as_array()
        .unwrap()
    {
        let accessor = &file["accessors"][index(&primitive["attributes"]["POSITION"])];
        let view = &file["bufferViews"][index(&accessor["bufferView"])];
        let uri = file["buffers"][index(&view["buffer"])]["uri"]
            .as_str()
            .unwrap();
        let bytes = std::fs::read(path.parent().unwrap().join(uri)).unwrap();
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
            + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().unwrap_or(12) as usize;
        for at in 0..index(&accessor["count"]) {
            let read = |axis: usize| {
                let from = start + at * stride + axis * 4;
                f32::from_le_bytes(bytes[from..from + 4].try_into().unwrap())
            };
            points.push(Vec3::new(read(0), read(1), read(2)));
        }
    }
    points
}

/// The direction a cloud of points spreads least in.
fn flat_way(points: &[Vec3]) -> Vec3 {
    let mean = points.iter().copied().sum::<Vec3>() / points.len() as f32;
    let mut spread = Mat3::ZERO;
    for point in points {
        let d = *point - mean;
        spread += Mat3::from_cols(d * d.x, d * d.y, d * d.z);
    }
    // Power iteration on the inverse finds the smallest of the three.
    let inverse = spread.inverse();
    let mut way = Vec3::ONE.normalize();
    for _ in 0..64 {
        way = (inverse * way).normalize();
    }
    way
}

/// The rim of a steering wheel, read from the model's own mesh: its
/// middle and the way its plane faces, in the node's frame, and its
/// radius.
fn rim(def: &VehicleDef, node: &str) -> (Vec3, Vec3, f32) {
    let points = mesh_points(def, node);
    assert!(points.len() > 100, "{}: the wheel's mesh", def.id);
    let mut centre = points.iter().copied().sum::<Vec3>() / points.len() as f32;
    let mut normal = flat_way(&points);
    let mut radius = 0.0;
    for _ in 0..8 {
        // The rim: the points farthest from the axis.
        let off = |point: Vec3| {
            let d = point - centre;
            (d - normal * d.dot(normal)).length()
        };
        let mut far: Vec<f32> = points.iter().map(|&point| off(point)).collect();
        far.sort_by(f32::total_cmp);
        let limit = far[far.len() * 7 / 10];
        let ring: Vec<Vec3> = points
            .iter()
            .copied()
            .filter(|&point| off(point) > limit)
            .collect();
        normal = flat_way(&ring);
        // A circle through them, by least squares in the plane (Kasa).
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        let (mut a, mut b) = (Mat3::ZERO, Vec3::ZERO);
        let mut along = 0.0;
        for point in &ring {
            let d = *point - centre;
            let (x, y) = (d.dot(u), d.dot(v));
            let row = Vec3::new(2.0 * x, 2.0 * y, 1.0);
            a += Mat3::from_cols(row * row.x, row * row.y, row * row.z);
            b += row * (x * x + y * y);
            along += d.dot(normal);
        }
        let solved = a.inverse() * b;
        radius = (solved.z + solved.x * solved.x + solved.y * solved.y).sqrt();
        centre += u * solved.x + v * solved.y + normal * (along / ring.len() as f32);
    }
    (centre, normal, radius)
}

/// The steering wheel turns about the middle of its own rim: over its
/// whole range the rim's middle moves less than 2 mm (handoff VT1c,
/// step 4). Prints the middle and the axis measured from the mesh.
#[test]
fn the_steering_wheel_turns_about_its_rim() {
    for id in VEHICLES {
        let def = on_vehicle(id, jeep_def);
        let part = def
            .parts
            .iter()
            .position(|part| part.node.contains("steering_wheel"))
            .unwrap_or_else(|| panic!("{id} has no steering wheel"));
        let node = def.rig.parts[part];
        let (centre, normal, radius) = rim(def, &def.parts[part].node);
        let (low, high) = def.parts[part].range;
        let mut pose = VehiclePose::rest(def);
        let rest = pose.to_root(def, node).transform_point(centre);
        let mut moved: f32 = 0.0;
        let mut wobble: f32 = 0.0;
        let facing = pose.to_root(def, node).rotation * normal;
        for step in 0..=64 {
            pose.set_part(def, part, low + (high - low) * step as f32 / 64.0);
            let placed = pose.to_root(def, node);
            moved = moved.max(placed.transform_point(centre).distance(rest));
            wobble = wobble.max((placed.rotation * normal).angle_between(facing));
        }
        println!(
            "{id:9} rim middle ({:.4}, {:.4}, {:.4}), axis ({:.4}, {:.4}, {:.4}), radius {radius:.4}: \
             moves {:.2} mm and tips {:.2} deg over {low:.0} to {high:.0} deg; pivot in data {:?}",
            centre.x,
            centre.y,
            centre.z,
            normal.x,
            normal.y,
            normal.z,
            moved * 1000.0,
            wobble.to_degrees(),
            def.parts[part].pivot,
        );
        assert!(moved < 0.002, "{id}: the rim's middle moves {moved} m");
    }
}

/// A bump stop by itself carries three times what rests on its corner
/// within its own length (handoff VT1c, step 7), on the trucks; the
/// jeep's is printed.
#[test]
fn the_bump_stops_carry_three_times_the_corner() {
    for id in VEHICLES {
        let def = on_vehicle(id, jeep_def);
        let chassis = def.chassis.as_ref().unwrap();
        let suspension = &chassis.suspension;
        for axle in &chassis.axles {
            // The spring's rate is the corner's mass times its
            // frequency squared; the stop's at its end is that times
            // `bump_stop_rate`, over its length.
            let times = suspension.bump_stop_rate
                * suspension.bump_stop_length
                * (std::f32::consts::TAU * axle.frequency_hz).powi(2)
                / GRAVITY;
            println!(
                "{id:9} {:12} {:.2} Hz, stop {:.0} mm at {:.0} times the spring: {times:.1} times the corner",
                axle.node,
                axle.frequency_hz,
                suspension.bump_stop_length * 1000.0,
                suspension.bump_stop_rate,
            );
            if id != "uaz469" {
                assert!(times >= 3.0, "{id} {}: {times}", axle.node);
            }
        }
    }
}

/// What a vehicle stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Under {
    /// A solid slab, as the course's and the buildings' floors are.
    Slab,
    /// The terrain: a heightfield, a surface with nothing under it.
    Field,
}

/// A vehicle on flat ground at height 0.
struct Stand {
    app: App,
    vehicle: Entity,
    def: &'static VehicleDef,
}

impl Stand {
    fn new(id: &'static str, under: Under, at: Transform) -> Self {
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
            1.0 / FIXED_HZ,
        )))
        .insert_resource(Definitions::load());
        body::build(&mut app);
        dynamics::build(&mut app);
        powertrain::build(&mut app);
        wear::build(&mut app);
        parts::build(&mut app);
        checks::build(&mut app);
        match under {
            Under::Slab => app.world_mut().spawn((
                RigidBody::Static,
                Collider::cuboid(120.0, 1.0, 120.0),
                GameLayer::terrain(),
                Transform::from_xyz(0.0, -0.5, 0.0),
            )),
            Under::Field => app.world_mut().spawn((
                RigidBody::Static,
                Collider::heightfield(vec![vec![0.0; 9]; 9], Vec3::new(120.0, 1.0, 120.0)),
                GameLayer::terrain(),
                TerrainCollider,
                Transform::IDENTITY,
            )),
        };
        let def = on_vehicle(id, jeep_def);
        let defs = app.world().resource::<Definitions>();
        let bundle = vehicle(defs, defs.find(id).unwrap(), 0, at);
        let parked = VehicleControls {
            handbrake: true,
            ..default()
        };
        let vehicle = app.world_mut().spawn((bundle, parked)).id();
        app.finish();
        app.cleanup();
        app.update();
        Self { app, vehicle, def }
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            self.app.update();
        }
    }

    /// One frame as long as this.
    fn frame(&mut self, seconds: f64) {
        let world = self.app.world_mut();
        world.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            seconds,
        )));
        self.app.update();
        self.app
            .world_mut()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1.0 / FIXED_HZ,
            )));
    }

    /// Degrees it leans from level, the lowest fitted wheel's centre
    /// above the ground, and its origin's height.
    fn stands(&self) -> (f32, f32, f32) {
        let world = self.app.world();
        let place = world.get::<Transform>(self.vehicle).unwrap();
        let lean = (place.rotation * Vec3::Y)
            .angle_between(Vec3::Y)
            .to_degrees();
        let gear = world.get::<RunningGear>(self.vehicle).unwrap();
        let lowest = gear
            .wheels
            .iter()
            .filter(|wheel| wheel.fitted)
            .map(|wheel| wheel.centre.y)
            .fold(f32::INFINITY, f32::min);
        (lean, lowest, place.translation.y)
    }

    /// The right-hand wheels.
    fn right(&self) -> Vec<usize> {
        (0..self.def.wheels.nodes.len())
            .filter(|&wheel| self.def.rig.wheel_centres[wheel].x > 0.0)
            .collect()
    }
}

/// Where a vehicle is put so that it is rolled `degrees` to its right
/// about the line its wheels of `side` (-1 left, 1 right) stand on.
fn rolled(def: &VehicleDef, degrees: f32, side: f32) -> Transform {
    let half = def
        .rig
        .wheel_centres
        .iter()
        .map(|centre| centre.x.abs())
        .fold(0.0, f32::max);
    let turn = Quat::from_rotation_z(-degrees.to_radians());
    let pivot = Vec3::new(side * half, 0.0, 0.0);
    Transform::from_translation(pivot - turn * pivot).with_rotation(turn)
}

/// A vehicle stands on the ground whatever is done to it (handoff VT1c,
/// step 7): parked for ten minutes with its lights on, through a frame
/// of 250 ms and one of a second, put down with its right wheels in the
/// ground, rolled over and let go, with a right tyre flat and a right
/// wheel off. It ends level and no wheel is under the ground.
#[test]
fn every_vehicle_stands_on_the_ground() {
    let mut failed = Vec::new();
    let mut tell = |id: &str, what: String, stand: &Stand, lean_limit: f32| {
        let (lean, lowest, height) = stand.stands();
        let floor = stand.def.wheels.radius - 0.15;
        let good = lean < lean_limit && lowest >= floor && height > -0.2;
        println!(
            "{id:9} {what:44} leans {lean:5.2} deg, lowest wheel centre {lowest:5.2} m \
             (radius {:.2}), origin {height:+.2} m{}",
            stand.def.wheels.radius,
            if good { "" } else { "  FAILS" }
        );
        if !good {
            failed.push(format!("{id}: {what}"));
        }
    };
    for id in VEHICLES {
        let level = Transform::from_xyz(0.0, 0.05, 0.0);
        for under in [Under::Slab, Under::Field] {
            // (a) Parked for ten minutes, the lights on.
            let mut stand = Stand::new(id, under, level);
            stand
                .app
                .world_mut()
                .get_mut::<VehicleControls>(stand.vehicle)
                .unwrap()
                .lights = true;
            stand.run(600.0);
            tell(
                id,
                format!("{under:?}: parked 10 min, lights on"),
                &stand,
                2.0,
            );
            // (b) A frame of 250 ms and one of a second.
            let mut stand = Stand::new(id, under, level);
            stand.run(3.0);
            stand.frame(0.25);
            stand.run(3.0);
            stand.frame(1.0);
            stand.run(6.0);
            tell(
                id,
                format!("{under:?}: a 250 ms and a 1 s frame"),
                &stand,
                2.0,
            );
            // (c) Put down with the right wheels in the ground.
            let def = on_vehicle(id, jeep_def);
            let half = def
                .rig
                .wheel_centres
                .iter()
                .map(|centre| centre.x.abs())
                .fold(0.0, f32::max);
            for depth in [0.1_f32, 0.3, 0.5] {
                let degrees = (depth / (2.0 * half)).asin().to_degrees();
                let mut stand = Stand::new(id, under, rolled(def, degrees, -1.0));
                stand.run(10.0);
                tell(
                    id,
                    format!("{under:?}: right wheels {depth} m in the ground"),
                    &stand,
                    2.0,
                );
            }
            // (d) Rolled 15 degrees and let go.
            let mut stand = Stand::new(id, under, rolled(def, 15.0, 1.0));
            stand.run(10.0);
            tell(
                id,
                format!("{under:?}: rolled 15 deg and let go"),
                &stand,
                2.0,
            );
        }
        // (e) Each right tyre flat, each right wheel off. Neither stands
        // level: what is asked is that it stands, on the ground.
        let def = on_vehicle(id, jeep_def);
        let fittings = def.fittings.as_ref().unwrap();
        let right = Stand::new(id, Under::Field, level).right();
        for &wheel in &right {
            let slot = fittings.role(Role::Wheel(wheel)).unwrap();
            let mut stand = Stand::new(id, Under::Field, level);
            let world = stand.app.world_mut();
            if let Some(fit) = &mut world.get_mut::<Parts>(stand.vehicle).unwrap().slots[slot] {
                fit.puncture = Some(0.0);
            }
            stand.run(14.0);
            tell(id, format!("Field: tyre {wheel} flat"), &stand, 6.0);
            let mut stand = Stand::new(id, Under::Field, level);
            let world = stand.app.world_mut();
            world.get_mut::<Parts>(stand.vehicle).unwrap().slots[slot] = None;
            stand.run(14.0);
            tell(id, format!("Field: wheel {wheel} off"), &stand, 25.0);
        }
    }
    assert!(failed.is_empty(), "do not stand: {failed:#?}");
}
