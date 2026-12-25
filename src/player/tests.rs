/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Headless simulations of the character controller on the real terrain.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{mesh::MeshPlugin, prelude::*, time::TimeUpdateStrategy};

use super::{
    BodyShape, CameraMode, CharacterState, Form, Movement, Player, PlayerLook, Posture, Puppet,
    Stance, fixed_systems,
    lean::{self, Lean},
    locomotion,
    locomotion::Locomotion,
    player_body,
    stance::{self, Clearance, Facing, Lie},
};
use crate::{
    character::{animation::ClipSet, skeleton::BodyMeasurements},
    core::Settings,
    input::Actions,
    physics::{FIXED_HZ, GRAVITY, GameLayer},
    world::terrain::{self, Heightmap, HillParams, TerrainCollider},
};

struct Sim {
    app: App,
    heightmap: Heightmap,
    body: BodyMeasurements,
}

/// The two bodies the player can have: every test runs with each.
const BODIES: [(&str, BodyMeasurements); 2] = [
    ("male", BodyMeasurements::TEST_MALE),
    ("female", BodyMeasurements::TEST_FEMALE),
];

impl Sim {
    fn new(spawn: Vec2, body: BodyMeasurements) -> Self {
        let heightmap = Heightmap::generate(512, 1.0, HillParams::default());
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
        .insert_resource(Movement::from_repository())
        .insert_resource(ClipSet::from_repository())
        .init_resource::<Settings>()
        .init_resource::<Actions>()
        .init_resource::<CameraMode>()
        .init_resource::<Puppet>()
        .init_resource::<PlayerLook>()
        .add_systems(
            PreUpdate,
            (stance::intent, locomotion::intent, lean::intent),
        )
        .add_systems(Update, (stance::turn, lean::update).chain())
        .add_systems(FixedUpdate, fixed_systems());

        app.world_mut().spawn((
            TerrainCollider,
            RigidBody::Static,
            terrain::heightfield_collider(&heightmap),
            GameLayer::terrain(),
            Transform::default(),
        ));
        let feet = Vec3::new(
            spawn.x,
            heightmap.height_at(spawn.x, spawn.y) + 0.05,
            spawn.y,
        );
        app.world_mut()
            .spawn(player_body(feet, &body, &Movement::from_repository()));
        // Plugins register some resources in `finish`, which `App::run` would
        // call.
        app.finish();
        app.cleanup();
        // The first update only initialises time.
        app.update();
        Self {
            app,
            heightmap,
            body,
        }
    }

    fn step(&mut self) {
        self.app.update();
    }

    fn actions(&mut self) -> Mut<'_, Actions> {
        self.app.world_mut().resource_mut::<Actions>()
    }

    fn player(&mut self) -> (Vec3, bool) {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<(&Transform, &CharacterState), With<Player>>();
        let (transform, state) = query.single(world).unwrap();
        (transform.translation, state.grounded)
    }

    /// Height of the point under the feet above the terrain right below
    /// it. On a slope the sphere touches uphill of the centre, so this is
    /// a little positive even when standing; never negative.
    fn clearance(&mut self) -> f32 {
        let (position, _) = self.player();
        position.y - self.heightmap.height_at(position.x, position.z)
    }

    fn settle(&mut self) {
        for _ in 0..60 {
            self.step();
        }
    }

    fn lean(&mut self) -> Lean {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<&Lean, With<Player>>();
        *query.single(world).unwrap()
    }
}

