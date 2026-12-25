/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Breathing and the slow sway of a body standing still, laid over the
//! clips: the chest rises and falls and the shoulders with it, at a rate
//! and a depth whoever owns the character gives, and the chest drifts a
//! little from side to side.
//!
//! The neck takes back what the chest does, so the head stays as it
//! was, and the first-person view, which takes the head's own motion
//! only by its share (`video.head_motion`), is not moved beyond that:
//! what breathing does to the eyes is told apart from what the lean and
//! the look do ([`Posed::eye_sway`](super::Posed)).
//!
//! None of it is laid while a rifle take holds the upper body: the
//! takes breathe and sway themselves, in time with their sights.

use std::f32::consts::TAU;

use bevy::prelude::*;
use serde::Deserialize;

use crate::character::skeleton::{Bone, Joints, NECK_JOINTS, SPINE_JOINTS, Side};

/// How breathing is laid on the joints (`pose.breathing` in
/// `movement.ron`). Angles in degrees, at a depth of 1.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreathPose {
    /// How far the chest tips back breathing in, over its two highest
    /// joints.
    pub chest: f32,
    /// How far each shoulder lifts.
    pub shoulders: f32,
    /// How far the chest drifts to either side standing still, and how
    /// many times a second.
    pub sway: f32,
    pub sway_rate: f32,
}

impl BreathPose {
    pub fn check(&self) -> Result<(), String> {
        let angles = [self.chest, self.shoulders, self.sway];
        if angles.iter().any(|angle| !(0.0..=10.0).contains(angle)) || self.sway_rate < 0.0 {
            return Err("pose.breathing: angles of 0 to 10 degrees".to_owned());
        }
        Ok(())
    }
}

/// Where a character is in its breath and its sway, in turns: carried
/// from frame to frame so that a change of rate does not jump.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Breath {
    pub breath: f32,
    pub sway: f32,
}

impl Breath {
    /// Moves on by `dt` seconds at `rate` breaths a minute.
    pub fn advance(&mut self, tuning: &BreathPose, rate: f32, dt: f32) {
        self.breath = (self.breath + rate.max(0.0) / 60.0 * dt).fract();
        self.sway = (self.sway + tuning.sway_rate * dt).fract();
    }
}

/// Lays a moment of breathing on a pose: `depth` 0 to 1, and `amount`
/// (0 to 1) of all of it.
pub fn breathe(
    joints: &mut impl Joints,
    tuning: &BreathPose,
    at: Breath,
    depth: f32,
    amount: f32,
) -> Option<()> {
    let amount = amount.clamp(0.0, 1.0);
    if amount <= 0.0 {
        return Some(());
    }
    // In is quicker than out: the breath's curve leans forward a little.
    let turn = at.breath * TAU;
    let depth = depth.clamp(0.0, 1.0);
    let filled = (turn + 0.35 * turn.sin()).sin() * depth * amount;
    // Two slow waves that never quite line up; a body that does not
    // breathe does not sway.
    let waves = (at.sway * TAU).sin() * 0.65 + (at.sway * TAU * 2.7 + 1.3).sin() * 0.35;
    let drift = waves * amount * depth.min(0.5) * 2.0;

    // The chest tips back and drifts: in the character's own space, back
    // is about -X (it faces +Z) and to the side about +Z.
    let chest = Quat::from_rotation_z(tuning.sway.to_radians() * drift)
        * Quat::from_rotation_x(-tuning.chest.to_radians() * filled);
    let half = Quat::IDENTITY.slerp(chest, 0.5);
    joints.turn(Bone::Spine(SPINE_JOINTS - 1), half)?;
    joints.turn(Bone::Spine(SPINE_JOINTS), half)?;
    // The shoulders lift: the left one's tip goes up about +Z, the
    // right one's about -Z.
    let lift = tuning.shoulders.to_radians() * filled;
    joints.turn(Bone::Clavicle(Side::Left), Quat::from_rotation_z(lift))?;
    joints.turn(Bone::Clavicle(Side::Right), Quat::from_rotation_z(-lift))?;
    // The neck takes it back: the head is as it was.
    let back = Quat::IDENTITY.slerp(chest.inverse(), 1.0 / f32::from(NECK_JOINTS));
    for n in 1..=NECK_JOINTS {
        joints.turn(Bone::Neck(n), back)?;
    }
    Some(())
}
