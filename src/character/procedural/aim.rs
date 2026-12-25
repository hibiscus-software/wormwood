/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The upper body follows where the character looks. The look, up or
//! down and to a side of the way the body faces, is shared out over the
//! spine, the neck and the head: each joint is turned so that, with the
//! ones under it, it has made its share so far, and the head has made
//! all of it, so the head looks exactly where the character does.
//!
//! While the head and arms are held to something by a take, a rifle and
//! its sights, the chest makes the whole look and everything above it
//! goes with the chest as one piece: what the take lined up stays lined
//! up, and points where the character looks. The spine then has its own
//! shares, most of them high, so the bend is under the shoulders.
//!
//! A back bent to a look swings the head a long way: half a metre
//! behind the feet, looking well up along a rifle. A body does not do
//! that and stay standing; its hips go the other way, forward under a
//! back that leans back, and its weight stays over its feet. So the hips
//! take back a share of how far the look carried the eyes over the
//! ground, as far as they reach, and the feet are put back where they
//! were by the foot placement (`character::ik`).

use bevy::prelude::*;
use serde::Deserialize;

use super::eyes;
use crate::character::skeleton::{Bone, Joints, NECK_JOINTS, SPINE_JOINTS};

/// How one turn of the look is shared out, from the lowest joint up. The
/// shares come to 1.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shares {
    pub spine: [f32; SPINE_JOINTS as usize],
    /// The neck's, over its joints evenly.
    pub neck: f32,
    pub head: f32,
}

impl Shares {
    fn whole(&self) -> f32 {
        self.spine.iter().sum::<f32>() + self.neck + self.head
    }

    fn check(&self, name: &str) -> Result<(), String> {
        let low = self.spine.iter().any(|share| *share < 0.0) || self.neck < 0.0 || self.head < 0.0;
        if low || (self.whole() - 1.0).abs() > 1e-3 {
            return Err(format!(
                "pose.aim.{name} must be shares that come to 1, not {}",
                self.whole()
            ));
        }
        Ok(())
    }

    /// How much of the turn is made up to and including each of the
    /// joints of [`CHAIN`], with `held` (0 to 1) of the head and arms
    /// held to the chest, where the spine makes all of it by the shares
    /// `alone`.
    fn so_far(&self, alone: &[f32; SPINE_JOINTS as usize], held: f32) -> [f32; CHAIN.len()] {
        let mut made = [0.0; CHAIN.len()];
        let mut sum = 0.0;
        let mut sum_alone = 0.0;
        for (at, bone) in CHAIN.iter().enumerate() {
            sum += match bone {
                Bone::Spine(n) => self.spine[usize::from(*n) - 1],
                Bone::Neck(_) => self.neck / f32::from(NECK_JOINTS),
                _ => self.head,
            };
            // Held, the spine makes all of it and what is above the
            // chest adds nothing.
            sum_alone = match bone {
                Bone::Spine(n) => sum_alone + alone[usize::from(*n) - 1],
                _ => 1.0,
            };
            made[at] = sum + (sum_alone - sum) * held;
        }
        made
    }
}

/// How far a look may carry the first-person eye from where the stance
/// and the lean have it, metres (`pose.aim.eye` in `movement.ron`). The
/// eye is the authority: what the posed head moves beyond this stays in
/// the body, and the view does not go with it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EyeReach {
    /// Over the ground, in any direction.
    pub aside: f32,
    /// Up or down.
    pub up: f32,
}

impl EyeReach {
    /// A shift of the eyes, in the character's own space, held inside
    /// the reach.
    pub fn cap(&self, shift: Vec3) -> Vec3 {
        let flat = Vec2::new(shift.x, shift.z).clamp_length_max(self.aside);
        Vec3::new(flat.x, shift.y.clamp(-self.up, self.up), flat.y)
    }
}

/// The joints that make the look, from the lowest up.
const CHAIN: [Bone; 8] = [
    Bone::Spine(1),
    Bone::Spine(2),
    Bone::Spine(3),
    Bone::Spine(4),
    Bone::Spine(5),
    Bone::Neck(1),
    Bone::Neck(2),
    Bone::Head,
];

