/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where the first-person camera is: the body's eye point, steadied.
//!
//! The eye has a steady place for every stance and posture, worked out
//! from where the eyes are in the still poses of the clip set (standing,
//! the full crouch, prone) and from nothing that moves: between standing
//! and the crouch by the stance, between upright and prone by how far the
//! change has gone. The head nods about the base of the neck with the
//! view's pitch, as in stage 10.
//!
//! The eye point is the authority (handoff 12a): it is that steady place,
//! plus how far a lean carried the head to the side, plus how far the
//! look carried it, and of the look no more than a reach
//! (`pose.aim.eye` in `movement.ron`: 0.06 m over the ground, 0.04 m up
//! or down), in every stance, armed or not. The body is posed under it;
//! what the posed head moves beyond the reach stays in the body, whose
//! own head the first-person view does not draw. See
//! [`Posed::first_person_eye`].
//!
//! On top of that the camera takes a share of how far the animated head
//! is from its steady place this frame (the `head_motion` setting): at 0
//! the view is perfectly steady, at 1 it is the head's own. A landing
//! dips it (`movement.ron`). Rotation is the mouse's alone.
//!
//! With a rifle at the eye the base is a choice (`sight.base` in
//! `movement.ron`, handoff W3). `StanceEye`: the eye stays where the
//! stance has it, moved by no more than 30 mm from data as the aim
//! comes up (handoff W3a), and the rifle is brought to it. `TakeEye`: the steady place
//! goes to where the take being played has the eye with the view level,
//! on the sight line behind the rear sight, and the view takes the
//! take's sway (`character::animation::rifle`), both by the aim blend.
//! Either way a look carries it no further than the same reach, and the
//! camera is never moved to keep the sights on it: the rifle is placed
//! from the camera (`weapon::aim`).
//!
//! The eye is found after the frame's pose is on the joints and the
//! feet are placed ([`find_eye`], in `AnimationStages::Ik`), so that a
//! rifle can be placed from it before the hands are solved; the camera
//! is put there after everything ([`place_eye`], in
//! `AnimationStages::Camera`), so it is never a frame behind the body.
//! See `docs/decisions/0038-update-order.md`.

use bevy::{ecs::query::QueryFilter, prelude::*};

use super::{CameraMode, PlayerCamera, PlayerLook};
use crate::{
    character::{
        animation::{ClipSet, rifle::RifleLayer},
        ik::Footing,
        procedural::{Posed, UpperBody},
        skeleton::{BodyMeasurements, Bone, CharacterSkeleton, Side},
    },
    core::Settings,
    player::{
        Facing, Lie, Locomotion, Movement, Player, Posture, Stance, body::PlayerBody, body_rotation,
    },
    weapon::{Corrections, aim::AimBlend},
};

/// How long the steady eye takes to follow the stance, seconds: the
/// stance moves on the fixed step, the view every frame.
const SETTLE_S: f32 = 0.045;

/// The player's eye point.
#[derive(Component, Clone, Copy, Debug)]
pub struct Eye {
    /// Where the camera is in first person, from the point under the
    /// feet.
    pub point: Vec3,
    /// How the first-person view is turned.
    pub turn: Quat,
    /// The share of the field of view setting the view has (a weapon's
    /// sights narrow it, `player::weapon`).
    pub narrow: f32,
    /// The camera's own kick from a shot (`player::weapon::recoil`):
    /// radians up, and rolled to the right. The view is turned by it
    /// and nothing else is: not the rifle, not the look.
    pub kick: Vec2,
    /// The steady eye in the body's own space, as it has settled.
    steady: Option<Vec3>,
}

impl Default for Eye {
    fn default() -> Self {
        Self {
            point: Vec3::ZERO,
            turn: Quat::IDENTITY,
            narrow: 1.0,
            kick: Vec2::ZERO,
            steady: None,
        }
    }
}

/// The steady eye of a body at a stance and posture, in the body's own
/// space (+Y up, facing +Z, feet at the origin).
pub fn steady_eye(
    set: &ClipSet,
    measurements: &BodyMeasurements,
    stance: f32,
    posture: Posture,
) -> Vec3 {
    set.still_eye(measurements.eye.y, stance, posture.lying())
}

/// Where a joint of the posed body is, from the point under the player's
/// feet: down the joints from it to the body.
pub(in crate::player) fn posed_point<F: QueryFilter>(
    skeleton: &CharacterSkeleton,
    bone: Bone,
    body: Entity,
    parents: &Query<&ChildOf>,
    transforms: &Query<&Transform, F>,
) -> Option<Vec3> {
    let mut at = skeleton.get(bone)?;
    let mut point = Vec3::ZERO;
    loop {
        point = transforms.get(at).ok()?.transform_point(point);
        if at == body {
            break;
        }
        at = parents.get(at).ok()?.parent();
    }
    Some(point)
}

/// The point between the eyes of the posed body, from the point under the
/// player's feet.
pub(in crate::player) fn posed_eyes<F: QueryFilter>(
    skeleton: &CharacterSkeleton,
    body: Entity,
    parents: &Query<&ChildOf>,
    transforms: &Query<&Transform, F>,
) -> Option<Vec3> {
    let mut eyes = Vec3::ZERO;
    for side in [Side::Left, Side::Right] {
        eyes += posed_point(skeleton, Bone::Eye(side), body, parents, transforms)?;
    }
    Some(eyes * 0.5)
}

type Body<'a> = (
    Entity,
    &'a Posed,
    &'a UpperBody,
    Option<&'a RifleLayer>,
    Option<&'a Footing>,
);

type Looking<'a> = (
    &'a BodyMeasurements,
    &'a Stance,
    &'a Posture,
    &'a Facing,
    &'a Lie,
    &'a Locomotion,
    Option<&'a AimBlend>,
    &'a mut Eye,
);

