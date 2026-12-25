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
//! The roll alone carries the head a different way on each body and in
//! each posture: far standing, where the head is high over the hips, and
//! hardly at all in a crouch, where the back is bent forward and a roll
//! about the way the body faces turns it more than it tips it. What the
//! lean looked for room for is one distance, though, and the camera is at
//! the head. So the hips make up the difference: a little the other way
//! where the roll overshoots, as a standing body's do to stay over its
//! feet, and with the lean where it falls short, as a crouched body's
//! weight goes onto that leg. The feet are put back where they were by
//! the foot placement (`character::ik`).

use bevy::prelude::*;
use serde::Deserialize;

use super::eyes;
use crate::character::skeleton::{Bone, Joints, NECK_JOINTS, SPINE_JOINTS};

/// How a lean is laid on the joints (`pose.lean` in `movement.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeanPose {
    /// The share of the roll each spine joint takes, from the lowest up.
    /// They come to 1: the chest has the whole roll.
    pub spine: [f32; SPINE_JOINTS as usize],
    /// The share of the roll the neck takes back.
    pub neck: f32,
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
        if !(0.0..=1.0).contains(&self.neck) || self.hips_back < 0.0 || self.hips_out < 0.0 {
            return Err("pose.lean.neck is a share and the hips' reaches are lengths".to_owned());
        }
        Ok(())
    }
}

/// Rolls the upper body by `roll` radians, to the character's right for
/// a roll above zero, so that the eyes go `reach` metres to that side.
/// `hips`: how much of the hips' part is made, 0 to 1 (none lying down
/// or off the ground: there the eyes go as far as the roll takes them).
/// `head`: how much of the neck's own share is made, 0 to 1 (none while
/// the head is held to something, a rifle's sights).
pub fn lean(
    joints: &mut impl Joints,
    tuning: &LeanPose,
    roll: f32,
    reach: f32,
    hips: f32,
    head: f32,
) -> Option<()> {
    if roll == 0.0 {
        return Some(());
    }
    let before = eyes(joints)?;
    // The body faces +Z with its left along +X: about +Z its top goes to
    // its right.
    for (n, share) in (1..=SPINE_JOINTS).zip(tuning.spine) {
        joints.turn(Bone::Spine(n), Quat::from_rotation_z(roll * share))?;
    }
    let back = -roll * tuning.neck * head.clamp(0.0, 1.0) / f32::from(NECK_JOINTS);
    for n in 1..=NECK_JOINTS {
        joints.turn(Bone::Neck(n), Quat::from_rotation_z(back))?;
    }
    // The character's right is -X.
    let side = -roll.signum();
    let rolled = (eyes(joints)?.x - before.x) * side;
    let short = (reach.abs() - rolled).clamp(-tuning.hips_back, tuning.hips_out);
    joints.shift(Bone::Pelvis, Vec3::X * side * short * hips.clamp(0.0, 1.0))
}
