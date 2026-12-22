/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Kinematic character controller built on Avian's move-and-slide.
//!
//! The player's transform is the point under its feet. The shape that is
//! moved ([`BodyShape`]) stands on that point: an upright capsule whose
//! height follows the stance, or a capsule lying along a prone body.
//!
//! Runs in `FixedUpdate`, before the physics step. Per tick:
//! 1. probe for ground under the shape ([`detect_ground`]),
//! 2. the stance gives the shape its size (`stance::update`) and input
//!    becomes velocity (`locomotion::drive`),
//! 3. move-and-slide, then snap down onto the ground when walking,
//! 4. push dynamic bodies the shape ran into.
//!
//! While grounded, velocity follows the ground plane and gravity is not
//! integrated, so the capsule neither slides on walkable slopes nor hops off
//! downhill slopes and crests. See `docs/decisions/0003-character-controller.md`.

use avian3d::{math::*, prelude::*};
use bevy::prelude::*;

use super::{Movement, Player};
use crate::{character::skeleton::BodyMeasurements, physics::GameLayer};

/// Runtime state of the controller.
#[derive(Component, Debug)]
pub struct CharacterState {
    pub grounded: bool,
    /// Normal of the ground under the capsule (up when airborne).
    pub ground_normal: Vec3,
    /// Fixed-time seconds when the capsule was last grounded.
    pub(super) last_grounded_at: f32,
    /// Fixed-time seconds of the last jump.
    pub(super) jumped_at: f32,
    /// Set for the tick in which a jump started; disables ground snapping.
    pub(super) jumping: bool,
    contacts: Vec<Contact>,
}

impl Default for CharacterState {
    fn default() -> Self {
        Self {
            grounded: false,
            ground_normal: Vec3::Y,
            last_grounded_at: f32::NEG_INFINITY,
            jumped_at: f32::NEG_INFINITY,
            jumping: false,
            contacts: Vec::new(),
        }
    }
}

/// A surface the capsule ran into during move-and-slide.
#[derive(Debug)]
struct Contact {
    collider: Entity,
    point: Vec3,
    /// Surface normal, pointing away from the surface towards the capsule.
    normal: Vec3,
    /// Capsule velocity going into the contact.
    velocity: Vec3,
}

/// What the body's shape is at the moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// A capsule standing on the feet, `height` metres tall.
    Upright { height: f32 },
    /// A capsule lying along the body, which faces along `rotation`'s +Z
    /// with `rotation`'s +Y away from the ground.
    Prone { rotation: Quat },
}

/// The shape the controller moves, standing on the player's transform (the
/// point under the feet). The player's [`Collider`] is the same shape, for
/// everything else in the world.
#[derive(Component, Debug)]
pub struct BodyShape {
    pub form: Form,
    collider: Collider,
    /// A slightly slimmer copy used for ground probing, so the probe does
    /// not start inside surfaces the shape is touching.
    probe: Collider,
    /// The shape's middle, from the feet.
    pub centre: Vec3,
    pub rotation: Quat,
    pub radius: f32,
    /// The capsule's whole length, ends included.
    pub length: f32,
}

impl BodyShape {
    pub fn new(movement: &Movement, measurements: &BodyMeasurements, form: Form) -> Self {
        let (radius, length, centre, rotation) = match form {
            Form::Upright { height } => (
                movement.capsule_radius,
                height,
                Vec3::Y * (height * 0.5),
                Quat::IDENTITY,
            ),
            Form::Prone { rotation } => {
                let tall = measurements.capsule_height();
                let radius = movement.stance.prone_radius * tall;
                (
                    radius,
                    movement.stance.prone_length * tall,
                    rotation * Vec3::new(0.0, radius, movement.stance.prone_centre * tall),
                    // A capsule's length is its +Y: laid along the body.
                    rotation * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                )
            }
        };
        let straight = (length - 2.0 * radius).max(0.0);
        Self {
            form,
            collider: Collider::capsule(radius, straight),
            probe: Collider::capsule(radius * 0.95, straight),
            centre,
            rotation,
            radius,
            length,
        }
    }

    /// The shape as the player's collider: placed from the feet.
    pub fn collider(&self) -> Collider {
        Collider::compound(vec![(
            Position(self.centre),
            Rotation::from(self.rotation),
            self.collider.clone(),
        )])
    }

    /// A copy `shrink` times as thick, for asking whether the shape would
    /// fit somewhere without counting what it merely touches.
    pub fn slimmer(&self, shrink: f32) -> Collider {
        Collider::capsule(
            self.radius * shrink,
            (self.length - 2.0 * self.radius).max(0.0),
        )
    }
}

type GroundProbeData<'a> = (
    Entity,
    &'a Transform,
    &'a BodyShape,
    &'a mut CharacterState,
    &'a LinearVelocity,
);

type SlideData<'a> = (
    Entity,
    &'a BodyShape,
    &'a mut CharacterState,
    &'a mut Transform,
    &'a mut LinearVelocity,
);

