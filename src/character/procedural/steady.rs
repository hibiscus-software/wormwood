/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The body under the eye (handoff 12a). The first-person eye is the
//! authority: it is where the stance has it, out to the side with a
//! lean, and a look carries it no further than a few centimetres
//! ([`EyeReach`](super::EyeReach)). The body is posed to that, not the
//! eye to the body, in two parts:
//!
//! - **Settling.** Whoever owns a character says where its eyes are to be
//!   with the view level ([`UpperBody::eye`](super::UpperBody)). The
//!   clips do not always have them there: a rifle take stands upright
//!   over crouched legs, with its head well behind and above the crouch's
//!   own. How far the eyes are off is followed slowly, so that the bob
//!   of a walk is left in the body, and taken out of the pose. Down the
//!   sights of a rifle the eye is where the take has it and nothing is
//!   settled.
//! - **The look.** What a look carries the eye beyond its reach is taken
//!   back at once.
//!
//! Either is made by the back first and the hips after: the spine bends
//! forward or back, as a body crouching with a rifle does, while the
//! neck and, where they are held to the chest, the arms turn the other
//! way by as much, so the head and what is in the hands go on pointing
//! where they did; then the hips go the rest of the way, to the side,
//! forward and back as far as they reach, down as far as they go and up
//! as far as the legs let them (the foot placement brings them down
//! again where the legs do not reach). The feet are put back where they
//! were by the foot placement (`character::ik`). What is still left
//! stays in the body: in first person its head is not drawn.
//!
//! The back is bent about the line through the shoulders, not about the
//! line across the body: a chest that is turned to a rifle leans over
//! its leading shoulder. Both arms then turn back about that same line,
//! each at its own shoulder, and so stay one piece with what they hold:
//! no hand leaves its grip and nothing has to be solved.
//!
//! Lying down none of it is done: there is no standing on feet to shift
//! over.

use bevy::prelude::*;
use serde::Deserialize;

use super::{Hold, view_eye};
use crate::character::skeleton::{Bone, Joints, SPINE_JOINTS, Side};

/// How the body is brought under the eye (`pose.aim.steady` in
/// `movement.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Steady {
    /// The share of how far the clips have the eyes from where their
    /// owner has them that is taken out of the pose: 0 leaves the clips'
    /// pose alone.
    pub settle: f32,
    /// How long the settling takes to follow, seconds.
    pub settle_time: f32,
    /// The furthest the back is bent for it, forward or back, degrees.
    pub bend: f32,
    /// The furthest the hips go over the ground, up and down for it,
    /// metres.
    pub reach: f32,
    pub lift: f32,
    pub drop: f32,
}

impl Steady {
    pub fn check(&self) -> Result<(), String> {
        let lengths = [
            self.settle_time,
            self.bend,
            self.reach,
            self.lift,
            self.drop,
        ];
        if !(0.0..=1.0).contains(&self.settle)
            || lengths.iter().any(|length| *length < 0.0)
            || self.bend > 80.0
        {
            return Err(
                "pose.aim.steady: a share, a time, a bend of 0 to 80 degrees, lengths".to_owned(),
            );
        }
        Ok(())
    }

    /// How far the eyes are to be moved to settle them, having been
    /// moved `now`: toward `wanted`, `dt` seconds on. Without a `dt`
    /// they are there at once.
    pub fn settled(&self, now: Vec3, wanted: Vec3, dt: Option<f32>) -> Vec3 {
        let wanted = wanted * self.settle;
        match dt {
            Some(dt) if self.settle_time > 0.0 => {
                now.lerp(wanted, 1.0 - (-dt / self.settle_time).exp())
            }
            _ => wanted,
        }
    }
}

/// Bends the back by `angle` radians about `line`, shared evenly up the
/// spine, and turns the neck back by as much.
fn bend(joints: &mut impl Joints, line: Vec3, angle: f32) -> Option<()> {
    let each = Quat::from_axis_angle(line, angle / f32::from(SPINE_JOINTS));
    for n in 1..=SPINE_JOINTS {
        joints.turn(Bone::Spine(n), each)?;
    }
    joints.turn(Bone::Neck(1), Quat::from_axis_angle(line, -angle))
}

/// Moves the eye the view goes by `by`, in the character's own space, by
/// posing the body under it: the back first, then the hips. `upright`:
/// how much of it is made, 0 to 1 (none lying down).
pub fn steady(
    joints: &mut impl Joints,
    tuning: &Steady,
    hold: &Hold,
    by: Vec3,
    upright: f32,
) -> Option<()> {
    let upright = upright.clamp(0.0, 1.0);
    if upright <= 0.0 || by.length_squared() < 1e-10 {
        return Some(());
    }
    let goal = view_eye(joints, hold)? + by * upright;

    // The back: forward and back is what bending it does best. It
    // bends about the line through the shoulders, from the right one to
    // the left: about that its top goes forward. A bend swings the eye
    // about the middle of the spine; a few steps find the angle, since
    // the swing is an arc.
    let [left, right] = Side::BOTH.map(|side| joints.position(Bone::UpperArm(side)));
    let line = (left? - right?).normalize_or(Vec3::X);
    let limit = tuning.bend.to_radians();
    let mut bent = 0.0_f32;
    for _ in 0..4 {
        let now = view_eye(joints, hold)?;
        let low = joints.position(Bone::Spine(1))?;
        let high = joints.position(Bone::Spine(SPINE_JOINTS))?;
        // How far forward a radian of it carries the eye; next to
        // nothing where the chest is turned right round to the side.
        let forward = line.cross(now - (low + high) * 0.5).z;
        if forward < 0.1 {
            break;
        }
        let step = ((goal.z - now.z) / forward).clamp(-limit - bent, limit - bent);
        if step.abs() < 1e-4 {
            break;
        }
        bend(joints, line, step)?;
        bent += step;
    }
    // Held to the chest, the arms turn back by as much as the back was
    // bent, each at its own shoulder and about the same line: what is
    // in the hands goes on pointing where it did, and both hands stay
    // on it.
    let held = hold.held.clamp(0.0, 1.0);
    if held > 0.0 && bent != 0.0 {
        let back = Quat::from_axis_angle(line, -bent * held);
        for side in Side::BOTH {
            joints.turn(Bone::UpperArm(side), back)?;
        }
    }

    // The hips make the rest.
    let left = goal - view_eye(joints, hold)?;
    let flat = Vec2::new(left.x, left.z).clamp_length_max(tuning.reach);
    let rise = left.y.clamp(-tuning.drop, tuning.lift);
    joints.shift(Bone::Pelvis, Vec3::new(flat.x, rise, flat.y))
}