/// Sprinting across hills and chunk seams: the capsule stays on the ground
/// the whole time, never sinks into it and its height changes smoothly.
#[test]
fn sprint_over_hills_without_hopping() {
    for (name, body) in BODIES {
        println!("{name}:");
        // Start near the +Z edge and sprint towards -Z (yaw 0) across the map,
        // crossing six 64 m chunk seams and several hills.
        let mut sim = Sim::new(Vec2::new(-37.0, 200.0), body);
        sim.settle();
        sim.actions().movement = Vec2::Y;
        sim.actions().sprint = true;

        let seconds = 50;
        let ticks = seconds * FIXED_HZ as usize;
        // Hills take from the sprint; never more than a third over the
        // whole way.
        let least = Movement::from_repository().speeds.sprint * seconds as f32 * 0.67;
        let mut heights = Vec::with_capacity(ticks);
        let (mut airborne, mut min_clearance, mut max_clearance) = (0, f32::MAX, f32::MIN);
        let start = sim.player().0;
        for _ in 0..ticks {
            sim.step();
            let (position, grounded) = sim.player();
            if position.z < -200.0 {
                break;
            }
            let clearance = sim.clearance();
            min_clearance = min_clearance.min(clearance);
            max_clearance = max_clearance.max(clearance);
            airborne += !grounded as usize;
            heights.push(position.y);
        }
        let travelled = sim.player().0.distance(start);
        let max_jerk = heights
            .windows(3)
            .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
            .fold(0.0, f32::max);

        println!(
            "travelled {travelled:.1} m over {} ticks, airborne {airborne}, clearance {min_clearance:.4}..{max_clearance:.4} m, max d2y {max_jerk:.5} m",
            heights.len()
        );
        assert!(travelled > least, "only travelled {travelled} m");
        assert_eq!(airborne, 0, "lost ground contact on {airborne} ticks");
        assert!(
            min_clearance > -0.01,
            "sank {min_clearance} m into the terrain"
        );
        assert!(
            max_clearance < 0.15,
            "floated {max_clearance} m above the terrain"
        );
        assert!(
            max_jerk < 0.01,
            "vertical jitter: second difference {max_jerk} m"
        );
    }
}

/// Standing still on a slope: no sliding, no drift.
#[test]
fn stands_still_on_slopes() {
    for (name, body) in BODIES {
        println!("{name}:");
        let mut sim = Sim::new(Vec2::new(60.0, -80.0), body);
        sim.settle();
        let before = sim.player().0;
        for _ in 0..(5 * FIXED_HZ as usize) {
            sim.step();
        }
        let drift = sim.player().0.distance(before);
        assert!(drift < 0.005, "drifted {drift} m while idle");
        assert!(sim.player().1, "not grounded while idle");
    }
}

/// A jump reaches roughly the configured apex height and lands again.
#[test]
fn jump_reaches_apex_and_lands() {
    for (name, body) in BODIES {
        println!("{name}:");
        let mut sim = Sim::new(Vec2::new(10.0, 10.0), body);
        sim.settle();
        let ground_y = sim.player().0.y;
        let now = sim
            .app
            .world()
            .resource::<Time<Virtual>>()
            .elapsed_secs_f64();
        sim.actions().jump_pressed_at = Some(now);

        let mut apex = ground_y;
        let mut landed_after = None;
        for tick in 0..(3 * FIXED_HZ as usize) {
            sim.step();
            let (position, grounded) = sim.player();
            apex = apex.max(position.y);
            if tick > 10 && grounded && landed_after.is_none() {
                landed_after = Some(tick);
            }
        }
        let height = apex - ground_y;
        println!("jump apex {height:.3} m, landed after {landed_after:?} ticks");
        let wanted = Movement::from_repository().jump.height;
        assert!(
            (wanted * 0.9..wanted * 1.1).contains(&height),
            "jump apex {height} m, {wanted} m wanted"
        );
        assert!(landed_after.is_some(), "never landed");
    }
}

