/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Handoff M5: the jeep on the first slice's ground, whose collision is a
//! pool of tiles round whatever is awake (`world::terrain::tiles`), against
//! the jeep on one heightfield over the whole slice.

use std::time::Duration;

use avian3d::prelude::*;
use bevy::{mesh::MeshPlugin, prelude::*, time::TimeUpdateStrategy};

use super::course::jeep;
use crate::{
    physics::{FIXED_HZ, GRAVITY, GameLayer},
    vehicle::{
        Definitions, RunningGear, VehicleControls, body, debug::checks, dynamics, powertrain,
    },
    world::{
        map::tests::slice01,
        terrain::{
            self, CollisionObserver, Heightmap, HeldForGround, TerrainCollider, TerrainTiles,
        },
    },
};

/// The vehicle's systems on the slice's ground: its tiles, or one
/// heightfield.
fn app(tiles: bool) -> App {
    let (_, heightmap) = slice01();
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
    .insert_resource(Definitions::load())
    .insert_resource(heightmap.clone());
    body::build(&mut app);
    dynamics::build(&mut app);
    powertrain::build(&mut app);
    crate::vehicle::wear::build(&mut app);
    crate::vehicle::parts::build(&mut app);
    crate::vehicle::access::build(&mut app);
    checks::build(&mut app);
    if tiles {
        terrain::tiles::build(&mut app);
        terrain::tiles::spawn(&mut app.world_mut().commands(), heightmap);
        app.world_mut().flush();
    } else {
        app.world_mut().spawn((
            TerrainCollider,
            RigidBody::Static,
            terrain::heightfield_collider(heightmap),
            GameLayer::terrain(),
            Transform::from_xyz(heightmap.centre().x, 0.0, heightmap.centre().y),
        ));
    }
    app.finish();
    app.cleanup();
    // The first update only initialises time.
    app.update();
    app
}

/// A level place in the slice's fields, 20 m west of a seam between two
/// tiles.
fn before_a_seam(heightmap: &Heightmap) -> Vec2 {
    let (map, _) = slice01();
    let middle = 0.5 * (map.fields.min + map.fields.max);
    let cell = terrain::CHUNK_CELLS as f32 * heightmap.spacing();
    let seam = heightmap.origin().x + ((middle.x - heightmap.origin().x) / cell).round() * cell;
    Vec2::new(seam - 20.0, middle.y)
}

/// The jeep set on the ground at a place, facing east.
fn facing_east(heightmap: &Heightmap, xz: Vec2) -> Transform {
    Transform::from_xyz(xz.x, heightmap.height_at(xz.x, xz.y) + 0.02, xz.y)
        .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2))
}

/// The jeep rolling east at 54 km/h over a seam: where it was at every
/// step of four seconds, and how many of its wheels were on the ground.
fn roll(tiles: bool) -> Vec<(Vec3, usize)> {
    let (_, heightmap) = slice01();
    let mut app = app(tiles);
    let at = facing_east(heightmap, before_a_seam(heightmap));
    let jeep = jeep(&mut app, at);
    app.world_mut()
        .entity_mut(jeep)
        .insert(LinearVelocity(Vec3::X * 15.0));
    let mut path = Vec::new();
    for _ in 0..2000 {
        app.update();
        let world = app.world();
        // On tiles it waits, held, for its ground, and goes on from there.
        if world.get::<HeldForGround>(jeep).is_some() {
            assert!(path.is_empty(), "held again on the way");
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        let place = world.get::<Transform>(jeep).unwrap().translation;
        let gear = world.get::<RunningGear>(jeep).unwrap();
        path.push((
            place,
            gear.wheels.iter().filter(|wheel| wheel.grounded).count(),
        ));
        if path.len() == (4.0 * FIXED_HZ) as usize {
            return path;
        }
    }
    panic!("the jeep's ground never stood");
}

/// Crossing a tile's edge at speed leaves no step: the jeep rolls over a
/// seam on the tiles exactly as it does on the one heightfield.
#[test]
fn the_jeep_crosses_a_seam_as_on_the_whole_ground() {
    let whole = roll(false);
    let tiled = roll(true);
    let gone = tiled.last().unwrap().0.x - tiled[0].0.x;
    assert!(gone > 30.0, "it rolled only {gone} m");
    let apart = whole
        .iter()
        .zip(&tiled)
        .map(|(a, b)| a.0.distance(b.0))
        .fold(0.0, f32::max);
    let wheels = whole.iter().zip(&tiled).filter(|(a, b)| a.1 != b.1).count();
    println!("{gone} m over the seam: {apart} m apart at most, wheels differ on {wheels} steps");
    assert!(apart < 0.02, "{apart} m apart");
    assert!(wheels <= 2, "wheels on the ground differ on {wheels} steps");
}

/// Park the UAZ, walk 500 m away and come back: it has not moved or sunk.
/// While nobody is near it has no ground and is held; nothing wakes it
/// when its ground goes or comes.
#[test]
fn a_parked_jeep_stays_put_while_its_ground_is_away() {
    let (_, heightmap) = slice01();
    let mut app = app(true);
    let at = before_a_seam(heightmap);
    let who = app
        .world_mut()
        .spawn((
            CollisionObserver::PLAYER,
            Transform::from_xyz(at.x + 6.0, 0.0, at.y),
            GlobalTransform::from_xyz(at.x + 6.0, 0.0, at.y),
        ))
        .id();
    let walk = |app: &mut App, to: Vec2, seconds: f32| {
        let mut place = app.world_mut().get_mut::<Transform>(who).unwrap();
        (place.translation.x, place.translation.z) = (to.x, to.y);
        for _ in 0..(seconds * FIXED_HZ as f32) as usize {
            app.update();
        }
    };
    let jeep = jeep(&mut app, facing_east(heightmap, at));
    app.world_mut().entity_mut(jeep).insert(VehicleControls {
        handbrake: true,
        ..default()
    });
    walk(&mut app, at + Vec2::new(6.0, 0.0), 8.0);
    assert!(
        app.world().get::<Sleeping>(jeep).is_some(),
        "it did not sleep"
    );
    let parked = *app.world().get::<Transform>(jeep).unwrap();
    let under = heightmap.height_at(parked.translation.x, parked.translation.z);
    assert!(
        (parked.translation.y - under).abs() < 0.1,
        "it is not on the ground"
    );

    walk(&mut app, at + Vec2::new(500.0, 0.0), 5.0);
    assert!(app.world().get::<HeldForGround>(jeep).is_some());
    let tiles = app.world().resource::<TerrainTiles>();
    assert!(!tiles.stand_round(at, 1.0), "its ground still stands");
    let away = *app.world().get::<Transform>(jeep).unwrap();
    assert_eq!(away, parked, "it moved while its ground was away");

    walk(&mut app, at + Vec2::new(6.0, 0.0), 8.0);
    assert!(app.world().get::<HeldForGround>(jeep).is_none());
    let back = *app.world().get::<Transform>(jeep).unwrap();
    let moved = back.translation.distance(parked.translation);
    let turned = back.rotation.angle_between(parked.rotation).to_degrees();
    println!("back after 500 m: moved {moved} m, turned {turned} degrees");
    assert!(moved < 0.005, "it moved {moved} m");
    assert!(turned < 0.1, "it turned {turned} degrees");
}
