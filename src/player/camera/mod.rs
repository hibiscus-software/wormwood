/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Camera rig: first-person view parented to the player, and a detached
//! free-fly camera toggled with F1.
//!
//! In first person the camera sits at the body's eye point: the point
//! between the eye joints, carried by the head. The head takes a share of
//! the view's pitch, nodding about the joint at the base of the neck (the
//! rest is the eyes turning), so looking down carries the eyes forward and
//! down as a real nod does: far enough to see one's feet past one's chest.

use std::f32::consts::FRAC_PI_2;

use bevy::{camera::visibility::RenderLayers, prelude::*};

use super::{BodyShape, Facing, Locomotion, Movement, Player};
use crate::{
    character::{debug::DrawHead, skeleton::BodyMeasurements},
    core::Settings,
    input::Actions,
    render::{MainCamera, OWN_HEAD_LAYER},
};

/// The near plane, metres: near enough that the body's own hands and
/// chest are not cut open when they come close to the eyes (it was 0.05
/// while there was no body).
pub(super) const NEAR_PLANE: f32 = 0.03;
/// How far from the eye point a free camera is clear of the head, metres.
const OWN_HEAD_CLEARANCE: f32 = 0.5;
/// The share of the view's pitch that the head makes; the eyes make the
/// rest.
const HEAD_PITCH_SHARE: f32 = 0.6;

/// Free-fly speed in m/s (multiplied while sprinting).
const FLY_SPEED: f32 = 12.0;
const FLY_SPRINT_MULTIPLIER: f32 = 6.0;
const PITCH_LIMIT: f32 = FRAC_PI_2 - 0.01;
/// Radians of view rotation per pixel of mouse motion at sensitivity 1.
const LOOK_RATE: f32 = 0.0025;

/// Marks the camera driven by this rig.
#[derive(Component, Debug)]
pub struct PlayerCamera;

/// Whether the camera follows the player or flies freely.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraMode {
    #[default]
    FirstPerson,
    FreeFly,
}

/// View orientation shared by both camera modes, so toggling keeps the view.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct PlayerLook {
    /// Radians around +Y; 0 looks down -Z.
    pub yaw: f32,
    /// Radians; positive looks up.
    pub pitch: f32,
}

impl PlayerLook {
    pub fn rotation(self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }
}

/// The eye point from the point under the feet, for a view direction and
/// the way the body faces. `lowered` is how tall the body holds itself, as
/// a share of its standing height.
pub fn eye_offset(
    measurements: &BodyMeasurements,
    look: PlayerLook,
    facing: Facing,
    lowered: f32,
) -> Vec3 {
    // In the body's own space (facing +Z) a nod forward turns about +X.
    let nod = Quat::from_rotation_x(-look.pitch * HEAD_PITCH_SHARE);
    let sunk = Vec3::Y * (measurements.eye.y * (lowered - 1.0));
    let pivot = measurements.neck_pivot + sunk;
    let eye = pivot + nod * (measurements.eye - measurements.neck_pivot);
    facing.rotation() * eye
}

/// How tall the body holds itself, as a share of its standing height: the
/// shape's own height over the body's.
fn lowered(shape: &BodyShape, movement: &Movement, measurements: &BodyMeasurements) -> f32 {
    let top = shape.centre.y
        + shape
            .radius
            .max(shape.rotation.mul_vec3(Vec3::Y).y * shape.length * 0.5);
    top / movement.capsule_height(measurements, 0.0)
}

/// The player's place, size, shape and facing.
type Seen<'a> = (
    &'a Transform,
    &'a BodyMeasurements,
    &'a BodyShape,
    &'a Facing,
);

/// What the camera draws in a mode: looking out of the body, everything
/// but the body's own head; flying free of it, the head as well.
pub(super) fn layers(mode: CameraMode) -> RenderLayers {
    match mode {
        CameraMode::FirstPerson => RenderLayers::layer(0),
        CameraMode::FreeFly => RenderLayers::layer(0).with(OWN_HEAD_LAYER),
    }
}

/// The player, as distinct from the camera.
type ThePlayer = (With<Player>, Without<PlayerCamera>);