/// Walking into a crate pushes it. The crate tumbles off the player's line
/// down the slope, and how far it gets before the player has walked past
/// varies with the body's height in no order (2.1 to 2.4 m at the stage 11
/// pace), so the bar is well under the least of those.
#[test]
fn pushes_dynamic_bodies() {
    for (name, body) in BODIES {
        println!("{name}:");
        let mut sim = Sim::new(Vec2::new(0.0, 0.0), body);
        let size = 0.8;
        let crate_y = sim.heightmap.height_at(0.0, -3.0) + size * 0.5 + 0.2;
        let body = sim
            .app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::cuboid(size, size, size),
                ColliderDensity(200.0),
                GameLayer::dynamic(),
                Transform::from_xyz(0.0, crate_y, -3.0),
            ))
            .id();
        sim.settle();
        let start = sim.app.world().get::<Transform>(body).unwrap().translation;
        sim.actions().movement = Vec2::Y; // yaw 0 faces -Z, towards the crate
        for _ in 0..(4 * FIXED_HZ as usize) {
            sim.step();
        }
        let end = sim.app.world().get::<Transform>(body).unwrap().translation;
        let pushed = start.z - end.z;
        println!("crate pushed {pushed:.2} m");
        assert!(pushed > 1.2, "crate only moved {pushed} m");
    }
}

impl Sim {
    fn stance(&mut self) -> (Stance, Posture, Form) {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<(&Stance, &Posture, &BodyShape), With<Player>>();
        let (stance, posture, shape) = query.single(world).unwrap();
        (stance.clone(), *posture, shape.form)
    }

    /// One frame with the keys as `press` leaves them, then let go.
    fn press(&mut self, press: impl FnOnce(&mut Actions)) {
        press(&mut self.actions());
        self.step();
        let mut actions = self.actions();
        actions.crouch_tap = false;
        actions.crouch_scroll = 0.0;
        actions.prone = false;
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * FIXED_HZ as f32) as usize {
            self.step();
        }
    }

    /// A slab over the player's head, its underside `above` metres over
    /// the feet.
    fn ceiling(&mut self, above: f32) {
        let feet = self.player().0;
        self.app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(4.0, 0.2, 4.0),
            GameLayer::terrain(),
            Transform::from_translation(feet + Vec3::Y * (above + 0.1)),
        ));
        self.step();
    }

    fn height(&mut self) -> f32 {
        match self.stance().2 {
            Form::Upright { height } => height,
            Form::Prone { .. } => panic!("prone"),
        }
    }
}

/// The wheel with the crouch key held moves the capsule in even steps from
/// standing to the full crouch, the feet staying where they are.
#[test]
fn the_wheel_steps_the_stance() {
    let movement = Movement::from_repository();
    let steps = movement.stance.steps;
    for (name, body) in BODIES {
        println!("{name}:");
        let mut sim = Sim::new(Vec2::new(10.0, 10.0), body);
        sim.settle();
        let feet = sim.player().0;
        let mut last = sim.height();
        assert!((last - body.height).abs() < 1e-3);
        for step in 1..=steps {
            sim.press(|actions| actions.crouch_scroll = -1.0);
            sim.run(1.0);
            let height = sim.height();
            let wanted = movement.capsule_height(&body, step as f32 / steps as f32);
            println!("step {step}: {height:.3} m");
            assert!((height - wanted).abs() < 1e-3, "step {step}: {height} m");
            assert!(height < last);
            last = height;
        }
        // Past the full crouch nothing more happens.
        sim.press(|actions| actions.crouch_scroll = -1.0);
        sim.run(0.5);
        assert!((sim.height() - last).abs() < 1e-3);
        assert!(
            sim.player().0.distance(feet) < 0.01,
            "the feet moved {} m",
            sim.player().0.distance(feet)
        );
        // Two notches up, then a tap stands and a tap returns there.
        sim.press(|actions| actions.crouch_scroll = 2.0);
        sim.run(1.0);
        let chosen = sim.height();
        sim.press(|actions| actions.crouch_tap = true);
        sim.run(1.0);
        assert!((sim.height() - body.height).abs() < 1e-3);
        sim.press(|actions| actions.crouch_tap = true);
        sim.run(1.0);
        assert!((sim.height() - chosen).abs() < 1e-3);
    }
}

