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
//! How a look up or down is shared depends on how the body holds itself
//! (handoff 12a): standing, at the full crouch and prone each have their
//! own shares, and the body is between them by its stance. A back bent
//! to a look swings the head a long way, and the first-person eye does
//! not go with it ([`EyeReach`]), so most of a look up or down is the
//! neck's and the head's, and the lower spine makes little of it.
//!
//! While the head and arms are held to something by a take, a rifle and
//! its sights, the spine makes the whole turn to a side, and of a look
//! up or down its share for the stance; the neck and head make the rest
//! of that, and the arms are turned by as much as the chest left undone,
//! so the rifle points where the character looks ([`turn_arms`]). It is
//! then no longer in line with the eye of itself: the arms turn about
//! the shoulders and the head about the neck. How far it is off is
//! measured in `weapon::measure`; the weapons series places a sighted
//! rifle from the camera.
//!
//! What the look still carries the head over the ground, the hips take
//! back a share of, as a body does to stay standing, and the feet are
//! put back where they were by the foot placement (`character::ik`).
//! What is left beyond the eye's reach is taken out of the body by
//! [`steady`](super::steady).

use bevy::prelude::*;
use serde::Deserialize;

use super::{eyes, steady::Steady};
use crate::character::{
    ik::hands::place_hand,
    skeleton::{Bone, Joints, NECK_JOINTS, SPINE_JOINTS, Side},
};

/// The spine's shares of something, from the lowest joint up.
pub type Spine = [f32; SPINE_JOINTS as usize];

fn blend(from: f32, to: f32, by: f32) -> f32 {
    from + (to - from) * by.clamp(0.0, 1.0)
}

fn blend_spine(from: &Spine, to: &Spine, by: f32) -> Spine {
    std::array::from_fn(|at| blend(from[at], to[at], by))
}

/// How one turn of the look is shared out, from the lowest joint up. The
/// shares come to 1.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shares {
    pub spine: Spine,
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

    fn between(&self, other: &Self, by: f32) -> Self {
        Self {
            spine: blend_spine(&self.spine, &other.spine, by),
            neck: blend(self.neck, other.neck, by),
            head: blend(self.head, other.head, by),
        }
    }

    /// How much of the turn is made up to and including each of the
    /// joints of [`CHAIN`], with `held` (0 to 1) of the head and arms
    /// held to the chest. There the spine makes the shares `alone`, and
    /// of what those leave the neck makes the share `neck` and the head
    /// the rest.
    fn so_far(&self, (alone, neck): (&Spine, f32), held: f32) -> [f32; CHAIN.len()] {
        let spine: f32 = alone.iter().sum();
        let mut made = [0.0; CHAIN.len()];
        let mut sum = 0.0;
        let mut sum_alone = 0.0;
        for (at, bone) in CHAIN.iter().enumerate() {
            sum += match bone {
                Bone::Spine(n) => self.spine[usize::from(*n) - 1],
                Bone::Neck(_) => self.neck / f32::from(NECK_JOINTS),
                _ => self.head,
            };
            sum_alone = match bone {
                Bone::Spine(n) => sum_alone + alone[usize::from(*n) - 1],
                Bone::Neck(_) => sum_alone + (1.0 - spine) * neck / f32::from(NECK_JOINTS),
                _ => 1.0,
            };
            made[at] = sum + (sum_alone - sum) * held;
        }
        made
    }
}

/// The shares of a look up or down for a body standing, at the full
/// crouch and prone.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ByStance {
    pub standing: Shares,
    pub crouched: Shares,
    pub prone: Shares,
}

impl ByStance {
    /// The shares of a body `crouch` of the way down to the full crouch
    /// and `lying` of the way down to prone.
    pub fn at(&self, crouch: f32, lying: f32) -> Shares {
        self.standing
            .between(&self.crouched, crouch)
            .between(&self.prone, lying)
    }
}

/// How a look is made while the head and arms are held to the chest.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Held {
    /// The spine's shares of a look up or down, standing, at the full
    /// crouch and prone. They come to less than 1: the rest is the
    /// neck's and the head's, and the arms'.
    pub standing: Spine,
    pub crouched: Spine,
    pub prone: Spine,
    /// The neck's share of what the spine leaves; the rest is the
    /// head's.
    pub neck: f32,
    /// The spine's shares of a look to a side. They come to 1.
    pub yaw: Spine,
}

