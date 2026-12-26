/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tests against the vehicles' real data files and models. The checks of
//! handoff V2, on the test course, are in `course`; those of handoff V3
//! (engine and gears) in `engine`.

mod auto;
mod course;
mod engine;
mod ground;
mod handling;
mod play;
mod pull;
mod trucks;
mod wear;

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{mesh::MeshPlugin, prelude::*, time::TimeUpdateStrategy};

use super::{
    Vehicle, VehiclePose,
    body::{self, VehicleBody},
    definition::{BodyKind, Definitions, Shape},
    dynamics::{self, RunningGear},
    powertrain, vehicle,
};
use crate::physics::{FIXED_HZ, GRAVITY, GameLayer};
use crate::vehicle::debug::checks;
use crate::world::terrain::{Surface, SurfaceTag};

/// The UAZ-469's definition, loaded once for the tests that only read
/// it; inside [`on_vehicle`], that vehicle's.
pub(crate) fn jeep_def() -> &'static super::VehicleDef {
    static DEFS: std::sync::OnceLock<Definitions> = std::sync::OnceLock::new();
    let defs = DEFS.get_or_init(Definitions::load);
    defs.get(defs.find(course::VEHICLE.get()).expect("it is defined"))
}

/// Runs what was written for the jeep on another vehicle (handoff VT1):
/// the tests' rigs and [`jeep_def`] take it while `run` lasts.
pub(crate) fn on_vehicle<T>(vehicle: &'static str, run: impl FnOnce() -> T) -> T {
    course::of(vehicle, run)
}

/// The wreck's.
pub(crate) fn wreck_def() -> &'static super::VehicleDef {
    static DEFS: std::sync::OnceLock<Definitions> = std::sync::OnceLock::new();
    let defs = DEFS.get_or_init(Definitions::load);
    defs.get(defs.find("uaz469_wreck").expect("the wreck is defined"))
}

fn uaz(defs: &Definitions) -> &super::VehicleDef {
    defs.get(defs.find("uaz469").expect("uaz469 is defined"))
}

/// Loading checks every node a file names against its full-detail model
/// and panics naming the first that is missing, so this is also the test
/// that every named node resolves at level 0.
#[test]
fn definitions_load() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    assert_eq!(def.name, "UAZ-469");
    assert_eq!(def.body, BodyKind::Dynamic);
    assert_eq!(def.finishes.len(), 4);
    assert_eq!(def.levels(), 4);
    assert_eq!(def.triangles, [198_950, 61_431, 15_988, 3_200]);
    assert_eq!(def.model.nodes.len(), 196);
    assert_eq!(def.collision.len(), 18);
    assert_eq!(def.sockets.len(), 20);
    assert_eq!(def.clips.len(), 4);
    for (name, kind) in def.named_nodes() {
        assert!(def.model.has(name), "{name} ({kind}) is not in the model");
    }

    let wreck = defs.get(defs.find("uaz469_wreck").expect("the wreck is defined"));
    assert_eq!(wreck.body, BodyKind::Static);
    assert_eq!(wreck.finishes.len(), 2);
    assert_eq!(wreck.triangles, [60_191, 14_950, 2_948]);
    assert_eq!(wreck.collision.len(), 9);
}

#[test]
fn levels_change_at_their_distances() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    assert_eq!(def.level_at(0.0), 0);
    assert_eq!(def.level_at(19.9), 0);
    assert_eq!(def.level_at(20.0), 1);
    assert_eq!(def.level_at(59.9), 1);
    assert_eq!(def.level_at(60.0), 2);
    assert_eq!(def.level_at(150.0), 3);
    assert_eq!(def.level_at(5000.0), 3);
}

/// The wheels are where the handoff measured them: wheelbase 2.380 m,
/// track 1.442 m, centres a radius above the ground.
#[test]
fn wheels_are_where_the_data_says() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    let centre = |name: &str| {
        def.model
            .rest_to_root(def.model.index(name).unwrap())
            .translation
    };
    let (fl, fr, rl) = (centre("wheel_fl"), centre("wheel_fr"), centre("wheel_rl"));
    assert!((fr.x - fl.x - 1.442).abs() < 1e-4);
    assert!((rl.z - fl.z - 2.380).abs() < 1e-4);
    assert!((fl.y - def.wheels.radius).abs() < 1e-4);
    // Forward is -Z: the front axle is ahead of the origin.
    assert!(fl.z < 0.0);
    // The centre of mass is 1.10 m behind the front axle, on the centreline.
    let com = def.centre_of_mass();
    assert!((com.z - fl.z - 1.10).abs() < 1e-4);
    assert_eq!((com.x, com.y), (0.0, 0.72));
}

