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
//! On top of that the camera takes a share of how far the animated head
//! is from its steady place this frame (the `head_motion` setting): at 0
//! the view is perfectly steady, at 1 it is the head's own. A landing
//! dips it (`movement.ron`). Rotation is the mouse's alone.
//!
//! Down the sights of a rifle the eye is not steadied: it is where the
//! take being played has it, on the sight line behind the rear sight,
//! carried by the head as it is posed, and the view takes the take's
//! sway (`character::animation::rifle`). The body's rifle points the way
//! the body faces, level: looking up or down leaves the sights, until
//! the spine follows the aim (handoff 12).
//!
//! This runs after the frame's pose is on the joints
//! ([`AnimationStages::Camera`]), and reads the head from the joints'
//! own transforms, so the camera is never a frame behind the body. See
//! `docs/decisions/0011-update-order.md`.

use bevy::{ecs::query::QueryFilter, prelude::*};

use super::{CameraMode, HEAD_PITCH_SHARE, PlayerCamera, PlayerLook};
use crate::{
    character::{
        animation::{ClipSet, rifle::RifleLayer},
        skeleton::{BodyMeasurements, Bone, CharacterSkeleton, Side},
    },
    core::Settings,
    player::{
        Facing, Lie, Locomotion, Movement, Player, Posture, Stance, body::PlayerBody,
        body_rotation, stance::ease,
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
    let lying = match posture {
        Posture::Prone => 1.0,
        Posture::ToProne { progress, .. } => ease(progress),
        Posture::FromProne { progress, .. } => 1.0 - ease(progress),
        Posture::Upright | Posture::Airborne => 0.0,
    };
    upright.lerp(set.eyes.prone_idle, lying) * scale
}

/// The eye as the head nods: the head turns about the base of the neck by
/// its share of the view's pitch.
fn nodded(steady: Vec3, measurements: &BodyMeasurements, pitch: f32) -> Vec3 {
    // In the body's own space (facing +Z) a nod forward turns about +X.
    let nod = Quat::from_rotation_x(-pitch * HEAD_PITCH_SHARE);
    let from_pivot = measurements.eye - measurements.neck_pivot;
    steady - from_pivot + nod * from_pivot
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
    posed_place(skeleton, bone, Vec3::ZERO, body, parents, transforms)
}

/// Where a point in the space of a joint of the posed body is, from the
/// point under the player's feet.
fn posed_place<F: QueryFilter>(
    skeleton: &CharacterSkeleton,
    bone: Bone,
    local: Vec3,
    body: Entity,
    parents: &Query<&ChildOf>,
    transforms: &Query<&Transform, F>,
) -> Option<Vec3> {
    let mut at = skeleton.get(bone)?;
    let mut point = local;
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
    body: Single<(Entity, &CharacterSkeleton, Option<&RifleLayer>), With<PlayerBody>>,
    parents: Query<&ChildOf>,
    transforms: Query<&Transform, Without<PlayerCamera>>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    let (measurements, stance, posture, facing, lie, locomotion, mut eye) = player.into_inner();
    let (body, skeleton, rifle) = *body;

    let wanted = steady_eye(&set, measurements, stance.height, *posture);
    let follow = 1.0 - (-time.delta_secs() / SETTLE_S).exp();
    let steady = eye.steady.map_or(wanted, |now| now.lerp(wanted, follow));
    eye.steady = Some(steady);

    let turned = body_rotation(*facing, *posture, *lie);
    let mut point = turned * nodded(steady, measurements, look.pitch);

    // A share of the head's own motion: how far the posed eyes are from
    // where the steady eye has them (both with the head level).
    let share = settings.video.head_motion.clamp(0.0, 1.0);
    if share > 0.0
        && let Some(posed) = posed_eyes(skeleton, body, &parents, &transforms)
    {
        point += (posed - turned * steady) * share;
    }

    // A landing dips the view. Landings are timed on the fixed step; the
    // frame is some way past the last one.
    let now = fixed.elapsed_secs() + fixed.overstep().as_secs_f32();
    if let Some(landed) = locomotion.landed {
        point.y -= landed.dip(&movement.air, now - landed.at);
    }

    // Down the sights the eye is where the take has it, behind the rear
    // sight, and the view sways as the take does.
    let sighted = rifle.filter(|rifle| rifle.sighted > 0.0);
    if let Some(rifle) = sighted
        && let Some(behind_sight) =
            posed_place(skeleton, Bone::Head, rifle.eye, body, &parents, &transforms)
    {
        point = point.lerp(behind_sight, rifle.sighted.min(1.0));
    }

    eye.point = point;
    if *mode == CameraMode::FirstPerson {
        camera.translation = point;
        // `mouse_look` set the view to the look; this is the look still,
        // whether or not it ran this frame.
        camera.rotation = sighted.map_or(look.rotation(), |rifle| {
            look.rotation() * Quat::IDENTITY.slerp(rifle.sway, rifle.sighted.min(1.0))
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
            // A level head is where the steady eye is.
            assert!(nodded(standing, &body, 0.0).distance(standing) < 1e-6);
            // Looking down carries the eyes forward and down.
            let down = nodded(standing, &body, -1.0);
            assert!(down.z > standing.z && down.y < standing.y);
        }
    }
}
