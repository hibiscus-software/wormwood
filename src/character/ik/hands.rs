/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The hands on their targets. Whoever has something for a hand to be
//! on (a rifle's grip, a door handle, a wheel) writes where the wrist
//! is to be into the character's [`HandTargets`]: a grip frame, in the
//! space of any entity or in the character's own, and how much of it is
//! wanted. After the feet are placed, each arm is bent to its target
//! ([`two_bone`](super::two_bone)) and the hand turned to the grip, and
//! [`HandsReached`] tells how near it came.
//!
//! An arm is not rubber:
//!
//! - no joint is moved or scaled, so a grip further than the arm is long
//!   is not reached: the arm points at it, all but straight;
//! - the elbow is a hinge that folds 0 to 145 degrees;
//! - the forearm is turned about its length, to bring the hand round to
//!   the grip, by no more than 85 degrees either way from where the
//!   clips have it;
//! - the wrist bends no more than 75 degrees toward the palm and 70
//!   back, and to the side no more than 20 degrees toward the thumb and
//!   35 toward the little finger (handoff 12a), each measured from the
//!   line of the forearm to the lines of the hand. It does not turn
//!   about the forearm at all: that is the forearm's.
//!
//! What a limit leaves undone is told ([`Reached::turned_short`]), not
//! hidden.
//!
//! The right hand is solved first: what is held in it (a rifle is a
//! child of the right hand) moves with it, and the left hand's target on
//! that thing is then found where it has come to rest.

use bevy::{math::Affine3A, prelude::*};

use super::two_bone::{Bend, reach};
use crate::character::{
    animation::rifle::HandPoses,
    procedural::UpperBody,
    skeleton::{BodyJoints, Bone, CharacterSkeleton, Finger, Joints, Side, in_world},
};

/// The furthest the forearm is turned about its length, radians.
const FOREARM_TURN: f32 = 85.0 * std::f32::consts::PI / 180.0;
/// The furthest the wrist bends toward the palm, and back, radians.
const WRIST_TO_PALM: f32 = 75.0 * std::f32::consts::PI / 180.0;
const WRIST_BACK: f32 = 70.0 * std::f32::consts::PI / 180.0;
/// The furthest the wrist bends to the side: toward the thumb, and
/// toward the little finger, radians.
const WRIST_TO_THUMB: f32 = 20.0 * std::f32::consts::PI / 180.0;
const WRIST_TO_LITTLE: f32 = 35.0 * std::f32::consts::PI / 180.0;

/// Where one hand is to be.
#[derive(Clone, Debug, PartialEq)]
pub struct HandTarget {
    /// The entity whose space the grip is in; none for the character's
    /// own space.
    pub relative_to: Option<Entity>,
    /// The frame of the wrist joint.
    pub grip: Transform,
    /// How much of it is wanted, 0 to 1.
    pub weight: f32,
    /// The finger poses the hand is in, by their place in
    /// [`HandPoses::poses`], and how much of each.
    pub fingers: Vec<(usize, f32)>,
}

/// Where a character's hands are to be, by whoever has something for
/// them to be on.
#[derive(Component, Clone, Debug, Default, PartialEq)]
#[require(HandsReached)]
pub struct HandTargets {
    pub left: Option<HandTarget>,
    pub right: Option<HandTarget>,
}

impl HandTargets {
    pub fn of(&self, side: Side) -> Option<&HandTarget> {
        match side {
            Side::Left => self.left.as_ref(),
            Side::Right => self.right.as_ref(),
        }
    }
}

/// Something to say about a character's hands in the character panel:
/// whoever fills its targets writes it (a grip that could not be
/// reached, in which take and when).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct HandNote(pub String);

/// How near a hand came to its target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reached {
    /// Where the wrist was to be, in the character's own space.
    pub target: Vec3,
    /// How far from it the wrist is, metres.
    pub short: f32,
    /// How far from the grip the hand is turned, radians: what the
    /// forearm's and the wrist's limits left undone.
    pub turned_short: f32,
}

/// What became of a character's hand targets this frame: left, right.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct HandsReached {
    pub left: Option<Reached>,
    pub right: Option<Reached>,
}

/// The lines of a hand in the space of its wrist joint: along the
/// fingers, out of the palm, and across it toward the thumb.
type HandLines = (Vec3, Vec3, Vec3);