/// A box 1.785 by 2.015 by 4.025 m at 1,650 kg.
#[test]
fn inertia_is_the_box_at_the_mass() {
    let defs = Definitions::load();
    let inertia = uaz(&defs).inertia();
    let expected = Vec3::new(
        1650.0 / 12.0 * (2.015f32.powi(2) + 4.025f32.powi(2)),
        1650.0 / 12.0 * (1.785f32.powi(2) + 4.025f32.powi(2)),
        1650.0 / 12.0 * (1.785f32.powi(2) + 2.015f32.powi(2)),
    );
    assert!((inertia - expected).abs().max_element() < 0.5, "{inertia}");
}

/// The stored shapes are inside the drawn body's bounds, and the lowest
/// point of any is the frame's lower flange at 0.510 m.
#[test]
fn collision_shapes_are_inside_the_body() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    let (low, high) = (
        Vec3::new(-1.024, 0.0, -1.870),
        Vec3::new(1.024, 2.015, 2.155),
    );
    let mut lowest = f32::MAX;
    for name in &def.collision {
        let node = def.model.index(name).unwrap();
        let placed = def.model.rest_to_root(node);
        let corners: Vec<Vec3> = match def.model.nodes[node].shape.as_ref().unwrap() {
            Shape::Hull(points) => points.clone(),
            Shape::Box(half) => (0..8)
                .map(|i| {
                    let sign = |bit: u32| if i >> bit & 1 == 0 { -1.0 } else { 1.0 };
                    *half * Vec3::new(sign(0), sign(1), sign(2))
                })
                .collect(),
        };
        for corner in corners {
            let at = placed.transform_point(corner);
            assert!(
                at.cmpge(low - 1e-3).all() && at.cmple(high + 1e-3).all(),
                "{name} reaches {at}, outside the body"
            );
            lowest = lowest.min(at.y);
        }
    }
    assert!((lowest - 0.510).abs() < 1e-3, "lowest point {lowest}");
}

/// A jeep over a slab of ground, with the body's systems and nothing that
/// draws.
struct Sim {
    app: App,
    jeep: Entity,
}

impl Sim {
    /// The slab is tilted `slope` degrees about X, falling towards -Z: the
    /// jeep, facing -Z, points downhill. It is set `height` metres above
    /// the slab, square to it.
    fn new(slope: f32, height: f32) -> Self {
        Self::placed(slope, height, 0.0, None)
    }

    /// The same, turned `yaw` degrees to the left on the slab (0 points
    /// downhill), on ground of `surface` (tarmac if none).
    fn placed(slope: f32, height: f32, yaw: f32, surface: Option<Surface>) -> Self {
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
        crate::vehicle::wear::build(&mut app);
        super::parts::build(&mut app);
        checks::build(&mut app);
        let tilt = Quat::from_rotation_x(slope.to_radians());
        // The slab's top face passes through the origin.
        let slab = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Collider::cuboid(60.0, 1.0, 60.0),
                GameLayer::terrain(),
                Transform::from_translation(tilt * Vec3::NEG_Y * 0.5).with_rotation(tilt),
            ))
            .id();
        if let Some(surface) = surface {
            app.world_mut().entity_mut(slab).insert(SurfaceTag(surface));
        }
        let defs = app.world().resource::<Definitions>();
        let def = defs.find(course::VEHICLE.get()).unwrap();
        let turned = Quat::from_rotation_y(yaw.to_radians());
        let at = Transform::from_translation(tilt * Vec3::Y * height).with_rotation(tilt * turned);
        let bundle = vehicle(defs, def, 0, at);
        // A vehicle on a slope is put there parked.
        let parked = dynamics::VehicleControls {
            handbrake: slope != 0.0,
            ..default()
        };
        let jeep = app.world_mut().spawn((bundle, parked)).id();
        app.finish();
        app.cleanup();
        // The first update only initialises time.
        app.update();
        Self { app, jeep }
    }

    fn at(&self) -> Transform {
        *self.app.world().get::<Transform>(self.jeep).unwrap()
    }

    fn asleep(&self) -> bool {
        self.app.world().get::<Sleeping>(self.jeep).is_some()
    }

    fn speed(&self) -> f32 {
        let world = self.app.world();
        world.get::<LinearVelocity>(self.jeep).unwrap().length()
    }

    /// Steps until the body sleeps; the seconds it took, if it did within
    /// `limit`. `each` sees every step.
    fn run_to_sleep(&mut self, limit: f32, mut each: impl FnMut(&Self)) -> Option<f32> {
        let steps = (limit * FIXED_HZ as f32) as usize;
        for step in 0..steps {
            self.app.update();
            each(self);
            if self.asleep() {
                return Some((step + 1) as f32 / FIXED_HZ as f32);
            }
        }
        None
    }
}

