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
//! own head the first-person view does not draw. See [`first_person_eye`].
//!
//! On top of that the camera takes a share of how far the animated head
//! is from its steady place this frame (the `head_motion` setting): at 0
//! the view is perfectly steady, at 1 it is the head's own. A landing
//! dips it (`movement.ron`). Rotation is the mouse's alone.
//!
//! Down the sights of a rifle the steady place is where the take being
//! played has the eye with the view level, on the sight line behind the
//! rear sight, and the view takes the take's sway
//! (`character::animation::rifle`). A look carries it no further than
//! the same reach: the camera is not moved to keep the sights on it
//! (the weapons series places the rifle from the camera).
//!
//! This runs after the frame's pose is on the joints
//! ([`AnimationStages::Camera`]), and reads the head from the joints'
//! own transforms, so the camera is never a frame behind the body. See
//! `docs/decisions/0038-update-order.md`.

use bevy::{ecs::query::QueryFilter, prelude::*};

use super::{CameraMode, PlayerCamera, PlayerLook};
use crate::{
    character::{
        animation::{ClipSet, rifle::RifleLayer},
        procedural::{EyeReach, Posed, UpperBody},
        skeleton::{BodyMeasurements, Bone, CharacterSkeleton, Side},
    },
    core::Settings,
    player::{
        Facing, Lie, Locomotion, Movement, Player, Posture, Stance, body::PlayerBody, body_rotation,
    },
};

/// How long the steady eye takes to follow the stance, seconds: the
/// stance moves on the fixed step, the view every frame.
const SETTLE_S: f32 = 0.045;

/// The player's eye point.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Eye {
    /// Where the camera is in first person, from the point under the
    /// feet.
    pub point: Vec3,
    /// The steady eye in the body's own space, as it has settled.
    steady: Option<Vec3>,
}

/// The steady eye of a body at a stance and posture, in the body's own
/// space (+Y up, facing +Z, feet at the origin).
pub fn steady_eye(
    set: &ClipSet,
    measurements: &BodyMeasurements,
    stance: f32,
    posture: Posture,
) -> Vec3 {
    // The clips' body is not this one: its eyes are scaled to this one's.
    let scale = measurements.eye.y / set.reference.eye.y;
    let upright = set
        .eyes
        .idle
        .lerp(set.eyes.crouch_idle, stance.clamp(0.0, 1.0));
    upright.lerp(set.eyes.prone_idle, posture.lying()) * scale
}

/// The first-person eye of a body, in the body's own space: its steady
/// place, by the share `sighted` of the view where a take down the
/// sights has it, with the lean in full and no more of the look than
/// `reach`.
pub fn first_person_eye(steady: Vec3, posed: &Posed, reach: &EyeReach, sighted: f32) -> Vec3 {
    let mut point = steady + posed.lean_shift;
    if let Some(sight) = posed.sight {
        point = point.lerp(sight, sighted.clamp(0.0, 1.0));
    }
    point + reach.cap(posed.aim_shift)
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

type Body<'a> = (Entity, &'a Posed, &'a UpperBody, Option<&'a RifleLayer>);

type Looking<'a> = (
    &'a BodyMeasurements,
    &'a Stance,
    &'a Posture,
    &'a Facing,
    &'a Lie,
    &'a Locomotion,
    &'a mut Eye,
);

/// Finds the eye point and, in first person, keeps the camera there.
#[allow(clippy::too_many_arguments)]
pub(in crate::player) fn place_eye(
    (time, fixed): (Res<Time>, Res<Time<Fixed>>),
    (mode, look): (Res<CameraMode>, Res<PlayerLook>),
    (settings, movement, set): (Res<Settings>, Res<Movement>, Res<ClipSet>),
    player: Single<Looking, With<Player>>,
    body: Single<Body, With<PlayerBody>>,
    transforms: Query<&Transform, Without<PlayerCamera>>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    let (measurements, stance, posture, facing, lie, locomotion, mut eye) = player.into_inner();
    let (body, posed, upper, rifle) = *body;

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
    let own = first_person_eye(steady, posed, &movement.pose.aim.eye, down_sights);
    let mut point = turned * steady;
    if let Some(placed) = placed {
        point += placed.rotation * (own - steady) + placed.translation * down_sights;
    }

    // A share of the head's own motion: how far the eyes are, as the
    // clips left them, from where the steady eye has them (both with
    // the head level: the lean and the look are not the clips'). Not
    // down the sights, where the take has the eye.
    let share = settings.video.head_motion.clamp(0.0, 1.0) * (1.0 - down_sights);
    if share > 0.0
        && let Some(animated) = posed.animated_eye
        && let Some(placed) = placed
    {
        point += (placed.transform_point(animated) - turned * steady) * share;
        // Breathing is the head's own motion too.
        point += placed.rotation * posed.eye_sway * share;
    }

    // A landing dips the view. Landings are timed on the fixed step; the
    // frame is some way past the last one.
    let now = fixed.elapsed_secs() + fixed.overstep().as_secs_f32();
    if let Some(landed) = locomotion.landed {
        point.y -= landed.dip(&movement.air, now - landed.at) * (1.0 - down_sights);
    }

    eye.point = point;
    if *mode == CameraMode::FirstPerson {
        camera.translation = point;
        // `mouse_look` set the view to the look; this is the look still,
        // whether or not it ran this frame.
        // The view rolls a share of the lean with the head. The camera
        // looks down -Z: about that, a roll to the right is below zero.
        let rolled = look.rotation() * Quat::from_rotation_z(-upper.lean * movement.lean.view_roll);
        camera.rotation = sighted.map_or(rolled, |rifle| {
            rolled * Quat::IDENTITY.slerp(rifle.sway, rifle.sighted.min(1.0))
        });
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
