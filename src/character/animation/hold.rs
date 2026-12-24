/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Holding something in both hands: a procedural layer over the clips
//! (handoff V6). Whoever owns a character sets its [`Hold`]: where each
//! hand goes, in the character's own space. After the clips are on the
//! joints each arm is turned until its hand is there, or as near as the
//! arm is long; the legs and the back keep the clip's pose. Nothing is
//! kept on the joints, as with the reach.

use bevy::prelude::*;

use super::{
    AnimationRig,
    reach::{in_body, turn_joint},
};
use crate::character::skeleton::{Bone, CharacterSkeleton, Side};

/// Turns of the two arm joints towards the place, one after the other.
const ARM_PASSES: usize = 4;

/// Something held in both hands, by the character's owner.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Hold {
    /// How far the arms have gone to it: 0 not at all, 1 the hands are
    /// there.
    pub amount: f32,
    /// Where the left and the right hand go, in the character's own
    /// space (it faces +Z, its left is +X).
    pub left: Vec3,
    pub right: Vec3,
}

/// What the last hold left on the upper arms, to tell a pose applied
/// this frame from the hold's own work of the frame before.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Held(Option<(Quat, Quat)>);

/// Puts one hand out to `target`, as far as the hold has gone.
fn arm(
    body: Entity,
    skeleton: &CharacterSkeleton,
    side: Side,
    target: Vec3,
    amount: f32,
    parents: &Query<&ChildOf>,
    joints: &mut Query<&mut Transform>,
) -> Option<Quat> {
    let upper = skeleton.get(Bone::UpperArm(side))?;
    let lower = skeleton.get(Bone::LowerArm(side))?;
    let hand = skeleton.get(Bone::Hand(side))?;
    let as_posed = (
        joints.get(upper).ok()?.rotation,
        joints.get(lower).ok()?.rotation,
    );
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
    let mut joint = joints.get_mut(lower).ok()?;
    joint.rotation = as_posed.1.slerp(joint.rotation, amount);
    let mut joint = joints.get_mut(upper).ok()?;
    joint.rotation = as_posed.0.slerp(joint.rotation, amount);
    Some(joint.rotation)
}

type Holding<'a> = (Entity, &'a CharacterSkeleton, &'a Hold, &'a mut Held);

pub(super) fn hold(
    mut rigs: Query<Holding, With<AnimationRig>>,
    parents: Query<&ChildOf>,
    mut joints: Query<&mut Transform>,
) {
    for (body, skeleton, hold, mut held) in &mut rigs {
        if hold.amount <= 0.0 {
            held.0 = None;
            continue;
        }
        let Some(upper) = skeleton.get(Bone::UpperArm(Side::Left)) else {
            continue;
        };
        // Not posed since the last hold: leave it.
        if joints
            .get(upper)
            .is_ok_and(|joint| held.0.is_some_and(|(left, _)| joint.rotation == left))
        {
            continue;
        }
        let amount = hold.amount.clamp(0.0, 1.0);
        let left = arm(
            body,
            skeleton,
            Side::Left,
            hold.left,
            amount,
            &parents,
            &mut joints,
        );
        let right = arm(
            body,
            skeleton,
            Side::Right,
            hold.right,
            amount,
            &parents,
            &mut joints,
        );
        held.0 = left.zip(right);
    }
}