/// The capsule follows the stance without a step: no tick moves its top
/// more than a few centimetres.
#[test]
fn the_capsule_follows_smoothly() {
    for (_, body) in BODIES {
        let mut sim = Sim::new(Vec2::new(10.0, 10.0), body);
        sim.settle();
        sim.press(|actions| actions.crouch_tap = true);
        let mut last = sim.height();
        let mut largest = 0.0f32;
        for _ in 0..120 {
            sim.step();
            let height = sim.height();
            largest = largest.max((height - last).abs());
            last = height;
        }
        println!("largest step {largest:.4} m");
        assert!(largest < 0.08, "the top moved {largest} m in a tick");
        assert!((last - Movement::from_repository().capsule_height(&body, 1.0)).abs() < 1e-3);
    }
}

/// Under something low the body rises only as far as fits and stays
/// there; once clear it rises when asked, not before.
#[test]
fn stands_no_higher_than_fits() {
    let movement = Movement::from_repository();
    for (name, body) in BODIES {
        println!("{name}:");
        let mut sim = Sim::new(Vec2::new(10.0, 10.0), body);
        sim.settle();
        sim.press(|actions| actions.crouch_tap = true);
        sim.run(1.0);
        let low = body.height * 0.8;
        sim.ceiling(low);
        let feet = sim.player().0;
        sim.press(|actions| actions.crouch_tap = true);
        sim.run(1.0);
        assert!(
            sim.player().0.distance(feet) < 0.002,
            "pushed {} m by what is above",
            sim.player().0.distance(feet)
        );
        let height = sim.height();
        println!(
            "under {low:.3} m: {height:.3} m, {:?}",
            sim.stance().0.clearance
        );
        assert!(
            height < low && height > low - 0.06,
            "{height} m under {low} m"
        );
        assert!(matches!(sim.stance().0.clearance, Clearance::Low(_)));
        // Walk out from under it: still as low as it was.
        sim.actions().movement = Vec2::Y;
        sim.run(2.0);
        sim.actions().movement = Vec2::ZERO;
        sim.run(0.5);
        assert!((sim.height() - height).abs() < 1e-3, "rose unasked");
        // Asked, it stands.
        sim.press(|actions| actions.crouch_tap = true);
        sim.run(1.0);
        assert!((sim.height() - movement.capsule_height(&body, 0.0)).abs() < 1e-3);
    }
}

/// Prone and back: down where there is room, up to the stance it had; a
/// prone body under something too low for the crouch stays down.
#[test]
fn lies_down_and_gets_up() {
    let movement = Movement::from_repository();
    for (name, body) in BODIES {
        println!("{name}:");
        let mut sim = Sim::new(Vec2::new(10.0, 10.0), body);
        sim.settle();
        let feet = sim.player().0;
        sim.press(|actions| actions.prone = true);
        sim.run(2.0);
        assert_eq!(sim.stance().1, Posture::Prone);
        assert!(matches!(sim.stance().2, Form::Prone { .. }));
        assert!(sim.player().1, "prone and not on the ground");
        let moved = sim.player().0.distance(feet);
        assert!(moved < 0.25, "moved {moved} m lying down");

        // Something too low to crouch under: it stays prone.
        sim.ceiling(movement.capsule_height(&body, 1.0) - 0.2);
        sim.press(|actions| actions.prone = true);
        sim.run(2.0);
        assert_eq!(sim.stance().1, Posture::Prone);
        assert!(sim.stance().0.prone);
    }
    for (_, body) in BODIES {
        let mut sim = Sim::new(Vec2::new(10.0, 10.0), body);
        sim.settle();
        sim.press(|actions| actions.prone = true);
        sim.run(2.0);
        // Jump raises a prone body to the crouch.
        let now = sim
            .app
            .world()
            .resource::<Time<Virtual>>()
            .elapsed_secs_f64();
        sim.actions().jump_pressed_at = Some(now);
        sim.run(2.5);
        assert_eq!(sim.stance().1, Posture::Upright);
        assert!((sim.height() - movement.capsule_height(&body, 1.0)).abs() < 1e-3);
        // And stands a crouched one up, without a jump.
        let ground = sim.player().0.y;
        let now = sim
            .app
            .world()
            .resource::<Time<Virtual>>()
            .elapsed_secs_f64();
        sim.actions().jump_pressed_at = Some(now);
        let mut top = ground;
        for _ in 0..90 {
            sim.step();
            top = top.max(sim.player().0.y);
        }
        assert!(
            top - ground < 0.05,
            "jumped {} m from a crouch",
            top - ground
        );
        assert!((sim.height() - body.height).abs() < 1e-3);
    }
}