/// Finds the eye point and how the first-person view is turned.
pub(in crate::player) fn find_eye(
    (time, fixed): (Res<Time>, Res<Time<Fixed>>),
    look: Res<PlayerLook>,
    (settings, movement, set): (Res<Settings>, Res<Movement>, Res<ClipSet>),
    player: Single<Looking, With<Player>>,
    body: Single<Body, With<PlayerBody>>,
    transforms: Query<&Transform, Without<PlayerCamera>>,
    corrections: Option<Res<Corrections>>,
) {
    let (measurements, stance, posture, facing, lie, locomotion, aim, mut eye) =
        player.into_inner();
    let (body, posed, upper, rifle, footing) = *body;

    let wanted = steady_eye(&set, measurements, stance.height, *posture);
    let follow = 1.0 - (-time.delta_secs() / SETTLE_S).exp();
    let steady = eye.steady.map_or(wanted, |now| now.lerp(wanted, follow));
    eye.steady = Some(steady);

    let turned = body_rotation(*facing, *posture, *lie);
    let placed = transforms.get(body).ok();

    // The eye in the body's own space: steady, out to the side with a
    // lean, down the sights where the take has it, and carried by the
    // look no further than its reach.
    let sighted = rifle.filter(|rifle| rifle.sighted > 0.0);
    let down_sights = sighted.map_or(0.0, |rifle| rifle.sighted.min(1.0));
    let hips = footing.map_or(0.0, Footing::ground);
    let own = posed.first_person_eye(steady, &movement.pose.aim.eye, down_sights, hips);
    let mut point = turned * steady;
    if let Some(placed) = placed {
        point += placed.rotation * (own - steady) + placed.translation * down_sights;
    }

    // A share of the head's own motion: how far the eyes are, as the
    // clips left them and the pose was settled, from where the steady
    // eye has them (both with the head level: the lean and the look are
    // not the clips'). Not down the sights, where the take has the eye.
    let share = settings.video.head_motion.clamp(0.0, 1.0) * (1.0 - down_sights);
    if share > 0.0
        && let Some(animated) = posed.animated_eye
        && let Some(placed) = placed
    {
        point += (placed.transform_point(animated + posed.settled) - turned * steady) * share;
        // Breathing is the head's own motion too.
        point += placed.rotation * posed.eye_sway * share;
    }

    // A landing dips the view. Landings are timed on the fixed step; the
    // frame is some way past the last one.
    let now = fixed.elapsed_secs() + fixed.overstep().as_secs_f32();
    if let Some(landed) = locomotion.landed {
        point.y -= landed.dip(&movement.air, now - landed.at) * (1.0 - down_sights);
    }

    // `mouse_look` set the view to the look; this is the look still,
    // whether or not it ran this frame.
    // The view rolls a share of the lean with the head. The camera
    // looks down -Z: about that, a roll to the right is below zero.
    let rolled = look.rotation() * Quat::from_rotation_z(-upper.lean * movement.lean.view_roll);
    let turn = sighted.map_or(rolled, |rifle| {
        rolled * Quat::IDENTITY.slerp(rifle.sway, rifle.sighted.min(1.0))
    });

    // With a weapon at the eye and the eye the stance's, the aiming eye
    // is a little way from the point between the eyes: the view goes
    // there as the aim comes up, in its own frame. Not lying down.
    if let Some(aim) = aim {
        let share = aim.blend() * (1.0 - posture.lying());
        if share > 0.0 && corrections.is_none_or(|on| on.view_offset) {
            point += turn * movement.sight.offset(stance.height) * share;
        }
    }

    eye.point = point;
    eye.turn = turn;
}

/// How a kick (radians up, and rolled to the right) turns the camera,
/// which looks down its own -Z.
pub fn kick_turn(kick: Vec2) -> Quat {
    Quat::from_rotation_x(kick.x) * Quat::from_rotation_z(-kick.y)
}

/// In first person, keeps the camera at the eye.
pub(in crate::player) fn place_eye(
    mode: Res<CameraMode>,
    eye: Single<&Eye, With<Player>>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    if *mode == CameraMode::FirstPerson {
        camera.translation = eye.point;
        camera.rotation = eye.turn * kick_turn(eye.kick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The steady eye goes down evenly with the stance, and down to the
    /// ground prone, for both bodies.
    #[test]
    fn the_eye_follows_the_stance() {
        let set = ClipSet::from_repository();
        for body in [BodyMeasurements::TEST_MALE, BodyMeasurements::TEST_FEMALE] {
            let standing = steady_eye(&set, &body, 0.0, Posture::Upright);
            let crouched = steady_eye(&set, &body, 1.0, Posture::Upright);
            let prone = steady_eye(&set, &body, 0.0, Posture::Prone);
            // Standing still, the eyes are near where they rest.
            assert!((standing.y - body.eye.y).abs() < 0.08, "{standing}");
            assert!(crouched.y < standing.y * 0.6 && crouched.y > standing.y * 0.4);
            assert!(prone.y < 0.3 && prone.y > 0.1, "{prone}");
            let steps: Vec<f32> = (0..=6)
                .map(|step| steady_eye(&set, &body, step as f32 / 6.0, Posture::Upright).y)
                .collect();
            for pair in steps.windows(2) {
                let step = pair[0] - pair[1];
                assert!((step - (standing.y - crouched.y) / 6.0).abs() < 1e-4);
            }
            // Half way down to prone is between the two.
            let half = steady_eye(
                &set,
                &body,
                0.0,
                Posture::ToProne {
                    progress: 0.5,
                    from_crouch: false,
                },
            );
            assert!(half.y < standing.y && half.y > prone.y);
        }
    }
}
