/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Camera rig: first-person view parented to the player, a detached
//! free-fly camera toggled with Shift+F1, and, from a vehicle's seat, a
//! detached camera round the vehicle (`seat::orbit`).
//!
//! In first person the camera sits at the body's eye point (`eye`): the
//! steady place of the eyes at the height of the stance, out to the side
//! with a lean (with a share of the lean's roll), and carried by a look
//! up or down by no more than a few centimetres. The eye point is the
//! authority and the body is posed under it (`character::procedural`).

mod eye;
#[cfg(test)]
mod tests;

use std::f32::consts::FRAC_PI_2;

use bevy::{camera::visibility::RenderLayers, prelude::*};

use super::{Movement, Player, Posture};

use crate::{
    character::debug::{DrawHead, ReviewCamera, RifleReview},
    core::Settings,
    input::Actions,
    render::{FIRST_PERSON_LAYER, MainCamera, OWN_HEAD_LAYER},
};
pub use eye::Eye;
#[cfg(test)]
pub use eye::kick_turn;
pub(super) use eye::{find_eye, place_eye, posed_eyes, posed_point, steady_eye};

/// The near plane, metres: near enough that the body's own hands and
/// chest are not cut open when they come close to the eyes (it was 0.05
/// while there was no body).
pub(in crate::player) const NEAR_PLANE: f32 = 0.03;
/// How far from the eye point a free camera is clear of the head, metres.
const OWN_HEAD_CLEARANCE: f32 = 0.5;

/// Free-fly speed in m/s (multiplied while sprinting).
const FLY_SPEED: f32 = 12.0;
const FLY_SPRINT_MULTIPLIER: f32 = 6.0;
/// The free camera's; the body's are in `movement.ron` (`look`).
const PITCH_LIMIT: f32 = FRAC_PI_2 - 0.01;
/// Radians of view rotation per pixel of mouse motion at sensitivity 1.
pub(super) const LOOK_RATE: f32 = 0.0025;

/// Marks the camera driven by this rig.
#[derive(Component, Debug)]
pub struct PlayerCamera;

/// Whether the camera follows the player or flies freely.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraMode {
    #[default]
    FirstPerson,
    FreeFly,
    /// Round the vehicle the player sits in.
    ThirdPerson,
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

/// What the camera draws in a mode: looking out of the body, everything
/// but the body's own head, and what closes the openings the head
/// leaves; flying free of it, the head as well.
pub(super) fn layers(mode: CameraMode) -> RenderLayers {
    match mode {
        CameraMode::FirstPerson => RenderLayers::layer(0).with(FIRST_PERSON_LAYER),
        CameraMode::FreeFly | CameraMode::ThirdPerson => {
            RenderLayers::layer(0).with(OWN_HEAD_LAYER)
        }
    }
}

/// The player, as distinct from the camera.
type ThePlayer = (With<Player>, Without<PlayerCamera>);

/// Follows the camera mode, whoever changed it. A free camera starts at
/// the eyes, inside the head: the head stays out of sight until the
/// camera has left it.
pub(super) fn see_own_head(
    mode: Res<CameraMode>,
    draw_head: Res<DrawHead>,
    player: Single<(&Transform, &Eye), ThePlayer>,
    camera: Single<(&Transform, &mut RenderLayers), With<PlayerCamera>>,
) {
    let (player, eye) = *player;
    let (transform, mut drawn) = camera.into_inner();
    let eye = player.transform_point(eye.point);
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

/// Shift+F1 changes between the eyes and the free camera, and so does
/// the rifle review of the character panel, which is told which it is.
pub(super) fn toggle_free_fly(
    mut commands: Commands,
    actions: Res<Actions>,
    mut mode: ResMut<CameraMode>,
    mut look: ResMut<PlayerLook>,
    mut review: ResMut<RifleReview>,
    player: Single<Entity, With<Player>>,
    camera: Single<(Entity, &GlobalTransform, &mut Transform), With<PlayerCamera>>,
) {
    let seen = |mode: CameraMode| match mode {
        CameraMode::FirstPerson => ReviewCamera::FirstPerson,
        CameraMode::FreeFly | CameraMode::ThirdPerson => ReviewCamera::Free,
    };
    // The review asks for one of the two; round a vehicle the camera is
    // the seat's.
    let asked = if review.wanted.is_some() {
        review.wanted.take()
    } else {
        None
    }
    .filter(|wanted| *wanted != seen(*mode) && *mode != CameraMode::ThirdPerson);
    if !actions.toggle_free_fly && asked.is_none() {
        if review.camera != seen(*mode) {
            review.camera = seen(*mode);
        }
        return;
    }
    if asked == Some(ReviewCamera::FirstPerson) {
        // The rifle is held level: so is the view that looks along it.
        look.pitch = 0.0;
    }
    let (entity, global, mut transform) = camera.into_inner();
    *mode = match *mode {
        CameraMode::FirstPerson => {
            // Detach in place: keep the current world position.
            transform.translation = global.translation();
            commands.entity(entity).remove::<ChildOf>();
            CameraMode::FreeFly
        }
        // Already free of the body: it flies on from where it is.
        CameraMode::ThirdPerson => CameraMode::FreeFly,
        CameraMode::FreeFly => {
            // `place_eye` puts it at the eye point this frame.
            commands.entity(entity).insert(ChildOf(*player));
            CameraMode::FirstPerson
        }
    };
    if review.camera != seen(*mode) {
        review.camera = seen(*mode);
    }
    info!("camera mode: {:?}", *mode);
}

pub(super) fn mouse_look(
    actions: Res<Actions>,
    settings: Res<Settings>,
    (mode, movement): (Res<CameraMode>, Res<Movement>),
    posture: Single<&Posture, With<Player>>,
    mut look: ResMut<PlayerLook>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    let controls = &settings.controls;
    let mut delta = actions.look * (LOOK_RATE * controls.mouse_sensitivity);
    if controls.invert_y {
        delta.y = -delta.y;
    }
    look.yaw = (look.yaw - delta.x).rem_euclid(std::f32::consts::TAU);
    // Out of the body's eyes the view goes as far as the body can look:
    // less far lying down. The limit comes in with the posture, so going
    // prone brings the view inside it as the body goes down.
    let (lowest, highest) = match *mode {
        CameraMode::FirstPerson => movement.look.pitch(posture.lying()),
        CameraMode::FreeFly | CameraMode::ThirdPerson => (-PITCH_LIMIT, PITCH_LIMIT),
    };
    look.pitch = (look.pitch - delta.y).clamp(lowest, highest);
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

/// Follows the field-of-view setting, narrowed by what the player looks
/// through (`Eye::narrow`).
pub(super) fn follow_fov(
    settings: Res<Settings>,
    eye: Query<&Eye, With<Player>>,
    mut cameras: Query<&mut Projection, With<MainCamera>>,
) {
    let narrow = eye.iter().next().map_or(1.0, |eye| eye.narrow);
    let fov = settings.video.fov_degrees.to_radians() * narrow;
    for mut projection in &mut cameras {
        let stale = matches!(&*projection, Projection::Perspective(p) if p.fov != fov);
        if stale && let Projection::Perspective(perspective) = projection.as_mut() {
            perspective.fov = fov;
        }
    }
}