/// Crouched and prone, the body crosses hills and chunk seams as it does
/// standing: on the ground, not in it, no jitter.
#[test]
fn low_stances_cross_hills() {
    for (name, body) in BODIES {
        for prone in [false, true] {
            let mut sim = Sim::new(Vec2::new(-37.0, 200.0), body);
            sim.settle();
            if prone {
                sim.press(|actions| actions.prone = true);
            } else {
                sim.press(|actions| actions.crouch_tap = true);
            }
            sim.run(2.0);
            sim.actions().movement = Vec2::Y;
            let ticks = 40 * FIXED_HZ as usize;
            let mut heights = Vec::with_capacity(ticks);
            let (mut airborne, mut lowest, mut highest) = (0, f32::MAX, f32::MIN);
            let start = sim.player().0;
            for _ in 0..ticks {
                sim.step();
                let (position, grounded) = sim.player();
                let clearance = sim.clearance();
                lowest = lowest.min(clearance);
                highest = highest.max(clearance);
                airborne += !grounded as usize;
                heights.push(position.y);
            }
            let travelled = sim.player().0.distance(start);
            let jerk = heights
                .windows(3)
                .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
                .fold(0.0, f32::max);
            println!(
                "{name} prone {prone}: {travelled:.1} m, airborne {airborne}, clearance {lowest:.4}..{highest:.4} m, max d2y {jerk:.5} m"
            );
            assert!(travelled > 20.0, "only travelled {travelled} m");
            assert_eq!(airborne, 0, "lost the ground on {airborne} ticks");
            assert!(lowest > -0.01, "sank {lowest} m");
            // Prone, the hips ride a little higher over a hollow than
            // feet do: the body is a metre and more long.
            assert!(highest < 0.08, "floated {highest} m");
            assert!(jerk < 0.01, "vertical jitter {jerk} m");
        }
    }
}

impl Sim {
    /// Horizontal speed, m/s.
    fn speed(&mut self) -> f32 {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<&LinearVelocity, With<Player>>();
        query.single(world).unwrap().0.with_y(0.0).length()
    }

    fn locomotion(&mut self) -> Locomotion {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<&Locomotion, With<Player>>();
        query.single(world).unwrap().clone()
    }

    /// The speed settled at after a while with the keys as they are.
    fn pace(&mut self) -> f32 {
        self.run(1.5);
        let ticks = FIXED_HZ as usize;
        (0..ticks)
            .map(|_| {
                self.step();
                self.speed()
            })
            .sum::<f32>()
            / ticks as f32
    }
}