/// The lines of a hand. They are read off where the knuckles are from
/// the wrist, which no pose changes.
fn hand_lines(joints: &impl Joints, side: Side) -> Option<HandLines> {
    let knuckle = |finger| Some(joints.local(Bone::Finger(side, finger, 0))?.translation);
    let (index, middle, pinky) = (
        knuckle(Finger::Index)?,
        knuckle(Finger::Middle)?,
        knuckle(Finger::Pinky)?,
    );
    let across = index.cross(pinky).try_normalize()?;
    // The thumb's root is on the palm's side of the hand.
    let thumb = joints
        .local(Bone::Finger(side, Finger::Thumb, 1))?
        .translation;
    let palm = if across.dot(thumb - middle * 0.5) < 0.0 {
        -across
    } else {
        across
    };
    let fingers = (middle - palm * middle.dot(palm)).try_normalize()?;
    // The index finger is on the thumb's side of the hand.
    let across = index - pinky;
    let thumbward =
        (across - palm * across.dot(palm) - fingers * across.dot(fingers)).try_normalize()?;
    Some((fingers, palm, thumbward))
}

/// How far a hand turned `turn` in the character's space is bent at the
/// wrist from the line `forearm`: radians toward the palm.
fn wrist_bend(turn: Quat, (fingers, palm, _): HandLines, forearm: Vec3) -> f32 {
    (-forearm.dot(turn * palm)).atan2(forearm.dot(turn * fingers))
}

/// How far a hand turned `turn` in the character's space is bent to the
/// side at the wrist from the line `forearm`: radians toward the thumb.
/// With the fingers toward the thumb's side, the forearm lies toward the
/// little finger's side of the hand.
fn wrist_side(turn: Quat, (_, _, thumbward): HandLines, forearm: Vec3) -> f32 {
    -forearm.dot(turn * thumbward).clamp(-1.0, 1.0).asin()
}

/// Turns a hand back about `axis`, whichever way round, until `bend`
/// says it is inside `limits` (the least and the most).
fn within(
    faced: Quat,
    axis: Vec3,
    bend: impl Fn(Quat) -> f32,
    (least, most): (f32, f32),
) -> Option<Quat> {
    let over = |turn: Quat| {
        let bend = bend(turn);
        bend - bend.clamp(least, most)
    };
    let by = over(faced);
    if by == 0.0 {
        return Some(faced);
    }
    [by, -by]
        .map(|by| Quat::from_axis_angle(axis, by) * faced)
        .into_iter()
        .min_by(|a, b| over(*a).abs().total_cmp(&over(*b).abs()))
}

/// Bends an arm of a pose so that its wrist is at `at` and turned to
/// `turn`, in the character's own space, as far as `weight`.
pub fn place_hand(
    joints: &mut impl Joints,
    side: Side,
    (at, turn): (Vec3, Quat),
    weight: f32,
) -> Option<Reached> {
    let weight = weight.clamp(0.0, 1.0);
    let arm = [Bone::UpperArm(side), Bone::LowerArm(side), Bone::Hand(side)];
    let shoulder = joints.position(arm[0])?;
    let elbow = joints.position(arm[1])?;
    let wrist = joints.position(arm[2])?;
    // The elbow goes on pointing the way the clip has it where the arm
    // is bent, and down and out to the side where it is straight.
    let outward = match side {
        Side::Left => Vec3::X,
        Side::Right => Vec3::NEG_X,
    };
    let along = (wrist - shoulder).normalize_or(Vec3::NEG_Y);
    let out = elbow - shoulder;
    let bent = out - along * out.dot(along);
    let pole = bent / out.length().max(1e-5) * 4.0 + Vec3::NEG_Y + (outward - Vec3::Z) * 0.5;
    let solved = reach(joints, arm, at, pole, Bend::ELBOW, weight)?;

    // The hand is brought round to the grip by the forearm, as far as a
    // forearm turns, and the wrist bends the rest, as far as it bends.
    let now = joints.rotation(arm[2])?;
    let wanted = now.slerp(turn, weight);
    let forearm = (joints.position(arm[2])? - joints.position(arm[1])?).normalize_or(along);
    let round = wanted * now.inverse();
    let about = Vec3::new(round.x, round.y, round.z).dot(forearm);
    let mut angle = 2.0 * about.atan2(round.w);
    if angle > std::f32::consts::PI {
        angle -= std::f32::consts::TAU;
    } else if angle < -std::f32::consts::PI {
        angle += std::f32::consts::TAU;
    }
    let turned = angle.clamp(-FOREARM_TURN, FOREARM_TURN);
    joints.turn(arm[1], Quat::from_axis_angle(forearm, turned))?;

    // A wrist does not turn about the forearm: what the forearm could
    // not make of the turn is not made.
    let mut faced = Quat::from_axis_angle(forearm, turned - angle) * wanted;
    if let Some(lines) = hand_lines(joints, side) {
        // To the side first, about the line out of the palm; then toward
        // the palm and back, about the line across the hand, which
        // leaves the bend to the side as it is.
        faced = within(
            faced,
            faced * lines.1,
            |turn| wrist_side(turn, lines, forearm),
            (-WRIST_TO_LITTLE, WRIST_TO_THUMB),
        )?;
        faced = within(
            faced,
            faced * lines.2,
            |turn| wrist_bend(turn, lines, forearm),
            (-WRIST_BACK, WRIST_TO_PALM),
        )?;
    }
    joints.face(arm[2], faced)?;
    Some(Reached {
        target: at,
        short: solved.short,
        turned_short: faced.angle_between(wanted),
    })
}