pub fn query_filter(entity: Entity) -> SpatialQueryFilter {
    SpatialQueryFilter::from_mask(GameLayer::player_query_mask()).with_excluded_entities([entity])
}

pub(super) fn detect_ground(
    spatial: SpatialQuery,
    time: Res<Time>,
    movement: Res<Movement>,
    mut query: Query<GroundProbeData, With<Player>>,
) {
    let now = time.elapsed_secs();
    let max_slope = movement.max_slope.to_radians();
    for (entity, transform, shape, mut state, velocity) in &mut query {
        let hit = spatial.cast_shape(
            &shape.probe,
            (transform.translation + shape.centre).real(),
            shape.rotation,
            Dir3::NEG_Y,
            &ShapeCastConfig::from_max_distance(movement.ground_probe),
            &query_filter(entity),
        );
        // Moving up fast (just jumped) never counts as grounded.
        let rising = velocity.y > 0.5 && now - state.jumped_at < 0.3;
        let ground = hit
            .map(|hit| hit.normal1.normalize())
            .filter(|normal| normal.angle_between(Vec3::Y) <= max_slope && !rising);

        state.grounded = ground.is_some();
        state.ground_normal = ground.unwrap_or(Vec3::Y);
        if state.grounded {
            state.last_grounded_at = now;
        }
    }
}

pub(super) fn move_and_slide(
    move_and_slide: MoveAndSlide,
    spatial: SpatialQuery,
    time: Res<Time>,
    movement: Res<Movement>,
    mut query: Query<SlideData, With<Player>>,
) {
    let config = MoveAndSlideConfig::default();
    let max_slope = movement.max_slope.to_radians();
    for (entity, shape, mut state, mut transform, mut velocity) in &mut query {
        let filter = query_filter(entity);
        let collider = &shape.collider;
        let input_velocity = velocity.0;
        let mut contacts = std::mem::take(&mut state.contacts);
        contacts.clear();

        let MoveAndSlideOutput {
            position,
            projected_velocity,
        } = move_and_slide.move_and_slide(
            collider,
            (transform.translation + shape.centre).real(),
            shape.rotation,
            input_velocity,
            time.delta(),
            &config,
            &filter,
            |hit| {
                let normal = **hit.normal;
                contacts.push(Contact {
                    collider: hit.entity,
                    point: hit.point.f32(),
                    normal,
                    velocity: input_velocity,
                });
                // Walls and too-steep slopes must not be climbed by walking
                // into them: drop the upward part of the slide unless the
                // capsule was already moving up (jumping).
                let steep = normal.angle_between(Vec3::Y) > max_slope;
                if steep && input_velocity.y <= 0.0 {
                    let slide = *hit.velocity;
                    if slide.y > 0.0 {
                        *hit.velocity = slide.with_y(0.0);
                    }
                }
                MoveAndSlideHitResponse::Accept
            },
        );
        state.contacts = contacts;

        let mut translation = position.f32() - shape.centre;
        let mut new_velocity = projected_velocity;

        // Ground snapping: keep a walking capsule glued to the ground over
        // crests and down slopes instead of letting it fly off and fall back.
        if state.grounded
            && !state.jumping
            && let Some(hit) = spatial.cast_shape(
                collider,
                (translation + shape.centre).real(),
                shape.rotation,
                Dir3::NEG_Y,
                &ShapeCastConfig::from_max_distance(movement.step_height),
                &filter,
            )
        {
            let normal = hit.normal1.normalize();
            if normal.angle_between(Vec3::Y) <= max_slope {
                translation.y -= (hit.distance - config.skin_width).max(0.0);
                new_velocity.y = new_velocity.y.min(0.0);
            }
        }

        transform.translation = translation;
        velocity.0 = new_velocity;
    }
}

/// Transfers momentum from the capsule to dynamic bodies it walked into,
/// treating each contact as a perfectly inelastic collision between the
/// capsule (`push_mass`) and the body.
pub(super) fn push_dynamic_bodies(
    movement: Res<Movement>,
    characters: Query<&CharacterState, With<Player>>,
    colliders: Query<&ColliderOf>,
    mut bodies: Query<(&RigidBody, &ComputedMass, Forces)>,
) {
    let push_mass = movement.push_mass;
    for state in &characters {
        for contact in &state.contacts {
            let Ok(collider_of) = colliders.get(contact.collider) else {
                continue;
            };
            let Ok((body, mass, mut forces)) = bodies.get_mut(collider_of.body) else {
                continue;
            };
            if !body.is_dynamic() {
                continue;
            }
            // Only push along the horizontal component of the contact, so
            // standing on a body doesn't drive it into the ground.
            let push_dir = (-contact.normal).with_y(0.0).normalize_or_zero();
            let closing_speed = push_dir.dot(contact.velocity - forces.linear_velocity());
            if closing_speed <= 0.0 {
                continue;
            }
            let body_mass = mass.value();
            let reduced_mass = push_mass * body_mass / (push_mass + body_mass);
            forces.apply_linear_impulse_at_point(
                push_dir * closing_speed * reduced_mass,
                contact.point.real(),
            );
        }
    }
}