/// Speed follows the stance, the posture, the direction and the keys.
#[test]
fn speed_follows_the_stance() {
    let movement = Movement::from_repository();
    let speeds = movement.speeds;
    for (name, body) in BODIES {
        // Nearly level ground, so the slope takes next to nothing.
        let mut sim = Sim::new(Vec2::new(10.0, 10.0), body);
        sim.settle();
        sim.actions().movement = Vec2::Y;
        let jog = sim.pace();
        let mut last = jog;
        let mut paces = vec![jog];
        for _ in 0..movement.stance.steps {
            sim.press(|actions| actions.crouch_scroll = -1.0);
            let pace = sim.pace();
            assert!(pace < last, "{name}: lower and no slower ({pace} m/s)");
            last = pace;
            paces.push(pace);
        }
        println!("{name}: forward by stance {paces:.2?}");
        assert!((jog - speeds.jog).abs() < speeds.jog * 0.12, "jog {jog}");
        assert!((last - speeds.crouch).abs() < speeds.crouch * 0.12);

        // Sprint stands the body up and is the fastest.
        sim.actions().sprint = true;
        let sprint = sim.pace();
        assert!(sim.stance().0.height < 0.01, "sprinting in a crouch");
        assert!((sprint - speeds.sprint).abs() < speeds.sprint * 0.12);
        // Not sideways or backwards.
        sim.actions().movement = Vec2::X;
        let sideways = sim.pace();
        sim.actions().movement = Vec2::NEG_Y;
        let backward = sim.pace();
        sim.actions().sprint = false;
        assert!(sideways < speeds.jog && backward < sideways);

        // The slow walk, then the crawl.
        sim.actions().movement = Vec2::Y;
        sim.press(|actions| actions.toggle_walk = true);
        sim.actions().toggle_walk = false;
        let walk = sim.pace();
        sim.press(|actions| actions.toggle_walk = true);
        sim.actions().toggle_walk = false;
        sim.press(|actions| actions.prone = true);
        sim.run(1.0);
        // Nothing moves while it lies down.
        assert!(sim.speed() < 0.05, "moving while lying down");
        let crawl = sim.pace();
        println!(
            "{name}: sprint {sprint:.2}, sideways {sideways:.2}, backward {backward:.2}, walk {walk:.2}, crawl {crawl:.2}"
        );
        assert!((walk - speeds.walk).abs() < speeds.walk * 0.12);
        assert!((crawl - speeds.crawl).abs() < speeds.crawl * 0.2);
    }
}

/// A jump comes down lightly, a long fall heavily, a step not at all.
#[test]
fn landings_are_light_or_heavy() {
    for (_, body) in BODIES {
        let mut sim = Sim::new(Vec2::new(10.0, 10.0), body);
        sim.settle();
        assert_eq!(sim.locomotion().landed, None);
        let now = sim
            .app
            .world()
            .resource::<Time<Virtual>>()
            .elapsed_secs_f64();
        sim.actions().jump_pressed_at = Some(now);
        sim.step();
        sim.step();
        assert_eq!(sim.stance().1, Posture::Airborne);
        sim.run(1.5);
        assert_eq!(sim.stance().1, Posture::Upright);
        let light = sim.locomotion().landed.expect("no landing after a jump");
        assert!(!light.heavy);

        // A fall from three metres: a jump that high.
        sim.app.world_mut().resource_mut::<Movement>().jump.height = 3.0;
        let now = sim
            .app
            .world()
            .resource::<Time<Virtual>>()
            .elapsed_secs_f64();
        sim.actions().jump_pressed_at = Some(now);
        sim.run(3.0);
        let heavy = sim.locomotion().landed.unwrap();
        assert!(heavy.heavy && heavy.at > light.at);
        assert_eq!(sim.stance().1, Posture::Upright);
        // It takes a moment to get going again.
        sim.actions().movement = Vec2::Y;
        sim.run(0.3);
        assert!(sim.speed() > 0.2);
    }
}

