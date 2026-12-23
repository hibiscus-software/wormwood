/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Reaching for something: a procedural layer over the clips.
//!
//! Whoever owns a character sets its [`Reach`]: how far the reach has
//! gone, how much the back bends for it and where the thing is. After the
//! clips are on the joints ([`AnimationStages::Procedural`]) the spine is
//! bent forward by that much and the right arm is turned until the hand is
//! on the thing, or as near as the arm is long. Nothing is kept on the
//! joints: the clips pose them afresh every frame, and a frame on which
//! they did not is left alone.
//!
//! [`AnimationStages::Procedural`]: super::AnimationStages::Procedural

use bevy::{math::Affine3A, prelude::*};

use super::AnimationRig;
use crate::character::skeleton::{Bone, CharacterSkeleton, SPINE_JOINTS, Side};

/// The hand that reaches.
pub const REACHING_HAND: Side = Side::Right;
/// Turns of the two arm joints towards the thing, one after the other.
const ARM_PASSES: usize = 4;

/// A reach for something, by the character's owner.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    /// How far the reach has gone: 0 not at all, 1 the hand is there.
    pub amount: f32,
    /// How far the back is bent forward at the full reach, radians.
    pub bend: f32,
    /// What is reached for, in the world.
    pub target: Vec3,
}

/// What the last reach left on the upper arm, to tell a pose applied this
/// frame from the reach's own work of the frame before.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Reached(Option<Quat>);

/// Where a joint is in its character's own space: every transform from
/// the joint up to, and not including, the character's.
pub(super) fn in_body(
    joint: Entity,
    body: Entity,
    parents: &Query<&ChildOf>,
    joints: &Query<&mut Transform>,
) -> Option<Affine3A> {
    let mut at = joint;
    let mut placed = Affine3A::IDENTITY;
    while at != body {
        placed = joints.get(at).ok()?.compute_affine() * placed;
        at = parents.get(at).ok()?.parent();
    }
    Some(placed)
}

/// Turns a joint by `turn`, a rotation in the character's own space,
/// about the joint itself.
pub(super) fn turn_joint(
    joint: Entity,
    turn: Quat,
    body: Entity,
    parents: &Query<&ChildOf>,
    joints: &mut Query<&mut Transform>,
) -> Option<()> {
    let parent = parents.get(joint).ok()?.parent();
    let (_, frame, _) = in_body(parent, body, parents, joints)?.to_scale_rotation_translation();
    let mut local = joints.get_mut(joint).ok()?;
    local.rotation = (frame.inverse() * turn * frame * local.rotation).normalize();
    Some(())
}

/// Bends the back and puts the hand out, as far as the reach has gone.
fn pose(
    body: Entity,
    skeleton: &CharacterSkeleton,
    reach: &Reach,
    target: Vec3,
    parents: &Query<&ChildOf>,
    joints: &mut Query<&mut Transform>,
) -> Option<Quat> {
    let amount = reach.amount.clamp(0.0, 1.0);
    // The body faces +Z: about +X the back goes forward.
    let each = Quat::from_rotation_x(reach.bend * amount / f32::from(SPINE_JOINTS));
    for n in 1..=SPINE_JOINTS {
        turn_joint(skeleton.get(Bone::Spine(n))?, each, body, parents, joints)?;
    }

    let upper = skeleton.get(Bone::UpperArm(REACHING_HAND))?;
    let lower = skeleton.get(Bone::LowerArm(REACHING_HAND))?;
    let hand = skeleton.get(Bone::Hand(REACHING_HAND))?;
    let as_posed = (
        joints.get(upper).ok()?.rotation,
        joints.get(lower).ok()?.rotation,
    );
    // Each joint in turn swings the hand onto the line from itself to the
    // thing; a few passes and the hand is there, or the arm is straight.
    for _ in 0..ARM_PASSES {
        for joint in [upper, lower] {
            let pivot = in_body(joint, body, parents, joints)?.translation;
            let held = in_body(hand, body, parents, joints)?.translation;
            let (Some(from), Some(to)) = (
                Vec3::from(held - pivot).try_normalize(),
                (target - Vec3::from(pivot)).try_normalize(),
            ) else {
                continue;
            };
            turn_joint(
                joint,
                Quat::from_rotation_arc(from, to),
                body,
                parents,
                joints,
            )?;
        }
    }
    // Only as far as the reach has gone.
    let mut joint = joints.get_mut(lower).ok()?;
    joint.rotation = as_posed.1.slerp(joint.rotation, amount);
    let mut joint = joints.get_mut(upper).ok()?;
    joint.rotation = as_posed.0.slerp(joint.rotation, amount);
    Some(joint.rotation)
}

type Reaching<'a> = (
    Entity,
    &'a CharacterSkeleton,
    &'a GlobalTransform,
    &'a Reach,
    &'a mut Reached,
);

pub(super) fn reach(
    mut rigs: Query<Reaching, With<AnimationRig>>,
    parents: Query<&ChildOf>,
    mut joints: Query<&mut Transform>,
) {
    for (body, skeleton, placed, reach, mut reached) in &mut rigs {
        if reach.amount <= 0.0 {
            reached.0 = None;
            continue;
        }
        let Some(upper) = skeleton.get(Bone::UpperArm(REACHING_HAND)) else {
            continue;
        };
        // Not posed since the last reach: leave it.
        if joints
            .get(upper)
            .is_ok_and(|joint| Some(joint.rotation) == reached.0)
        {
            continue;
        }
        let target = placed.affine().inverse().transform_point3(reach.target);
        reached.0 = pose(body, skeleton, reach, target, &parents, &mut joints);
    }
}
