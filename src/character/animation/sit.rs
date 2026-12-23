/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Fitting the sitting clip to a seat: a procedural layer over the clips.
//!
//! There is one sitting clip for every seat (the seated clips are handoff
//! V12's), and seats differ: a lever beside one knee, a floor nearer than
//! the clip's feet. Whoever seats a character sets its [`SitPose`]: how
//! far each leg is turned from the clip at the hip, the knee and the
//! ankle. After the clips are on the joints
//! ([`AnimationStages::Procedural`]) the legs are turned by that much.
//! Nothing is kept on the joints: the clips pose them afresh every frame,
//! and a frame on which they did not is left alone.
//!
//! [`AnimationStages::Procedural`]: super::AnimationStages::Procedural

use bevy::{ecs::change_detection::Tick, prelude::*};

use super::{
    AnimationRig,
    reach::{in_body, turn_joint},
};
use crate::character::skeleton::{Bone, CharacterSkeleton, Side};

/// How one leg is turned from the sitting clip, radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LegPose {
    /// The thigh lifted at the hip: the knee comes up.
    pub lift: f32,
    /// The thigh turned out at the hip: the knee goes away from the
    /// other leg (negative: towards it).
    pub out: f32,
    /// The knee bent further: the foot comes back and up.
    pub bend: f32,
    /// The foot lifted at the ankle: the toes come up.
    pub foot: f32,
}

impl LegPose {
    fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// How a seated character's legs are fitted to its seat, by the
/// character's owner.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct SitPose {
    /// How far the fit has gone: 0 not at all, 1 all of it.
    pub amount: f32,
    pub left: LegPose,
    pub right: LegPose,
}

/// When the last fit wrote the left thigh, to tell a pose the clips
/// applied this frame from the fit's own work of the frame before. (What
/// it left there would not do: a still clip writes the same pose again.)
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Sat(Option<Tick>);

/// Turns one leg. The body faces +Z with its left along +X: about -X a
/// thigh's knee comes up, and about +X a shin's foot goes back.
fn pose_leg(
    body: Entity,
    skeleton: &CharacterSkeleton,
    side: Side,
    leg: &LegPose,
    amount: f32,
    parents: &Query<&ChildOf>,
    joints: &mut Query<&mut Transform>,
) -> Option<()> {
    if leg.is_none() {
        return Some(());
    }
    let outward = match side {
        Side::Left => 1.0,
        Side::Right => -1.0,
    };
    let thigh = skeleton.get(Bone::Thigh(side))?;
    let calf = skeleton.get(Bone::Calf(side))?;
    let foot = skeleton.get(Bone::Foot(side))?;
    let hip_turn = Quat::from_rotation_y(outward * leg.out * amount)
        * Quat::from_rotation_x(-leg.lift * amount);
    turn_joint(thigh, hip_turn, body, parents, joints)?;
    // The knee's hinge is square to the thigh and the shin as they are
    // now: the body's left, but for a leg turned out.
    let hip = Vec3::from(in_body(thigh, body, parents, joints)?.translation);
    let knee = Vec3::from(in_body(calf, body, parents, joints)?.translation);
    let ankle = Vec3::from(in_body(foot, body, parents, joints)?.translation);
    let hinge = (knee - hip)
        .cross(ankle - knee)
        .try_normalize()
        .filter(|hinge| hinge.x.abs() > 0.5)
        .map_or(Vec3::X, |hinge| hinge * hinge.x.signum());
    turn_joint(
        calf,
        Quat::from_axis_angle(hinge, leg.bend * amount),
        body,
        parents,
        joints,
    )?;
    turn_joint(
        foot,
        Quat::from_axis_angle(hinge, -leg.foot * amount),
        body,
        parents,
        joints,
    )
}

type Sitting<'a> = (Entity, &'a CharacterSkeleton, &'a SitPose, &'a mut Sat);

pub(super) fn sit(
    mut rigs: Query<Sitting, With<AnimationRig>>,
    parents: Query<&ChildOf>,
    mut joints: Query<&mut Transform>,
) {
    for (body, skeleton, pose, mut sat) in &mut rigs {
        let amount = pose.amount.clamp(0.0, 1.0);
        if amount <= 0.0 || (pose.left.is_none() && pose.right.is_none()) {
            sat.0 = None;
            continue;
        }
        let Some(thigh) = skeleton.get(Bone::Thigh(Side::Left)) else {
            continue;
        };
        // Not posed since the last fit: leave it.
        if joints
            .get_mut(thigh)
            .is_ok_and(|joint| Some(joint.last_changed()) == sat.0)
        {
            continue;
        }
        for (side, leg) in [(Side::Left, &pose.left), (Side::Right, &pose.right)] {
            pose_leg(body, skeleton, side, leg, amount, &parents, &mut joints);
        }
        // A leg whose thigh is not turned is marked all the same.
        sat.0 = joints.get_mut(thigh).ok().map(|mut joint| {
            joint.set_changed();
            joint.last_changed()
        });
    }
}