/// A prone body lies along the slope: its chest and its legs are both on
/// the ground, uphill, downhill and across.
#[test]
fn prone_lies_along_the_ground() {
    for (name, body) in BODIES {
        // The steepest hillside around.
        let heightmap = Heightmap::generate(512, 1.0, HillParams::default());
        let slope = |x: f32, z: f32| {
            let dx = heightmap.height_at(x + 1.0, z) - heightmap.height_at(x - 1.0, z);
            let dz = heightmap.height_at(x, z + 1.0) - heightmap.height_at(x, z - 1.0);
            dx.hypot(dz)
        };
        let place = (-40..=40)
            .flat_map(|x| (-40..=40).map(move |z| Vec2::new(x as f32 * 5.0, z as f32 * 5.0)))
            .max_by(|a, b| slope(a.x, a.y).total_cmp(&slope(b.x, b.y)))
            .unwrap();
        let mut sim = Sim::new(place, body);
        sim.settle();
        sim.press(|actions| actions.prone = true);
        sim.run(2.0);
        let mut steepest = 0.0f32;
        let mut worst = 0.0f32;
        for turn in 0..8 {
            sim.app.world_mut().resource_mut::<PlayerLook>().yaw =
                turn as f32 * std::f32::consts::FRAC_PI_4;
            sim.run(2.5);
            let world = sim.app.world_mut();
            let mut query =
                world.query_filtered::<(&Transform, &Facing, &Posture, &Lie), With<Player>>();
            let (transform, facing, posture, lie) = query.single(world).unwrap();
            let rotation = super::body_rotation(*facing, *posture, *lie);
            let feet = transform.translation;
            steepest = steepest.max(lie.normal.angle_between(Vec3::Y).to_degrees());
            // Points along the body's underside against the terrain.
            for along in [-0.5, -0.25, 0.0, 0.25] {
                let point = feet + rotation * Vec3::Z * (along * body.height);
                let off = point.y - sim.heightmap.height_at(point.x, point.z);
                worst = worst.max(off.abs());
            }
        }
        println!("{name}: slope up to {steepest:.1} deg, off the ground by at most {worst:.3} m");
        assert!(steepest > 4.0, "not much of a hillside: {steepest} deg");
        assert!(worst < 0.08, "{worst} m off the ground");
    }
}

/// Leaning beside a wall: the lean stops short of it, the head's ball is
/// never in it, and the other way the lean is whole. Standing and at the
/// full crouch, both bodies. The capsule does not move.
#[test]
fn a_lean_stops_at_a_wall() {
    let movement = Movement::from_repository();
    let tuning = movement.lean;
    for (name, body) in BODIES {
        for crouched in [false, true] {
            let mut sim = Sim::new(Vec2::new(-37.0, 200.0), body);
            sim.settle();
            if crouched {
                sim.actions().crouch_tap = true;
                sim.step();
                sim.actions().crouch_tap = false;
                sim.settle();
            }
            let (feet, _) = sim.player();
            // Facing -Z (yaw 0), the body's right is +X. A wall whose
            // near face is 0.40 m from the body's middle: clear of the
            // capsule (0.35 m), in the way of a lean.
            let face = 0.40;
            sim.app.world_mut().spawn((
                RigidBody::Static,
                Collider::cuboid(0.4, 6.0, 6.0),
                GameLayer::terrain(),
                Transform::from_translation(feet + Vec3::X * (face + 0.2)),
            ));
            sim.settle();
            let limit = tuning.limit(if crouched { 1.0 } else { 0.0 }, 0.0);

            sim.actions().lean_right = true;
            sim.settle();
            sim.settle();
            let lean = sim.lean();
            let head = lean.amount * limit.head_offset;
            println!(
                "{name}, crouched {crouched}: leans {:.3} of the way, head {head:.3} m out",
                lean.amount
            );
            // Standing the wall stops it; the shorter lean of the crouch
            // may fit whole.
            assert!(lean.amount > 0.5, "{}", lean.amount);
            if !crouched {
                assert!(lean.amount < 0.95, "{}", lean.amount);
                assert!(lean.stopped());
            }
            // The ball round the head is short of the wall by the margin.
            assert!(
                head + tuning.head_radius <= face - tuning.margin + 1e-3,
                "{name}: the head is {head} m out"
            );
            // The capsule stayed where it was.
            assert!(sim.player().0.distance(feet) < 0.01);

            sim.actions().lean_right = false;
            sim.actions().lean_left = true;
            sim.settle();
            sim.settle();
            let lean = sim.lean();
            assert_eq!(lean.amount, -1.0, "{name}");
            assert!(!lean.stopped());

            // A sprint cancels it.
            sim.actions().movement = Vec2::Y;
            sim.actions().sprint = true;
            sim.settle();
            if !crouched {
                assert_eq!(sim.lean().amount, 0.0, "{name}");
            }
        }
    }
}