impl Held {
    /// The spine's shares of a look up or down for a body `crouch` of
    /// the way down to the full crouch and `lying` of the way to prone.
    pub fn at(&self, crouch: f32, lying: f32) -> Spine {
        blend_spine(
            &blend_spine(&self.standing, &self.crouched, crouch),
            &self.prone,
            lying,
        )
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
    /// Looking up and down, by the stance.
    pub pitch: ByStance,
    /// Looking to a side of the way the body faces.
    pub yaw: Shares,
    /// While the head and arms are held to the chest.
    pub held: Held,
    /// The share of how far a look carries the eyes over the ground
    /// that the hips take back, standing and at the full crouch, and the
    /// furthest they go, metres.
    pub balance: f32,
    pub balance_crouched: f32,
    pub balance_reach: f32,
    /// How far the look may carry the first-person eye.
    pub eye: EyeReach,
    /// How the body is brought under that eye.
    pub steady: Steady,
}

impl AimPose {
    pub fn check(&self) -> Result<(), String> {
        self.pitch.standing.check("pitch.standing")?;
        self.pitch.crouched.check("pitch.crouched")?;
        self.pitch.prone.check("pitch.prone")?;
        self.yaw.check("yaw")?;
        let whole: f32 = self.held.yaw.iter().sum();
        if (whole - 1.0).abs() > 1e-3 || self.held.yaw.iter().any(|share| *share < 0.0) {
            return Err(format!("pose.aim.held.yaw must come to 1, not {whole}"));
        }
        for spine in [&self.held.standing, &self.held.crouched, &self.held.prone] {
            let whole: f32 = spine.iter().sum();
            if whole > 1.0 + 1e-3 || spine.iter().any(|share| *share < 0.0) {
                return Err(format!(
                    "pose.aim.held: the spine's shares come to 1 at most, not {whole}"
                ));
            }
        }
        let shares = [self.held.neck, self.balance, self.balance_crouched];
        if shares.iter().any(|share| !(0.0..=1.0).contains(share)) || self.balance_reach < 0.0 {
            return Err(
                "pose.aim: held.neck and the balances are shares, the reach a length".to_owned(),
            );
        }
        if self.eye.aside < 0.0 || self.eye.up < 0.0 {
            return Err("pose.aim.eye is two lengths".to_owned());
        }
        self.steady.check()?;
        Ok(())
    }
}

/// The turn of a look in the character's own space, where it faces +Z
/// with its left along +X: `yaw` to its left, then `pitch` up.
pub fn look(pitch: f32, yaw: f32) -> Quat {
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch)
}

/// Turns the arms, and what is in the hands, by `turn` in the
/// character's own space, as one piece, so that both hands stay where
/// they are on what they hold. The piece turns about a point on the line
/// between the shoulders: nearer the shoulder of the arm that is the
/// straighter, which has no reach to spare, and at it where that arm is
/// straight. Each arm is turned at its shoulder, which keeps its shape,
/// and then bent the last of the way to where its hand is to be
/// (`character::ik`), since its shoulder is not the point the piece
/// turns about.
pub(super) fn turn_arms(joints: &mut impl Joints, turn: Quat) -> Option<()> {
    // How far each arm is from straight, metres.
    let mut spare = [0.0_f32; 2];
    let mut shoulders = [Vec3::ZERO; 2];
    for (at, side) in Side::BOTH.into_iter().enumerate() {
        let shoulder = joints.position(Bone::UpperArm(side))?;
        let elbow = joints.position(Bone::LowerArm(side))?;
        let wrist = joints.position(Bone::Hand(side))?;
        let long = shoulder.distance(elbow) + elbow.distance(wrist);
        spare[at] = (long - shoulder.distance(wrist)).max(0.0);
        shoulders[at] = shoulder;
    }
    // By the square: an arm with a little to spare still has next to
    // none of the turn's shift put on it.
    let spare = spare.map(|spare| spare * spare);
    let whole = spare[0] + spare[1];
    let toward_second = if whole > 1e-9 { spare[0] / whole } else { 0.5 };
    let about = shoulders[0].lerp(shoulders[1], toward_second);
    for side in Side::BOTH {
        let (_, facing, at) = joints
            .placed(Bone::Hand(side))?
            .to_scale_rotation_translation();
        let wanted = (about + turn * (at - about), (turn * facing).normalize());
        joints.turn(Bone::UpperArm(side), turn)?;
        // Already there, where the piece turns about its own shoulder
        // or about the line between the two.
        if joints.position(Bone::Hand(side))?.distance(wanted.0) > 1e-4 {
            place_hand(joints, side, wanted, 1.0)?;
        }
    }
    Some(())
}