/// Mass, centre of mass and inertia are the data file's, whatever the
/// eighteen hulls would have added.
#[test]
fn body_has_the_mass_of_its_definition() {
    let mut sim = Sim::new(0.0, 0.0);
    sim.app.update();
    let world = sim.app.world();
    let defs = world.resource::<Definitions>();
    let def = uaz(defs);
    assert_eq!(world.get::<RigidBody>(sim.jeep), Some(&RigidBody::Dynamic));
    let mass = world.get::<ComputedMass>(sim.jeep).unwrap().value();
    assert!((mass - 1650.0).abs() < 1e-2, "mass {mass}");
    let com = world.get::<ComputedCenterOfMass>(sim.jeep).unwrap().0;
    assert!((com - Vec3::new(0.0, 0.72, -0.09)).length() < 1e-5, "{com}");
    let (principal, _) = world
        .get::<ComputedAngularInertia>(sim.jeep)
        .unwrap()
        .principal_angular_inertia_with_local_frame();
    assert!(
        (principal - def.inertia()).abs().max_element() < 1.0,
        "{principal} against {}",
        def.inertia()
    );
    let body = world.get::<VehicleBody>(sim.jeep).unwrap();
    assert_eq!(body.colliders.len(), 18);
    for &collider in &body.colliders {
        assert_eq!(
            world.get::<CollisionLayers>(collider),
            Some(&GameLayer::vehicle())
        );
    }
}

/// A convex hull is built from each stored point set, and every stored
/// point is a corner of it: none lies inside the hull of the rest, so the
/// stored shapes are convex as they stand. The tolerance is a millimetre:
/// the hull builder merges corners that are nearly in one plane (the
/// frame's side bulges 0.25 mm amidships).
#[test]
fn collision_hulls_are_convex() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    let mut hulls = 0;
    for name in &def.collision {
        let node = def.model.index(name).unwrap();
        let Some(Shape::Hull(points)) = &def.model.nodes[node].shape else {
            continue;
        };
        hulls += 1;
        let hull = Collider::convex_hull(points).unwrap_or_else(|| panic!("{name}: no hull"));
        for &point in points {
            let (on_surface, _) = hull.project_point(Vec3::ZERO, Quat::IDENTITY, point, false);
            let off = on_surface.distance(point);
            assert!(
                off < 1e-3,
                "{name}: {point} is {off} m off its hull's surface"
            );
        }
    }
    assert_eq!(hulls, 15);
}

/// On the flat the jeep stands level at the height the model was built at
/// (origin on the ground, so the axles clear it by 0.300 m), without
/// jitter, and sleeps within 3 s.
#[test]
fn rests_and_sleeps_on_the_flat() {
    let mut sim = Sim::new(0.0, 0.0);
    let mut fastest = 0.0f32;
    let slept = sim.run_to_sleep(3.0, |sim| fastest = fastest.max(sim.speed()));
    let at = sim.at();
    println!(
        "flat: asleep after {slept:?} s, origin {:.4} m above the ground, fastest {fastest:.4} m/s",
        at.translation.y
    );
    assert!(slept.is_some(), "still awake after 3 s");
    assert!(
        at.translation.y.abs() < 0.005,
        "height {}",
        at.translation.y
    );
    assert!(at.rotation.angle_between(Quat::IDENTITY).to_degrees() < 0.2);
    assert!(at.translation.xz().length() < 0.005);
    assert!(fastest < 0.05, "it moved at {fastest} m/s while settling");
    let gear = sim.app.world().get::<RunningGear>(sim.jeep).unwrap();
    assert!(gear.wheels.iter().all(|wheel| wheel.grounded));
    let load: f32 = gear.wheels.iter().map(|wheel| wheel.load).sum();
    assert!(
        (load - 1650.0 * GRAVITY).abs() < 200.0,
        "the wheels carry {load} N"
    );
}

