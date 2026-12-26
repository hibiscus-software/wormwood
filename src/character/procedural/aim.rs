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
//! Where the take has the butt of a rifle in the shoulder (handoff 12c)
//! the chest goes with a look up or down, as a body does behind a rifle:
//! the rifle turns about the eye, so the shoulder has to go round the
//! eye with it. Once the body is under the eye, the back is leant and
//! the chest pitched, within [`BACK_FOLLOW`] and [`CHEST_FOLLOW`], and
//! the hips moved, to where the pocket of the shoulder is nearest the
//! butt; the neck gives the turns back so the head looks where it did
//! ([`shoulder`]). The share tables of `held` are what the spine makes
//! before that, and all it makes lying down.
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
    ik::{hands::place_hand, two_bone::Bend},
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

/// The most the chest is pitched after a rifle in the shoulder, on top
/// of the spine's shares, radians.
pub const CHEST_FOLLOW: f32 = 30.0 * std::f32::consts::PI / 180.0;
/// The most the back is leant for it, radians.
pub const BACK_FOLLOW: f32 = 25.0 * std::f32::consts::PI / 180.0;
/// What a head off the view counts for against a butt off the
/// shoulder, as a share of the two.
const HEAD_SHARE: f32 = 0.3;
/// What a radian of bent spine counts for against a metre of butt off
/// the shoulder.
const BENT_COST: f32 = 0.06;
/// The furthest the hips go for it, metres.
const FOLLOW_REACH: f32 = 0.25;
/// How far the hips may take the head from the eye the view goes by to
/// put the shoulder behind the butt, metres. The first-person view does
/// not go with it.
pub const HEAD_SLACK: f32 = 0.07;

/// How far up the hips can go before a leg is as long as it is held,
/// with the hips `moved` over the ground and the feet where the clips
/// had them, metres; less than nothing where a leg does not reach its
/// foot as it is, and the hips are to come down.
fn leg_room(joints: &impl Joints, feet: [Vec3; 2], moved: Vec3) -> Option<f32> {
    let mut room = f32::MAX;
    for (side, foot) in Side::BOTH.into_iter().zip(feet) {
        let hip = joints.position(Bone::Thigh(side))?;
        let knee = joints.position(Bone::Calf(side))?;
        let ankle = joints.position(Bone::Foot(side))?;
        let longest = (hip.distance(knee) + knee.distance(ankle)) * Bend::KNEE.straightest;
        let to = foot - (hip + moved);
        let across = to.xz().length();
        let reach = (longest * longest - across * across).max(0.0).sqrt();
        room = room.min(reach + to.y);
    }
    Some(room)
}

/// Pitches some joints of the spine, by equal parts, to `to` radians
/// up from where they were `made`, with the head left looking as `head`
/// has it.
fn pitch_spine(
    joints: &mut impl Joints,
    (axis, head): (Vec3, Quat),
    bones: &[Bone],
    made: &mut f32,
    to: f32,
) -> Option<()> {
    let step = to - *made;
    if step == 0.0 {
        return Some(());
    }
    let part = Quat::from_axis_angle(axis, -step / bones.len() as f32);
    for bone in bones {
        joints.turn(*bone, part)?;
    }
    *made = to;
    for n in 1..=NECK_JOINTS {
        let back = (head * joints.rotation(Bone::Head)?.inverse()).normalize();
        let part = 1.0 / f32::from(NECK_JOINTS - n + 1);
        joints.turn(Bone::Neck(n), Quat::IDENTITY.slerp(back, part))?;
    }
    joints.face(Bone::Head, head)
}

/// The lowest place of `miss` between `from` and `to`, taken to have
/// one, in `goes` goes.
fn lowest(
    (mut from, mut to): (f32, f32),
    goes: usize,
    mut miss: impl FnMut(f32) -> Option<f32>,
) -> Option<f32> {
    const GOLD: f32 = 0.618_034;
    let mut inner = [to - (to - from) * GOLD, from + (to - from) * GOLD];
    let mut at = [miss(inner[0])?, miss(inner[1])?];
    for _ in 0..goes {
        if at[0] < at[1] {
            to = inner[1];
            inner = [to - (to - from) * GOLD, inner[0]];
            at = [miss(inner[0])?, at[0]];
        } else {
            from = inner[0];
            inner = [inner[1], from + (to - from) * GOLD];
            at = [at[1], miss(inner[1])?];
        }
    }
    Some((from + to) * 0.5)
}