/// Follows the camera mode, whoever changed it. A free camera starts at
/// the eyes, inside the head: the head stays out of sight until the
/// camera has left it.
pub(super) fn see_own_head(
    mode: Res<CameraMode>,
    look: Res<PlayerLook>,
    draw_head: Res<DrawHead>,
    movement: Res<Movement>,
    player: Single<Seen, ThePlayer>,
    camera: Single<(&Transform, &mut RenderLayers), With<PlayerCamera>>,
) {
    let (player, measurements, shape, facing) = *player;
    let (transform, mut drawn) = camera.into_inner();
    let lowered = lowered(shape, &movement, measurements);
    let eye = player.translation + eye_offset(measurements, *look, *facing, lowered);
    let inside = transform.translation.distance(eye) < OWN_HEAD_CLEARANCE;
    let wanted = match *mode {
        // The character panel asks for the head whatever the camera.
        _ if draw_head.0 => layers(CameraMode::FreeFly),
        CameraMode::FreeFly if inside => layers(CameraMode::FirstPerson),
        mode => layers(mode),
    };
    if *drawn != wanted {
        *drawn = wanted;
    }
}

/// Keeps the first-person camera at the eye point.
pub(super) fn place_eye(
    mode: Res<CameraMode>,
    look: Res<PlayerLook>,
    movement: Res<Movement>,
    fixed: Res<Time<Fixed>>,
    player: Single<(Seen, &Locomotion), ThePlayer>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    if *mode == CameraMode::FirstPerson {
        let ((_, measurements, shape, facing), locomotion) = *player;
        let lowered = lowered(shape, &movement, measurements);
        // A landing dips the view. Landings are timed on the fixed step;
        // the frame is some way past the last one.
        let now = fixed.elapsed_secs() + fixed.overstep().as_secs_f32();
        let dip = locomotion
            .landed
            .map_or(0.0, |landed| landed.dip(&movement.air, now - landed.at));
        camera.translation = eye_offset(measurements, *look, *facing, lowered) - Vec3::Y * dip;
    }
}

pub(super) fn toggle_free_fly(
    mut commands: Commands,
    actions: Res<Actions>,
    mut mode: ResMut<CameraMode>,
    player: Single<Entity, With<Player>>,
    camera: Single<(Entity, &GlobalTransform, &mut Transform), With<PlayerCamera>>,
) {
    if !actions.toggle_free_fly {
        return;
    }
    let (entity, global, mut transform) = camera.into_inner();
    *mode = match *mode {
        CameraMode::FirstPerson => {
            // Detach in place: keep the current world position.
            transform.translation = global.translation();
            commands.entity(entity).remove::<ChildOf>();
            CameraMode::FreeFly
        }
        CameraMode::FreeFly => {
            // `place_eye` puts it at the eye point this frame.
            commands.entity(entity).insert(ChildOf(*player));
            CameraMode::FirstPerson
        }
    };
    info!("camera mode: {:?}", *mode);
}

pub(super) fn mouse_look(
    actions: Res<Actions>,
    settings: Res<Settings>,
    mut look: ResMut<PlayerLook>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    let controls = &settings.controls;
    let mut delta = actions.look * (LOOK_RATE * controls.mouse_sensitivity);
    if controls.invert_y {
        delta.y = -delta.y;
    }
    look.yaw = (look.yaw - delta.x).rem_euclid(std::f32::consts::TAU);
    look.pitch = (look.pitch - delta.y).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    // The player body never rotates, so the local rotation is the view.
    camera.rotation = look.rotation();
}

pub(super) fn free_fly(
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    mode: Res<CameraMode>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    if *mode != CameraMode::FreeFly {
        return;
    }
    let vertical = actions.jump_held as i8 as f32 - actions.descend as i8 as f32;
    let local = Vec3::new(actions.movement.x, 0.0, -actions.movement.y);
    let direction = (camera.rotation * local + Vec3::Y * vertical).clamp_length_max(1.0);
    let speed = if actions.sprint {
        FLY_SPEED * FLY_SPRINT_MULTIPLIER
    } else {
        FLY_SPEED
    };
    camera.translation += direction * speed * time.delta_secs();
}

/// Follows the field-of-view setting.
pub(super) fn follow_fov(
    settings: Res<Settings>,
    mut cameras: Query<&mut Projection, With<MainCamera>>,
) {
    let fov = settings.video.fov_degrees.to_radians();
    for mut projection in &mut cameras {
        let stale = matches!(&*projection, Projection::Perspective(p) if p.fov != fov);
        if stale && let Projection::Perspective(perspective) = projection.as_mut() {
            perspective.fov = fov;
        }
    }
}
