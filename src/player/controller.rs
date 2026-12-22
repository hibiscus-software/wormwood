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
//! 1. probe for ground under the capsule,
//! 2. turn input into velocity (walk, sprint, jump, gravity),
//! 3. move-and-slide, then snap down onto the ground when walking,
//! 4. push dynamic bodies the capsule ran into.
//!
//! While grounded, velocity follows the ground plane and gravity is not
//! integrated, so the capsule neither slides on walkable slopes nor hops off
//! downhill slopes and crests. See `docs/decisions/0003-character-controller.md`.

use avian3d::{math::*, prelude::*};
use bevy::{ecs::schedule::ScheduleConfigs, ecs::system::ScheduleSystem, prelude::*};

use super::{
    CameraMode, Movement, Player, PlayerLook,
    stance::{Posture, STANDING, Stance},
};
use crate::{character::skeleton::BodyMeasurements, input::Actions, physics::GameLayer};

/// Movement tuning.
#[derive(Component, Clone, Debug)]
pub struct CharacterMotor {
    pub walk_speed: f32,
    pub sprint_speed: f32,
    /// Horizontal acceleration on the ground, m/s².
    pub ground_acceleration: f32,
    /// Horizontal acceleration in the air, m/s².
    pub air_acceleration: f32,
    /// Apex height of a standing jump, metres.
    pub jump_height: f32,
    /// Steepest walkable slope, radians.
    pub max_slope: f32,
    /// How far below the capsule the ground is still detected, metres.
    pub ground_probe_distance: f32,
    /// How far the capsule is pulled down to stay on the ground, metres.
    pub snap_distance: f32,
    /// Grace period after leaving an edge during which a jump still works.
    pub coyote_time: f32,
    /// How long a jump press is remembered before landing.
    pub jump_buffer: f32,
    pub terminal_velocity: f32,
    /// Mass used when pushing dynamic bodies, kg.
    pub push_mass: f32,
}

impl CharacterMotor {
    /// The motor of every body: it stays on the ground over drops up to
    /// the height of the step.
    pub fn new(movement: &Movement) -> Self {
        Self {
            walk_speed: 4.5,
            sprint_speed: 8.0,
            ground_acceleration: 45.0,
            air_acceleration: 8.0,
            jump_height: 1.1,
            max_slope: 50f32.to_radians(),
            ground_probe_distance: 0.15,
            snap_distance: movement.step_height,
            coyote_time: 0.12,
            jump_buffer: 0.15,
            terminal_velocity: 55.0,
            push_mass: 80.0,
        }
    }
}

/// Runtime state of the controller.
#[derive(Component, Debug)]
pub struct CharacterState {
    pub grounded: bool,
    /// Normal of the ground under the capsule (up when airborne).
    pub ground_normal: Vec3,
    /// Fixed-time seconds when the capsule was last grounded.
    last_grounded_at: f32,
    /// Fixed-time seconds of the last jump.
    jumped_at: f32,
    /// Set for the tick in which a jump started; disables ground snapping.
    jumping: bool,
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

pub fn systems() -> ScheduleConfigs<ScheduleSystem> {
    (
        detect_ground,
        apply_input,
        move_and_slide,
        push_dynamic_bodies,
    )
        .chain()
}

type GroundProbeData<'a> = (
    Entity,
    &'a Transform,
    &'a BodyShape,
    &'a CharacterMotor,
    &'a mut CharacterState,
    &'a LinearVelocity,
);

type InputData<'a> = (
    &'a CharacterMotor,
    &'a mut CharacterState,
    &'a mut LinearVelocity,
    &'a mut Stance,
    &'a Posture,
);

type SlideData<'a> = (
    Entity,
    &'a BodyShape,
    &'a CharacterMotor,
    &'a mut CharacterState,
    &'a mut Transform,
    &'a mut LinearVelocity,
);

pub fn query_filter(entity: Entity) -> SpatialQueryFilter {
    SpatialQueryFilter::from_mask(GameLayer::player_query_mask()).with_excluded_entities([entity])
}

fn detect_ground(
    spatial: SpatialQuery,
    time: Res<Time>,
    mut query: Query<GroundProbeData, With<Player>>,
) {
    let now = time.elapsed_secs();
    for (entity, transform, shape, motor, mut state, velocity) in &mut query {
        let hit = spatial.cast_shape(
            &shape.probe,
            (transform.translation + shape.centre).real(),
            shape.rotation,
            Dir3::NEG_Y,
            &ShapeCastConfig::from_max_distance(motor.ground_probe_distance),
            &query_filter(entity),
        );
        // Moving up fast (just jumped) never counts as grounded.
        let rising = velocity.y > 0.5 && now - state.jumped_at < 0.3;
        let ground = hit
            .map(|hit| hit.normal1.normalize())
            .filter(|normal| normal.angle_between(Vec3::Y) <= motor.max_slope && !rising);

        state.grounded = ground.is_some();
        state.ground_normal = ground.unwrap_or(Vec3::Y);
        if state.grounded {
            state.last_grounded_at = now;
        }
    }
}

