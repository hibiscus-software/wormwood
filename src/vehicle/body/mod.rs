/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A vehicle's rigid body: one body on the vehicle's root with the mass,
//! centre of mass and inertia of its definition, and the collision shapes
//! stored in its full-detail model as child colliders.
//!
//! The shapes are made from the definition's copy of the model, not from
//! a spawned scene, so the body is the same whichever detail level is
//! shown and exists where no scene is. Each collider is a direct child of
//! the body, placed where its node is under the vehicle's pose: a door's
//! shape follows its door, the spare's its carrier. They all belong to the
//! one body, and none of them adds to its mass.
//!
//! Wheels have no colliders: the body stands on the cast wheels of
//! `super::dynamics`.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{physics::GameLayer, world::terrain::CollisionObserver};

use super::{
    Omitted, Vehicle,
    controls::Cab,
    dash::DashShown,
    definition::{BodyKind, Definitions, Shape, VehicleDef},
    dynamics::{RunningGear, VehicleControls},
    parts::{Fitout, Parts, PartsState, Preset},
    pose::VehiclePose,
    powertrain::{AutoClutch, Drivetrain, EngineState},
    wear::{WearRun, WearState},
};

/// A vehicle may sleep once it is slower than this (m/s and rad/s): well
/// under Avian's own threshold, so that one creeping down a slope is
/// never frozen where it is.
const SLEEP_BELOW: f32 = 0.03;

/// A vehicle's colliders, one for each of its definition's `collision`.
#[derive(Component, Debug, Default)]
pub struct VehicleBody {
    pub colliders: Vec<Entity>,
}

/// A collider of a vehicle: which of the definition's `collision` it is.
#[derive(Component, Clone, Copy, Debug)]
pub struct VehicleCollider(pub usize);

pub(super) fn build(app: &mut App) {
    app.add_observer(add_body)
        .add_systems(Update, pose_colliders);
}

/// The collider of a stored shape.
pub(crate) fn collider(def: &VehicleDef, shape: &Shape, name: &str) -> Collider {
    match shape {
        Shape::Hull(points) => Collider::convex_hull(points).unwrap_or_else(|| {
            panic!(
                "vehicle {}: the points of {name} span no convex hull",
                def.id
            )
        }),
        Shape::Box(half) => Collider::cuboid(half.x * 2.0, half.y * 2.0, half.z * 2.0),
    }
}

/// Gives a new vehicle its body and colliders.
fn add_body(
    add: On<Add<Vehicle>>,
    mut commands: Commands,
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, &VehiclePose, Option<&Fitout>, Option<&Omitted>)>,
) {
    let Ok((vehicle, pose, fitout, without)) = vehicles.get(add.entity) else {
        return;
    };
    let def = defs.get(vehicle.def);
    let without = without.map_or(0, |without| without.0);
    let colliders = def
        .rig
        .collision
        .iter()
        .enumerate()
        .map(|(at, &node)| {
            let name = &def.collision[at];
            let shape = def.model.nodes[node]
                .shape
                .as_ref()
                .unwrap_or_else(|| panic!("vehicle {}: {name} holds no shape", def.id));
            let mut made = commands.spawn((
                Name::new(name.clone()),
                VehicleCollider(at),
                collider(def, shape, name),
                // What it hits is told of, for the damage (handoff V7).
                CollisionEventsEnabled,
                GameLayer::vehicle(),
                pose.to_root(def, node),
                ChildOf(add.entity),
            ));
            // Kept, so that the shapes stay one for one with the list,
            // but nothing touches it.
            if def.collision_without(at, without) {
                made.insert(ColliderDisabled);
            }
            made.id()
        })
        .collect();
    let mut body = commands.entity(add.entity);
    body.insert(VehicleBody { colliders });
    match def.body {
        BodyKind::Static => {
            body.insert(RigidBody::Static);
        }
        BodyKind::Dynamic => {
            body.insert((
                RigidBody::Dynamic,
                Mass(def.mass_kg),
                CenterOfMass(def.centre_of_mass()),
                AngularInertia::new(def.inertia()),
                // The numbers are the definition's: the hulls add nothing.
                NoAutoMass,
                NoAutoCenterOfMass,
                NoAutoAngularInertia,
                // Drawn between its fixed steps, as the player is: whoever
                // rides in it sees the cab and the world move together at
                // any frame rate (handoff V4).
                TransformInterpolation,
                // The ground's collision stands round it while it is
                // awake (handoff M5).
                CollisionObserver::VEHICLE,
            ));
            if let Some(chassis) = &def.chassis {
                // The controls may have come with the vehicle: one that is
                // spawned parked has its handbrake on from the first step.
                body.insert_if_new(VehicleControls::default());
                let preset = fitout.map_or(&Preset::Complete, |fitout| &fitout.0);
                let parts = Parts::new(def, preset);
                body.insert((
                    RunningGear::new(def),
                    Drivetrain::new(chassis, def.wheels.nodes.len()),
                    EngineState::default(),
                    PartsState::of(def, &parts, chassis.powertrain.cooling.air_c),
                    parts,
                    WearRun::default(),
                    WearState::default(),
                    AutoClutch::default(),
                    DashShown::default(),
                    Cab::default(),
                    SleepThreshold {
                        linear: SLEEP_BELOW,
                        angular: SLEEP_BELOW,
                    },
                ));
            }
        }
    }
}

/// Moves the colliders with the parts they hang from.
fn pose_colliders(
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, &VehiclePose, &VehicleBody), Changed<VehiclePose>>,
    mut colliders: Query<&mut Transform, With<VehicleCollider>>,
) {
    for (vehicle, pose, body) in &vehicles {
        let def = defs.get(vehicle.def);
        for (at, &entity) in body.colliders.iter().enumerate() {
            let Ok(mut transform) = colliders.get_mut(entity) else {
                continue;
            };
            let placed = pose.to_root(def, def.rig.collision[at]);
            if *transform != placed {
                *transform = placed;
            }
        }
    }
}
