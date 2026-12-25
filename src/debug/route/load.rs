/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The fixed load of the benchmark route: vehicles parked beside the
//! `town` leg and characters walking on the spot there, so that the cost
//! of vehicles and characters in view has a number later work on them can
//! be compared with. `WORMWOOD_CAPTURE_ROUTE_LOAD=1` asks for it; the
//! route's file says what stands where.
//!
//! Nothing drives the vehicles and nothing moves the characters: the
//! vehicles are whatever a parked vehicle is, and the characters play the
//! walk's stride without leaving their place.

use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    app::AppState,
    character::{
        animation::AnimationDrive,
        model::{Character, Detail},
    },
    vehicle::{Definitions, spawn_vehicle},
    world::terrain::Heightmap,
};

/// Set to have the load spawned.
pub const ENV_VAR: &str = "WORMWOOD_CAPTURE_ROUTE_LOAD";

/// What stands beside the route.
#[derive(Resource, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Load {
    pub vehicles: Vec<Parked>,
    pub characters: Vec<Walker>,
}

/// A vehicle: its definition and finish, where it stands (world X, Z) and
/// which way it points, degrees clockwise from north.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Parked {
    pub id: String,
    pub finish: usize,
    pub at: (f32, f32),
    pub heading: f32,
}

/// A character of `characters.ron`, walking on the spot at `speed` m/s.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Walker {
    pub id: String,
    pub at: (f32, f32),
    pub heading: f32,
    pub speed: f32,
}

/// A character of the load, and the speed its stride is played at.
#[derive(Component, Clone, Copy, Debug)]
struct Walking(f32);

pub(super) fn build(app: &mut App, load: Load) {
    info!(
        "route: fixed load of {} vehicles and {} characters",
        load.vehicles.len(),
        load.characters.len()
    );
    app.insert_resource(load)
        .add_systems(OnEnter(AppState::InGame), spawn)
        .add_systems(Update, walk);
}

fn spawn(
    mut commands: Commands,
    load: Res<Load>,
    defs: Res<Definitions>,
    heightmap: Res<Heightmap>,
) {
    let on_ground = |at: (f32, f32)| Vec3::new(at.0, heightmap.height_at(at.0, at.1), at.1);
    for parked in &load.vehicles {
        let def = defs.find(&parked.id).unwrap_or_else(|| {
            panic!(
                "the benchmark route parks a {}, which is no vehicle",
                parked.id
            )
        });
        // A vehicle's nose is -Z; a positive turn about Y takes it west.
        let place = Transform::from_translation(on_ground(parked.at))
            .with_rotation(Quat::from_rotation_y(-parked.heading.to_radians()));
        spawn_vehicle(&mut commands, &defs, def, parked.finish, place);
    }
    for walker in &load.characters {
        // A character faces +Z.
        let place = Transform::from_translation(on_ground(walker.at)).with_rotation(
            Quat::from_rotation_y(std::f32::consts::PI - walker.heading.to_radians()),
        );
        commands.spawn((
            Name::new(format!("Route character {}", walker.id)),
            Character {
                id: walker.id.clone(),
                detail: Detail::Near,
            },
            Walking(walker.speed),
            place,
        ));
    }
}

/// Keeps the load's characters striding.
fn walk(mut characters: Query<(&Walking, &mut AnimationDrive)>) {
    for (walking, mut drive) in &mut characters {
        drive.velocity = Vec2::new(0.0, walking.0);
        drive.grounded = true;
    }
}