/// Puts the fingers of a hand into poses, each by its weight, as far as
/// `weight`.
pub fn pose_fingers(
    joints: &mut impl Joints,
    poses: &HandPoses,
    side: Side,
    fingers: &[(usize, f32)],
    weight: f32,
) {
    let mut whole = 0.0;
    let mut wanted: Vec<(Bone, Quat)> = Vec::new();
    for &(pose, share) in fingers {
        let Some(pose) = poses.poses.get(pose).filter(|_| share > 0.0) else {
            continue;
        };
        whole += share;
        for joint in &pose.joints {
            if !matches!(joint.bone, Bone::Finger(of, _, _) if of == side) {
                continue;
            }
            match wanted.iter_mut().find(|(bone, _)| *bone == joint.bone) {
                Some((_, turn)) => *turn = turn.slerp(joint.rotation, share / whole),
                None => wanted.push((joint.bone, joint.rotation)),
            }
        }
    }
    let weight = (whole.min(1.0) * weight).clamp(0.0, 1.0);
    if weight <= 0.0 {
        return;
    }
    for (bone, turn) in wanted {
        if let Some(mut local) = joints.local(bone) {
            local.rotation = local.rotation.slerp(turn, weight);
            joints.set_local(bone, local);
        }
    }
}

type Reaching<'a> = (
    Entity,
    &'a CharacterSkeleton,
    &'a HandTargets,
    &'a mut HandsReached,
    Option<&'a UpperBody>,
);

/// Bends each character's arms to its hand targets.
pub(in crate::character) fn reach_hands(
    poses: Option<Res<HandPoses>>,
    mut bodies: Query<Reaching>,
    parents: Query<&ChildOf>,
    mut transforms: Query<&'static mut Transform>,
) {
    for (body, skeleton, targets, mut reached, upper) in &mut bodies {
        let mut next = HandsReached::default();
        // Switched off (a debug view): the arms are the clips'.
        let off = upper.is_some_and(|upper| !upper.layers.hands);
        // The right hand first: what it holds moves with it.
        for side in [Side::Right, Side::Left] {
            let Some(target) = targets
                .of(side)
                .filter(|target| target.weight > 0.0 && !off)
            else {
                continue;
            };
            let Some(grip) = in_character(body, target, &parents, &transforms) else {
                continue;
            };
            let Some(mut joints) = BodyJoints::new(body, skeleton, &parents, &mut transforms)
            else {
                continue;
            };
            let (_, turn, at) = grip.to_scale_rotation_translation();
            let done = place_hand(&mut joints, side, (at, turn), target.weight);
            if let Some(poses) = &poses {
                pose_fingers(&mut joints, poses, side, &target.fingers, target.weight);
            }
            match side {
                Side::Left => next.left = done,
                Side::Right => next.right = done,
            }
        }
        if *reached != next {
            *reached = next;
        }
    }
}