fn apply_input(
    time: Res<Time>,
    virtual_time: Res<Time<Virtual>>,
    gravity: Res<Gravity>,
    mode: Res<CameraMode>,
    look: Res<PlayerLook>,
    mut actions: ResMut<Actions>,
    mut query: Query<InputData, With<Player>>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let in_control = *mode == CameraMode::FirstPerson;
    let input = if in_control {
        actions.movement
    } else {
        Vec2::ZERO
    };
    // Seconds since the last unused jump press.
    let jump_age = actions
        .jump_pressed_at
        .map(|at| (virtual_time.elapsed_secs_f64() - at) as f32);

    for (motor, mut state, mut velocity, mut stance, posture) in &mut query {
        state.jumping = false;
        let mut jump_requested =
            in_control && jump_age.is_some_and(|age| age <= motor.jump_buffer + dt);
        // Only a standing body jumps. The key stands a crouched one up and
        // raises a prone one to the crouch.
        if jump_requested {
            let standing = stance.wanted <= 0.0 && stance.height < STANDING;
            match *posture {
                Posture::Upright | Posture::Airborne if standing => {}
                Posture::Upright | Posture::Airborne => {
                    stance.wanted = 0.0;
                    jump_requested = false;
                }
                Posture::Prone => {
                    stance.prone = false;
                    stance.wanted = stance.crouch;
                    jump_requested = false;
                }
                Posture::ToProne { .. } | Posture::FromProne { .. } => jump_requested = false,
            }
            if !jump_requested {
                actions.jump_pressed_at = None;
            }
        }

        let wish = Quat::from_rotation_y(look.yaw) * Vec3::new(input.x, 0.0, -input.y);
        let speed = if posture.changing() {
            // Lying down and getting up are done on the spot.
            0.0
        } else if actions.sprint {
            motor.sprint_speed
        } else {
            motor.walk_speed
        };
        let acceleration = if state.grounded {
            motor.ground_acceleration
        } else {
            motor.air_acceleration
        };
        let horizontal =
            Vec3::new(velocity.x, 0.0, velocity.z).move_towards(wish * speed, acceleration * dt);

        let can_jump = state.grounded || now - state.last_grounded_at <= motor.coyote_time;
        if jump_requested && can_jump && now - state.jumped_at > 0.25 {
            let jump_speed = (2.0 * gravity.0.length() * motor.jump_height).sqrt();
            velocity.0 = horizontal + Vec3::Y * jump_speed;
            state.jumped_at = now;
            state.jumping = true;
            state.grounded = false;
            actions.jump_pressed_at = None;
        } else if jump_age.is_some_and(|age| age > motor.jump_buffer + dt) {
            // Too old to buffer any longer.
            actions.jump_pressed_at = None;
        }

        if state.jumping {
            continue;
        }
        if state.grounded {
            // Follow the ground plane, keeping horizontal speed.
            let normal = state.ground_normal;
            let along = horizontal - normal * horizontal.dot(normal);
            velocity.0 = along.normalize_or_zero() * horizontal.length();
        } else {
            let vertical = (velocity.y + gravity.0.y * dt).max(-motor.terminal_velocity);
            velocity.0 = horizontal + Vec3::Y * vertical;
        }
    }
}

fn move_and_slide(
    move_and_slide: MoveAndSlide,
    spatial: SpatialQuery,
    time: Res<Time>,
    mut query: Query<SlideData, With<Player>>,
) {
    let config = MoveAndSlideConfig::default();
    for (entity, shape, motor, mut state, mut transform, mut velocity) in &mut query {
        let filter = query_filter(entity);
        let collider = &shape.collider;
        let input_velocity = velocity.0;
        let max_slope = motor.max_slope;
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
                &ShapeCastConfig::from_max_distance(motor.snap_distance),
                &filter,
            )
        {
            let normal = hit.normal1.normalize();
            if normal.angle_between(Vec3::Y) <= motor.max_slope {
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
fn push_dynamic_bodies(
    characters: Query<(&CharacterMotor, &CharacterState), With<Player>>,
    colliders: Query<&ColliderOf>,
    mut bodies: Query<(&RigidBody, &ComputedMass, Forces)>,
) {
    for (motor, state) in &characters {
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
            let reduced_mass = motor.push_mass * body_mass / (motor.push_mass + body_mass);
            forces.apply_linear_impulse_at_point(
                push_dir * closing_speed * reduced_mass,
                contact.point.real(),
            );
        }
    }
}