/// Turns the upper body to a look: `pitch` radians up and `yaw` radians
/// to the left of the way the body faces. `held`: how much of the head
/// and arms a take holds to the chest, 0 to 1. `hips`: how much of the
/// hips' part is made, 0 to 1 (none lying down). `crouch` and `lying`:
/// how far down the body is to the full crouch and to prone.
pub fn aim(
    joints: &mut impl Joints,
    tuning: &AimPose,
    (pitch, yaw): (f32, f32),
    held: f32,
    hips: f32,
    (crouch, lying): (f32, f32),
) -> Option<()> {
    if pitch == 0.0 && yaw == 0.0 {
        return Some(());
    }
    let held = held.clamp(0.0, 1.0);
    let before = eyes(joints)?;
    let spine = tuning.held.at(crouch, lying);
    let pitched = tuning
        .pitch
        .at(crouch, lying)
        .so_far((&spine, tuning.held.neck), held);
    let yawed = tuning.yaw.so_far((&tuning.held.yaw, 0.0), held);
    let mut below = Quat::IDENTITY;
    let mut chest = Quat::IDENTITY;
    for (at, bone) in CHAIN.into_iter().enumerate() {
        // What this joint and those under it have made of the look; the
        // joint makes what the ones under it have not.
        let made = look(pitch * pitched[at], yaw * yawed[at]);
        joints.turn(bone, made * below.inverse())?;
        below = made;
        if bone == Bone::Spine(SPINE_JOINTS) {
            chest = made;
        }
    }
    // Held to the chest, the arms make what the chest has not: what is
    // in the hands points where the character looks.
    if held > 0.0 {
        let rest = Quat::IDENTITY.slerp(look(pitch, yaw) * chest.inverse(), held);
        turn_arms(joints, rest)?;
    }
    let mut carried = eyes(joints)? - before;
    carried.y = 0.0;
    let balance = blend(tuning.balance, tuning.balance_crouched, crouch);
    let back = (-carried * balance).clamp_length_max(tuning.balance_reach);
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
        let free = shares.so_far((&alone, 0.0), 0.0);
        assert!((free[0] - 0.04).abs() < 1e-6 && (free[4] - 0.4).abs() < 1e-6);
        assert!((free[6] - 0.6).abs() < 1e-6 && (free[7] - 1.0).abs() < 1e-6);
        let held = shares.so_far((&alone, 0.0), 1.0);
        assert!((held[0] - 0.1).abs() < 1e-6);
        assert!(held[4..].iter().all(|made| (made - 1.0).abs() < 1e-6));
        // A spine that leaves half of it: the neck makes its share of
        // that half and the head the rest.
        let half = [0.0, 0.0, 0.1, 0.2, 0.2];
        let part = shares.so_far((&half, 0.4), 1.0);
        assert!((part[4] - 0.5).abs() < 1e-6 && (part[5] - 0.6).abs() < 1e-6);
        assert!((part[6] - 0.7).abs() < 1e-6 && (part[7] - 1.0).abs() < 1e-6);
        // Never backwards.
        for made in [free, held, part, shares.so_far((&alone, 0.0), 0.5)] {
            assert!(made.windows(2).all(|pair| pair[1] >= pair[0] - 1e-6));
        }
        // Between two stances the shares still come to 1.
        let other = Shares {
            spine: [0.0, 0.0, 0.0, 0.05, 0.05],
            neck: 0.3,
            head: 0.6,
        };
        shares.between(&other, 0.37).check("between").unwrap();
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