/// Put on 10 degrees of dry grass with the handbrake on, it stays where it
/// was put (handoff V5: the scripted jeep slid 9 m down the meadow): nose
/// down, across either way, nose up and askew. The furthest any of them
/// moves is 0.05 m. (`debug::place` sets it square to the ground with the
/// handbrake on from its first step, as here.)
#[test]
fn stays_where_it_is_put_on_grass() {
    for yaw in [0.0, 90.0, 180.0, 270.0, 45.0] {
        let mut sim = Sim::placed(10.0, 0.0, yaw, Some(Surface::Grass));
        let from = sim.at().translation;
        let mut fastest = 0.0f32;
        for _ in 0..(20.0 * FIXED_HZ) as usize {
            sim.app.update();
            fastest = fastest.max(sim.speed());
        }
        let moved = sim.at().translation.distance(from);
        println!(
            "grass, 10 degrees, yaw {yaw}: moved {moved:.3} m, fastest {fastest:.3} m/s, asleep {}",
            sim.asleep()
        );
        let controls = sim.app.world().get::<dynamics::VehicleControls>(sim.jeep);
        assert!(controls.unwrap().handbrake, "the handbrake came off");
        assert!(moved < 0.05, "yaw {yaw}: it moved {moved} m");
    }
}

/// A shove wakes it; a wreck is static and stays put.
/// What is dropped into the cab or the cargo bed lands on its floor and
/// stays in the jeep.
#[test]
fn floors_catch_what_falls_on_them() {
    const EDGE: f32 = 0.2;
    let mut sim = Sim::new(0.0, 0.0);
    sim.run_to_sleep(3.0, |_| {}).expect("the jeep rests first");
    // Over the driver's footwell and over the middle of the cargo bed;
    // the tops of the two floors are at 0.71 m and 0.74 m.
    let drops = [
        (Vec3::new(-0.4, 1.3, -0.1), 0.71),
        (Vec3::new(0.0, 1.3, 1.3), 0.74),
    ];
    let boxes = drops.map(|(from, _)| {
        sim.app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::cuboid(EDGE, EDGE, EDGE),
                Mass(5.0),
                GameLayer::dynamic(),
                Transform::from_translation(from),
            ))
            .id()
    });
    for _ in 0..(2.0 * FIXED_HZ) as usize {
        sim.app.update();
    }
    for (entity, (from, floor)) in boxes.into_iter().zip(drops) {
        let at = sim
            .app
            .world()
            .get::<Transform>(entity)
            .unwrap()
            .translation;
        assert!(
            (at.y - (floor + EDGE * 0.5)).abs() < 0.02,
            "the box dropped at {from} rests at {at}, not on the floor at {floor}"
        );
        assert!(
            at.xz().distance(from.xz()) < 0.1,
            "the box dropped at {from} ended at {at}"
        );
    }
    let jeep = sim.at().translation;
    assert!(jeep.length() < 0.02, "the jeep moved to {jeep}");
}

#[test]
fn the_wreck_is_static() {
    let mut sim = Sim::new(0.0, 0.0);
    let world = sim.app.world_mut();
    let (def, bundle) = {
        let defs = world.resource::<Definitions>();
        let def = defs.find("uaz469_wreck").unwrap();
        (
            def,
            vehicle(defs, def, 1, Transform::from_xyz(8.0, 0.0, 0.0)),
        )
    };
    let wreck = world.spawn(bundle).id();
    for _ in 0..30 {
        sim.app.update();
    }
    let world = sim.app.world();
    assert_eq!(world.get::<Vehicle>(wreck).unwrap().def, def);
    assert_eq!(world.get::<RigidBody>(wreck), Some(&RigidBody::Static));
    assert_eq!(world.get::<VehicleBody>(wreck).unwrap().colliders.len(), 9);
    assert_eq!(
        world.get::<Transform>(wreck).unwrap().translation,
        Vec3::new(8.0, 0.0, 0.0)
    );
    assert!(world.get::<VehiclePose>(wreck).is_some());
}