/// How the look is laid on the joints (`pose.aim` in `movement.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AimPose {
    /// Looking up and down.
    pub pitch: Shares,
    /// Looking to a side of the way the body faces.
    pub yaw: Shares,
    /// The spine's shares of either while the head and arms are held to
    /// the chest. They come to 1.
    pub held: [f32; SPINE_JOINTS as usize],
    /// The share of how far a look carries the eyes over the ground
    /// that the hips take back, and the furthest they go for it, metres.
    pub balance: f32,
    pub balance_reach: f32,
    /// How far the look may carry the first-person eye.
    pub eye: EyeReach,
}

impl AimPose {
    pub fn check(&self) -> Result<(), String> {
        self.pitch.check("pitch")?;
        self.yaw.check("yaw")?;
        let whole: f32 = self.held.iter().sum();
        if (whole - 1.0).abs() > 1e-3 || self.held.iter().any(|share| *share < 0.0) {
            return Err(format!("pose.aim.held must come to 1, not {whole}"));
        }
        if !(0.0..=1.0).contains(&self.balance) || self.balance_reach < 0.0 {
            return Err("pose.aim.balance is a share and its reach a length".to_owned());
        }
        if self.eye.aside < 0.0 || self.eye.up < 0.0 {
            return Err("pose.aim.eye is two lengths".to_owned());
        }
        Ok(())
    }
}

/// The turn of a look in the character's own space, where it faces +Z
/// with its left along +X: `yaw` to its left, then `pitch` up.
pub fn look(pitch: f32, yaw: f32) -> Quat {
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch)
}

/// Turns the upper body to a look: `pitch` radians up and `yaw` radians
/// to the left of the way the body faces. `held`: how much of the head
/// and arms a take holds to the chest, 0 to 1. `hips`: how much of the
/// hips' part is made, 0 to 1 (none lying down).
pub fn aim(
    joints: &mut impl Joints,
    tuning: &AimPose,
    (pitch, yaw): (f32, f32),
    held: f32,
    hips: f32,
) -> Option<()> {
    if pitch == 0.0 && yaw == 0.0 {
        return Some(());
    }
    let held = held.clamp(0.0, 1.0);
    let before = eyes(joints)?;
    let pitched = tuning.pitch.so_far(&tuning.held, held);
    let yawed = tuning.yaw.so_far(&tuning.held, held);
    let mut below = Quat::IDENTITY;
    for (at, bone) in CHAIN.into_iter().enumerate() {
        // What this joint and those under it have made of the look; the
        // joint makes what the ones under it have not.
        let made = look(pitch * pitched[at], yaw * yawed[at]);
        joints.turn(bone, made * below.inverse())?;
        below = made;
    }
    let mut carried = eyes(joints)? - before;
    carried.y = 0.0;
    let back = (-carried * tuning.balance).clamp_length_max(tuning.balance_reach);
    joints.shift(Bone::Pelvis, back * hips.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_makes_the_whole_look_and_held_the_chest_does() {
        let shares = Shares {
            spine: [0.04, 0.06, 0.08, 0.10, 0.12],
            neck: 0.2,
            head: 0.4,
        };
        shares.check("pitch").unwrap();
        let alone = [0.1, 0.1, 0.2, 0.3, 0.3];
        let free = shares.so_far(&alone, 0.0);
        assert!((free[0] - 0.04).abs() < 1e-6 && (free[4] - 0.4).abs() < 1e-6);
        assert!((free[6] - 0.6).abs() < 1e-6 && (free[7] - 1.0).abs() < 1e-6);
        let held = shares.so_far(&alone, 1.0);
        assert!((held[0] - 0.1).abs() < 1e-6);
        assert!(held[4..].iter().all(|made| (made - 1.0).abs() < 1e-6));
        // Never backwards.
        for made in [free, held, shares.so_far(&alone, 0.5)] {
            assert!(made.windows(2).all(|pair| pair[1] >= pair[0] - 1e-6));
        }
        // The eye's reach is a disc over the ground and a span up and
        // down; inside it nothing is changed.
        let reach = EyeReach {
            aside: 0.06,
            up: 0.04,
        };
        let capped = reach.cap(Vec3::new(0.3, -0.5, 0.4));
        assert!((capped.xz().length() - 0.06).abs() < 1e-6 && capped.y == -0.04);
        assert!((capped.x / capped.z - 0.75).abs() < 1e-5);
        let small = Vec3::new(0.01, 0.02, -0.03);
        assert_eq!(reach.cap(small), small);
        // Up is up and left is left.
        assert!((look(0.5, 0.0) * Vec3::Z).y > 0.4);
        assert!((look(0.0, 0.5) * Vec3::Z).x > 0.4);
    }
}