/// The body behind a rifle in the shoulder (handoff 12c). `pocket`:
/// the pocket of the right shoulder in the collar bone's space; `butt`:
/// where the butt of the rifle is, in the character's own space;
/// `view`: the eye the view goes by.
///
/// A rifle placed from the view turns about the eye, and the shoulder
/// has to go round the eye with it: back and down under a look up,
/// forward and up under a look down. The back leans for it (the three
/// low joints of the spine, within [`BACK_FOLLOW`]), the chest pitches
/// (the two high ones, within [`CHEST_FOLLOW`]), both about the line
/// across the way the body looks (`yaw`) and by `weight` of their
/// limits, and the hips move, so that the pocket is as near the butt
/// as they can bring it. The neck gives the turns back, so the head
/// looks where it did. The hips take the head no further from the view
/// than [`HEAD_SLACK`], and no higher than the legs (over `feet`, where
/// the clips had them) are long: a head a little off the view is not
/// seen, a butt off the shoulder is. The arms, `held` to the chest,
/// turn back by as much as it was pitched, and what is in the hands
/// goes on pointing where it did.
pub fn shoulder<J: Joints>(
    joints: &mut J,
    (pocket, butt): (Vec3, Vec3),
    (view, yaw): (Vec3, f32),
    feet: [Vec3; 2],
    (weight, held): (f32, f32),
) -> Option<()> {
    const BACK: [Bone; 3] = [Bone::Spine(1), Bone::Spine(2), Bone::Spine(3)];
    const CHEST: [Bone; 2] = [Bone::Spine(SPINE_JOINTS - 1), Bone::Spine(SPINE_JOINTS)];
    let weight = weight.clamp(0.0, 1.0);
    if weight <= 0.0 {
        return Some(());
    }
    let most = [BACK_FOLLOW * weight, CHEST_FOLLOW * weight];
    let about = (
        Quat::from_rotation_y(yaw) * Vec3::X,
        joints.rotation(Bone::Head)?,
    );
    let mut made = [0.0_f32; 2];
    // Leans the back and pitches the chest to two angles, and tells
    // how far the pocket then is from the butt and how the hips are to
    // go for it.
    let mut set = |joints: &mut J, [back, chest]: [f32; 2]| -> Option<(f32, Vec3)> {
        pitch_spine(joints, about, &BACK, &mut made[0], back)?;
        pitch_spine(joints, about, &CHEST, &mut made[1], chest)?;
        let eye = eyes(joints)?;
        let at = joints
            .placed(Bone::Clavicle(Side::Right))?
            .transform_point3(pocket);
        // The hips go where the pocket is at the butt and the eyes at
        // the view, as nearly as one move does both, the butt counting
        // for more; then down to where the legs reach.
        let (to_butt, to_view) = (butt - at, view - eye);
        let mut hips = to_butt.lerp(to_view, HEAD_SHARE);
        hips = view + (eye + hips - view).clamp_length_max(HEAD_SLACK) - eye;
        let over = Vec3::new(hips.x, 0.0, hips.z).clamp_length_max(FOLLOW_REACH);
        hips = Vec3::new(over.x, hips.y.max(-FOLLOW_REACH), over.z);
        hips.y = hips.y.min(leg_room(joints, feet, over)?);
        // A bent spine is counted against it a little, so that of two
        // ways to the butt the straighter is taken.
        let bent = (back.abs() + chest.abs()) * BENT_COST;
        let miss =
            (to_butt - hips).length() * (1.0 - HEAD_SHARE) + (to_view - hips).length() * HEAD_SHARE;
        Some((miss + bent, hips))
    };
    // One angle at a time, twice over.
    let mut best = [0.0_f32; 2];
    for go in 0..4 {
        let which = go % 2;
        let mut now = best;
        let found = lowest((-most[which], most[which]), 7, |angle| {
            now[which] = angle;
            Some(set(joints, now)?.0)
        })?;
        let was = set(joints, best)?.0;
        now[which] = found;
        if set(joints, now)?.0 < was {
            best = now;
        }
    }
    let (_, hips) = set(joints, best)?;
    joints.shift(Bone::Pelvis, hips * weight)?;
    let pitched = best[0] + best[1];
    if held > 0.0 && pitched != 0.0 {
        let back = Quat::from_axis_angle(about.0, pitched * held.clamp(0.0, 1.0));
        for side in Side::BOTH {
            joints.turn(Bone::UpperArm(side), back)?;
        }
    }
    Some(())
}

/// The look down from which the body starts to draw back from under the
/// view, and the one at which it has drawn back all the way, radians.
const CLEAR_FROM: f32 = 30.0 * std::f32::consts::PI / 180.0;
const CLEAR_TO: f32 = 80.0 * std::f32::consts::PI / 180.0;
/// How far the hips then are back and down, metres.
pub const CLEAR_BACK: f32 = 0.13;
pub const CLEAR_DOWN: f32 = 0.05;

/// How much of the way the body has drawn back from under a view that
/// looks `pitch` radians up: none to 30 degrees down, all at 80.
pub fn cleared(pitch: f32) -> f32 {
    let share = ((-pitch - CLEAR_FROM) / (CLEAR_TO - CLEAR_FROM)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// Keeps the body out of its own view (handoff 12c): a view that looks
/// down looks at its own chest from a hand's breadth, so as the look
/// goes down the hips go back, away from the way the body looks
/// (`yaw`), and down, and the chest with them. The head, which the
/// view does not draw, goes too; the arms are brought back to what
/// they hold by whoever holds it. `upright`: how much of it is made
/// (none lying down).
pub fn clear_view(joints: &mut impl Joints, (pitch, yaw): (f32, f32), upright: f32) -> Option<()> {
    let share = cleared(pitch) * upright.clamp(0.0, 1.0);
    if share <= 0.0 {
        return Some(());
    }
    let back = Quat::from_rotation_y(yaw) * Vec3::NEG_Z * CLEAR_BACK;
    joints.shift(Bone::Pelvis, (back + Vec3::NEG_Y * CLEAR_DOWN) * share)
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
