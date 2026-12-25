/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The lean: the upper body rolls to one side about the way the body
//! faces. The roll is shared out up the spine, most of it low, so the
//! body bends at the waist and not at one joint; the neck takes some of
//! it back, so the head is held more upright than the chest.
//!
//! What the lean looked for room for is one distance, and the camera is
//! at the head, so the head is to go exactly that far on every body and
//! in every posture. The roll alone does not do that: it carries the
//! head further on a tall body than on a short one, and hardly at all in
//! a crouch, where the back is bent forward and a roll about the way the
//! body faces turns it more than it tips it.
//!
//! Standing, the rule is the same for every body (handoff 12a): the hips
//! go against the lean, as a standing body's do to stay over its feet,
//! by a share of the head's reach for each metre of leg, and the roll is
//! made as large as it takes for the head to reach all the same. On the
//! body the lean was set on that is the roll as given; a shorter body
//! rolls a little more. In a crouch the roll is as given and the hips
//! make up the difference, with the lean, as a crouched body's weight
//! goes onto that leg; between the two it is between. The feet are put
//! back where they were by the foot placement (`character::ik`).

use bevy::prelude::*;
use serde::Deserialize;

use super::eyes;
use crate::character::skeleton::{Bone, Joints, NECK_JOINTS, SPINE_JOINTS, Side};

/// The furthest the roll is changed from the one given, as a share of
/// it, to carry the head its reach over hips that go against the lean.
const MOST_MORE: f32 = 0.3;

/// How a lean is laid on the joints (`pose.lean` in `movement.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeanPose {
    /// The share of the roll each spine joint takes, from the lowest up.
    /// They come to 1: the chest has the whole roll.
    pub spine: [f32; SPINE_JOINTS as usize],
    /// The share of the roll the neck takes back.
    pub neck: f32,
    /// Standing, the hips go against the lean by this share of how far
    /// the head goes, for each metre of leg.
    pub counter: f32,
    /// The furthest the hips go against the lean, metres.
    pub hips_back: f32,
    /// The furthest the hips go with the lean, metres.
    pub hips_out: f32,
}

impl LeanPose {
    pub fn check(&self) -> Result<(), String> {
        let whole: f32 = self.spine.iter().sum();
        if (whole - 1.0).abs() > 1e-3 || self.spine.iter().any(|share| *share < 0.0) {
            return Err(format!("pose.lean.spine must come to 1, not {whole}"));
        }
        if !(0.0..=1.0).contains(&self.neck)
            || !(0.0..=1.0).contains(&self.counter)
            || self.hips_back < 0.0
            || self.hips_out < 0.0
        {
            return Err(
                "pose.lean: neck and counter are shares and the hips' reaches are lengths"
                    .to_owned(),
            );
        }
        Ok(())
    }
}

/// Rolls the spine by `roll` radians about the way the body faces, by
/// its shares, and the neck back by its own.
fn roll_by(joints: &mut impl Joints, tuning: &LeanPose, roll: f32, head: f32) -> Option<()> {
    // The body faces +Z with its left along +X: about +Z its top goes to
    // its right.
    for (n, share) in (1..=SPINE_JOINTS).zip(tuning.spine) {
        joints.turn(Bone::Spine(n), Quat::from_rotation_z(roll * share))?;
    }
    let back = -roll * tuning.neck * head.clamp(0.0, 1.0) / f32::from(NECK_JOINTS);
    for n in 1..=NECK_JOINTS {
        joints.turn(Bone::Neck(n), Quat::from_rotation_z(back))?;
    }
    Some(())
}

/// How long the legs of a pose are, hip to ankle along the bones: the
/// longer of the two, metres.
fn leg_length(joints: &impl Joints) -> Option<f32> {
    let mut longest = 0.0_f32;
    for side in Side::BOTH {
        let hip = joints.position(Bone::Thigh(side))?;
        let knee = joints.position(Bone::Calf(side))?;
        let ankle = joints.position(Bone::Foot(side))?;
        longest = longest.max(hip.distance(knee) + knee.distance(ankle));
    }
    Some(longest)
}

/// Rolls the upper body by `roll` radians, to the character's right for
/// a roll above zero, so that the eyes go `reach` metres to that side.
/// `hips`: how much of the hips' part is made, 0 to 1 (none lying down
/// or off the ground: there the eyes go as far as the roll takes them).
/// `head`: how much of the neck's own share is made, 0 to 1 (none while
/// the head is held to something, a rifle's sights). `crouch`: how far
/// down the body is to the full crouch, 0 to 1.
pub fn lean(
    joints: &mut impl Joints,
    tuning: &LeanPose,
    roll: f32,
    reach: f32,
    (hips, crouch): (f32, f32),
    head: f32,
) -> Option<()> {
    if roll == 0.0 {
        return Some(());
    }
    let hips = hips.clamp(0.0, 1.0);
    let before = eyes(joints)?;
    roll_by(joints, tuning, roll, head)?;
    // The character's right is -X.
    let side = -roll.signum();
    let mut rolled = (eyes(joints)?.x - before.x) * side;
    // Standing, the hips go against the lean and the roll carries the
    // head as much further as that: more of it, or less, as it takes.
    let standing = hips * (1.0 - crouch.clamp(0.0, 1.0));
    if standing > 0.0 && rolled > 1e-3 {
        let counter = tuning.counter * leg_length(joints)? * reach.abs();
        let wanted = rolled + (reach.abs() + counter - rolled) * standing;
        let more = (wanted / rolled - 1.0).clamp(-MOST_MORE, MOST_MORE);
        roll_by(joints, tuning, roll * more, head)?;
        rolled = (eyes(joints)?.x - before.x) * side;
    }
    let short = (reach.abs() - rolled).clamp(-tuning.hips_back, tuning.hips_out);
    joints.shift(Bone::Pelvis, Vec3::X * side * short * hips)
}