/// A target's grip in the character's own space, as the transforms
/// stand now.
fn in_character(
    body: Entity,
    target: &HandTarget,
    parents: &Query<&ChildOf>,
    transforms: &Query<&'static mut Transform>,
) -> Option<Affine3A> {
    let grip = target.grip.compute_affine();
    match target.relative_to {
        None => Some(grip),
        Some(entity) => {
            let character = in_world(body, parents, transforms)?;
            Some(character.inverse() * in_world(entity, parents, transforms)? * grip)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::bench;

    /// Both hands of both bodies, standing: a grip in front of the chest
    /// is reached to the millimetre and the hand is turned to it; one
    /// out of reach is not reached and the arm is no longer; the elbow,
    /// the forearm and the wrist stop at their limits and say so.
    #[test]
    fn a_hand_goes_to_its_grip_as_far_as_an_arm_can() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        for (name, body) in &bodies {
            for side in Side::BOTH {
                let was = clips.pose(body, "idle", 0.0);
                let arm = [Bone::UpperArm(side), Bone::LowerArm(side), Bone::Hand(side)];
                let at = |pose: &bench::Pose, bone| pose.position(bone).unwrap();
                let length = at(&was, arm[0]).distance(at(&was, arm[1]))
                    + at(&was, arm[1]).distance(at(&was, arm[2]));
                let shoulder = at(&was, arm[0]);
                let held = was.rotation(arm[2]).unwrap();

                // In reach, the hand in line with the forearm as it will
                // lie, then turned a little about it and bent a little.
                let grip = shoulder + Vec3::new(0.0, -0.15, 0.35);
                let lines = hand_lines(&was, side).unwrap();
                let mut first = was.clone();
                place_hand(&mut first, side, (grip, held), 1.0).unwrap();
                let lying = (at(&first, arm[2]) - at(&first, arm[1])).normalize();
                let level = first.rotation(arm[2]).unwrap();
                let in_line = Quat::from_rotation_arc(level * lines.0, lying) * level;
                let across = (in_line * lines.1).cross(in_line * lines.0).normalize();
                let turn = Quat::from_axis_angle(lying, 0.4)
                    * Quat::from_axis_angle(across, 0.3)
                    * in_line;
                let mut pose = was.clone();
                let done = place_hand(&mut pose, side, (grip, turn), 1.0).unwrap();
                assert!(done.short < 1e-4, "{name} {side:?}: {} short", done.short);
                assert!(at(&pose, arm[2]).distance(grip) < 1e-3, "{name} {side:?}");
                let off = pose.rotation(arm[2]).unwrap().angle_between(turn);
                assert!(
                    off < 0.01 && done.turned_short < 0.01,
                    "{name} {side:?}: {off}"
                );
                let now = at(&pose, arm[0]).distance(at(&pose, arm[1]))
                    + at(&pose, arm[1]).distance(at(&pose, arm[2]));
                assert!((now - length).abs() < 1e-4, "{name} {side:?}");
                // The elbow is below the line from the shoulder to the
                // hand, not above it.
                assert!(at(&pose, arm[1]).y < (shoulder.y + grip.y) * 0.5 + 0.02);

                // Half the weight is half the way.
                let mut half = was.clone();
                place_hand(&mut half, side, (grip, turn), 0.5).unwrap();
                let wanted = at(&was, arm[2]).lerp(grip, 0.5);
                assert!(at(&half, arm[2]).distance(wanted) < 1e-3, "{name} {side:?}");
                // None is none.
                let mut none = was.clone();
                place_hand(&mut none, side, (grip, turn), 0.0).unwrap();
                assert!(at(&none, arm[2]).distance(at(&was, arm[2])) < 1e-5);

                // Out of reach.
                let far = shoulder + Vec3::new(0.0, 0.2, 1.5);
                let mut pose = was.clone();
                let done = place_hand(&mut pose, side, (far, held), 1.0).unwrap();
                let reach = at(&pose, arm[2]).distance(shoulder);
                assert!(
                    reach < length && reach > length * 0.99,
                    "{name} {side:?}: {reach}"
                );
                assert!((done.short - (shoulder.distance(far) - reach)).abs() < 1e-3);

                // Against the chest: the elbow folds to its limit.
                let near = shoulder + Vec3::new(0.0, -0.02, 0.03);
                let mut pose = was.clone();
                let done = place_hand(&mut pose, side, (near, held), 1.0).unwrap();
                let folded = (at(&pose, arm[0]) - at(&pose, arm[1]))
                    .angle_between(at(&pose, arm[2]) - at(&pose, arm[1]));
                let bent = (std::f32::consts::PI - folded).to_degrees();
                assert!(
                    (bent - 145.0).abs() < 0.5 && done.short > 0.01,
                    "{name}: {bent}"
                );

                // The hand turned right round about the forearm: the
                // forearm turns 85 degrees and no more.
                let forearm = (at(&was, arm[2]) - at(&was, arm[1])).normalize();
                let round = Quat::from_axis_angle(forearm, 2.8) * held;
                let mut pose = was.clone();
                let before = was.rotation(arm[1]).unwrap();
                let done = place_hand(&mut pose, side, (at(&was, arm[2]), round), 1.0).unwrap();
                let turned = pose
                    .rotation(arm[1])
                    .unwrap()
                    .angle_between(before)
                    .to_degrees();
                assert!(
                    (80.0..86.0).contains(&turned),
                    "{name} {side:?}: forearm {turned}"
                );
                assert!(done.turned_short > 0.5, "{name} {side:?}");

                // The wrist bent right over, each way: it stops at 75
                // degrees toward the palm and 70 back.
                let lines = hand_lines(&was, side).unwrap();
                let across = (held * lines.1).cross(held * lines.0).normalize();
                for by in [2.2, -2.2] {
                    let over = Quat::from_axis_angle(across, by) * held;
                    let asked = wrist_bend(over, lines, forearm);
                    let mut pose = was.clone();
                    place_hand(&mut pose, side, (at(&was, arm[2]), over), 1.0).unwrap();
                    let fore = (at(&pose, arm[2]) - at(&pose, arm[1])).normalize();
                    let bend = wrist_bend(pose.rotation(arm[2]).unwrap(), lines, fore).to_degrees();
                    assert!(
                        (-70.5..=75.5).contains(&bend),
                        "{name} {side:?}: asked {} and the wrist is bent {bend}",
                        asked.to_degrees()
                    );
                }

                // The wrist bent right over to the side, each way, from
                // lying in line with the forearm: it stops at 20 degrees
                // toward the thumb and 35 toward the little finger, and
                // inside those it goes where it is asked.
                let out_of_palm = (in_line * lines.1).normalize();
                for (by, wanted) in [(1.2, None), (-1.2, None), (0.25, Some(0.25))] {
                    let over = Quat::from_axis_angle(out_of_palm, by) * in_line;
                    let asked = wrist_side(over, lines, lying);
                    let mut pose = was.clone();
                    let done = place_hand(&mut pose, side, (grip, over), 1.0).unwrap();
                    let fore = (at(&pose, arm[2]) - at(&pose, arm[1])).normalize();
                    let bent = wrist_side(pose.rotation(arm[2]).unwrap(), lines, fore);
                    assert!(
                        (-35.5..=20.5).contains(&bent.to_degrees()),
                        "{name} {side:?}: asked {} and the wrist is bent {} to the side",
                        asked.to_degrees(),
                        bent.to_degrees()
                    );
                    match wanted {
                        // Past a limit it stops there and says so.
                        None => {
                            let stop = if asked > 0.0 { 20.0 } else { -35.0 };
                            assert!((bent.to_degrees() - stop).abs() < 1.0, "{name} {side:?}");
                            assert!(done.turned_short > 0.3, "{name} {side:?}");
                        }
                        Some(angle) => {
                            assert!((bent.abs() - angle).abs() < 0.02, "{name} {side:?}: {bent}");
                            assert!(done.turned_short < 0.01, "{name} {side:?}");
                        }
                    }
                }
            }
        }
    }

    /// Handoff 12a, step 5: what the wrist's range to the side does to
    /// the rifle takes. Each of the nine, at each of its frames, on both
    /// bodies standing: how far each wrist is bent to the side as the
    /// take has it, and how far the solver, asked for the hand exactly
    /// where the take has it, leaves it turned short. The limit stays on
    /// whatever this says; it is the report. Run with `--nocapture`.
    #[test]
    fn the_rifle_takes_against_the_wrists_range_to_the_side() {
        use crate::character::animation::{
            of_lower_body,
            rifle::{Layer, RifleMotion, TakeId, layer::chest_turn},
        };
        use crate::character::skeleton::SPINE_JOINTS;

        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let motion = RifleMotion::from_repository();
        let Some(takes) = bench::read_glb(&motion.file) else {
            eprintln!("skipped: the takes are not on disk (git lfs pull)");
            return;
        };
        let idle = clips.set.name(clips.set.idle).to_owned();
        for (name, body) in &bodies {
            for (id, info) in motion.takes.iter().enumerate() {
                let id = TakeId(id);
                let clip = takes.clip(&info.name).unwrap();
                let upper = info.layer == Layer::Upper;
                // Per hand: the least and the most it is bent toward the
                // thumb, and the most the solver leaves undone and when.
                let mut seen = [(f32::MAX, f32::MIN, 0.0_f32, 0.0_f32); 2];
                for frame in 0..info.frames {
                    let at = (frame as f32 / motion.rate).min(info.duration);
                    let mut pose = clips.pose(body, &idle, 0.0);
                    clips.lay_from(&mut pose, &takes, clip, at, |bone| {
                        !upper || !of_lower_body(bone)
                    });
                    if upper {
                        let wanted = motion.chest(id, at);
                        for n in 1..=SPINE_JOINTS {
                            let chest = pose.rotation(Bone::Spine(SPINE_JOINTS)).unwrap();
                            let turn =
                                chest_turn(chest, wanted, 1.0 / f32::from(SPINE_JOINTS - n + 1));
                            pose.turn(Bone::Spine(n), turn).unwrap();
                        }
                    }
                    for (hand, side) in Side::BOTH.into_iter().enumerate() {
                        let lines = hand_lines(&pose, side).unwrap();
                        let wrist = pose.position(Bone::Hand(side)).unwrap();
                        let elbow = pose.position(Bone::LowerArm(side)).unwrap();
                        let turn = pose.rotation(Bone::Hand(side)).unwrap();
                        let bent =
                            wrist_side(turn, lines, (wrist - elbow).normalize()).to_degrees();
                        let mut solved = pose.clone();
                        let done = place_hand(&mut solved, side, (wrist, turn), 1.0).unwrap();
                        let (least, most, short, when) = &mut seen[hand];
                        *least = least.min(bent);
                        *most = most.max(bent);
                        if done.turned_short.to_degrees() > *short {
                            *short = done.turned_short.to_degrees();
                            *when = at;
                        }
                    }
                }
                for ((least, most, short, when), hand) in seen.into_iter().zip(["left", "right"]) {
                    println!(
                        "{name} {}: {hand} wrist {least:+.1} to {most:+.1} deg toward the thumb; \
                         the solver leaves it {short:.1} deg off the take's hold{}",
                        info.name,
                        if short > 1.0 {
                            format!(" (worst at {when:.2} s)")
                        } else {
                            String::new()
                        }
                    );
                }
            }
        }
    }

    /// Toward the palm is the way the fingers curl: in a pose that
    /// closes the hand, the fingertips are on the palm's side.
    #[test]
    fn the_palm_is_where_the_fingers_curl_to() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let poses = HandPoses::from_repository();
        for (name, body) in &bodies {
            for side in Side::BOTH {
                let open = clips.pose(body, "idle", 0.0);
                let (_, palm, _) = hand_lines(&open, side).unwrap();
                let tip = |pose: &bench::Pose| {
                    let hand = pose.placed(Bone::Hand(side)).unwrap().inverse();
                    hand.transform_point3(
                        pose.position(Bone::Finger(side, Finger::Middle, 3))
                            .unwrap(),
                    )
                };
                let shaped = |name: &str| {
                    let index = poses.poses.iter().position(|pose| pose.name == name)?;
                    poses.poses[index].sets(side).then(|| {
                        let mut hand = open.clone();
                        pose_fingers(&mut hand, &poses, side, &[(index, 1.0)], 1.0);
                        tip(&hand)
                    })
                };
                // The hand that has both: the other's fingers are the
                // rifle's own takes'.
                let (Some(fist), Some(flat)) = (shaped("HP_Fist"), shaped("HP_FlatPalm")) else {
                    continue;
                };
                let curled = (fist - flat).dot(palm);
                assert!(
                    curled > 0.02,
                    "{name} {side:?}: a fist is {curled} m to the palm"
                );
            }
        }
    }
}
