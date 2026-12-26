/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The two-bone solver: an arm or a leg, bent at its one middle joint so
//! that its end is at a target.
//!
//! It works on points in one space and answers with two turns in that
//! space, one for the joint the limb hangs from and one for its middle
//! joint, so it knows nothing of skeletons; [`reach`] lays it on a
//! [`Joints`]. The same limb, target and pole always give the same
//! answer: nothing is carried from frame to frame and nothing is
//! iterated.
//!
//! - The middle joint goes to the side of the line from the root to the
//!   target that the pole points to: a knee forward, an elbow down and
//!   out.
//! - The limb is never stretched or scaled. A target further than it
//!   reaches is not reached: the limb points at it, short of straight by
//!   a little so that it does not snap in and out of full extension. An
//!   arm comes to its full length softly (handoff 12c): over the last of
//!   its reach the hand falls behind the target by more and more, so the
//!   elbow never locks with a jolt. A target nearer than the middle
//!   joint can fold to is not reached either.
//! - A weight blends from the pose it was given (0) to the solved one
//!   (1), by moving the target back toward where the end already is.

use bevy::prelude::*;

use crate::character::skeleton::{Bone, Joints};

/// A limb in a pose: where its three joints are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb {
    /// The joint it hangs from: a shoulder, a hip.
    pub root: Vec3,
    /// Its middle joint: an elbow, a knee.
    pub mid: Vec3,
    /// Its end: a wrist, an ankle.
    pub tip: Vec3,
}

/// How far a limb opens and folds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// The longest the limb is held, as a share of its full length:
    /// just under 1.
    pub straightest: f32,
    /// The share of its full length from which it gives way: past it
    /// the end falls behind the target and nears `straightest` without
    /// a corner. The same as `straightest` for a limb that goes
    /// straight hard.
    pub soft: f32,
    /// The furthest the middle joint folds from straight, radians.
    pub most: f32,
}

impl Bend {
    /// An elbow: 0 to 145 degrees.
    pub const ELBOW: Self = Self {
        straightest: 0.995,
        soft: 0.96,
        most: 145.0 * std::f32::consts::PI / 180.0,
    };
    /// A knee: 0 to 150 degrees.
    pub const KNEE: Self = Self {
        straightest: 0.995,
        soft: 0.995,
        most: 150.0 * std::f32::consts::PI / 180.0,
    };
}

/// What the solver answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solved {
    /// The turn of the root joint, about itself.
    pub upper: Quat,
    /// The turn of the middle joint, about itself, after the root's.
    pub lower: Quat,
    /// Where the middle joint and the end then are.
    pub mid: Vec3,
    pub tip: Vec3,
    /// How far the end is from where it was asked to be, metres: zero
    /// where the limb reaches.
    pub short: f32,
}

/// A direction square to `along`, as near `toward` as there is; nothing
/// if `toward` lies along it.
fn square_to(along: Vec3, toward: Vec3) -> Option<Vec3> {
    (toward - along * toward.dot(along)).try_normalize()
}

/// Bends a limb so that its end is at `target`, its middle joint to the
/// side that `pole` points to, as far as `weight` (0 to 1).
pub fn solve(limb: Limb, target: Vec3, pole: Vec3, bend: Bend, weight: f32) -> Solved {
    let upper_length = limb.root.distance(limb.mid);
    let lower_length = limb.mid.distance(limb.tip);
    let weight = weight.clamp(0.0, 1.0);
    let still = Solved {
        upper: Quat::IDENTITY,
        lower: Quat::IDENTITY,
        mid: limb.mid,
        tip: limb.tip,
        short: 0.0,
    };
    if weight == 0.0 || upper_length < 1e-5 || lower_length < 1e-5 {
        return still;
    }
    let asked = limb.tip.lerp(target, weight);
    let Some(along) = (asked - limb.root).try_normalize() else {
        return still;
    };
    // As long as it may be held, and as short as it folds.
    let whole = upper_length + lower_length;
    let longest = whole * bend.straightest.clamp(0.0, 1.0);
    let soft = whole * bend.soft.clamp(0.0, bend.straightest);
    let folded = std::f32::consts::PI - bend.most;
    let shortest = (upper_length * upper_length + lower_length * lower_length
        - 2.0 * upper_length * lower_length * folded.cos())
    .max(0.0)
    .sqrt();
    let mut distance = limb.root.distance(asked);
    if distance > soft && longest - soft > 1e-6 {
        // Past where it gives way the length goes on to the longest
        // with a slope that starts at one and dies away.
        let room = longest - soft;
        distance = soft + room * (1.0 - (-(distance - soft) / room).exp());
    }
    let distance = distance.clamp(shortest.min(longest), longest);
    let tip = limb.root + along * distance;

    // The side the middle joint is on: the pole's, as far as the weight;
    // where the pole lies along the limb, the side it is on already.
    let now = square_to(along, limb.mid - limb.root);
    let wanted = square_to(along, pole);
    let side = match (now, wanted) {
        (Some(now), Some(wanted)) => square_to(along, now.lerp(wanted, weight)).unwrap_or(wanted),
        (Some(side), None) | (None, Some(side)) => side,
        (None, None) => along.any_orthonormal_vector(),
    };
    // The angle at the root between the line to the target and the
    // upper bone, by the law of cosines.
    let cos = ((upper_length * upper_length + distance * distance - lower_length * lower_length)
        / (2.0 * upper_length * distance))
        .clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    let mid = limb.root + (along * cos + side * sin) * upper_length;

    let upper = Quat::from_rotation_arc(
        (limb.mid - limb.root) / upper_length,
        (mid - limb.root) / upper_length,
    );
    let carried = upper * (limb.tip - limb.mid) / lower_length;
    let lower = Quat::from_rotation_arc(carried, (tip - mid).normalize_or(carried));
    Solved {
        upper,
        lower,
        mid,
        tip,
        short: tip.distance(asked),
    }
}

/// Bends a limb of a pose (the joint it hangs from, its middle joint and
/// its end) so that its end is at `target`, in the character's own
/// space. The pole is a direction in that space. Nothing where the pose
/// has not the joints.
pub fn reach(
    joints: &mut impl Joints,
    [root, mid, tip]: [Bone; 3],
    target: Vec3,
    pole: Vec3,
    bend: Bend,
    weight: f32,
) -> Option<Solved> {
    let limb = Limb {
        root: joints.position(root)?,
        mid: joints.position(mid)?,
        tip: joints.position(tip)?,
    };
    let solved = solve(limb, target, pole, bend, weight);
    joints.turn(root, solved.upper)?;
    joints.turn(mid, solved.lower)?;
    Some(solved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::{bench, skeleton::Side};

    /// A leg and an arm of each body, in metres: thigh and calf, upper
    /// arm and forearm, as the files have them (the male of handoff 11b
    /// and the female of stage 10).
    const LIMBS: [(&str, f32, f32); 4] = [
        ("male leg", 0.443, 0.412),
        ("female leg", 0.402, 0.374),
        ("male arm", 0.283, 0.262),
        ("female arm", 0.257, 0.238),
    ];

    fn hanging(upper: f32, lower: f32) -> Limb {
        // A little bent, forward, as a limb at rest is.
        let root = Vec3::new(0.1, 1.0, 0.0);
        let mid = root + Vec3::new(0.0, -0.98, 0.2).normalize() * upper;
        Limb {
            root,
            mid,
            tip: mid + Vec3::new(0.0, -0.98, -0.2).normalize() * lower,
        }
    }

    /// The limb after the two turns: as a skeleton would carry it.
    fn turned(limb: Limb, solved: &Solved) -> Limb {
        let mid = limb.root + solved.upper * (limb.mid - limb.root);
        Limb {
            root: limb.root,
            mid,
            tip: mid + solved.lower * (solved.upper * (limb.tip - limb.mid)),
        }
    }

    #[test]
    fn a_target_in_reach_is_reached_with_the_bones_as_long_as_they_were() {
        for (name, upper, lower) in LIMBS {
            let limb = hanging(upper, lower);
            let whole = upper + lower;
            for (at, pole) in [
                (Vec3::new(0.1, 1.0 - whole * 0.8, 0.1), Vec3::Z),
                (Vec3::new(0.3, 1.0 - whole * 0.5, 0.3), Vec3::Z),
                (Vec3::new(-0.1, 1.0 + whole * 0.3, whole * 0.6), Vec3::NEG_Y),
                (
                    Vec3::new(0.1 + whole * 0.4, 1.0, -0.1),
                    Vec3::new(1.0, -1.0, 0.0),
                ),
            ] {
                let solved = solve(limb, at, pole, Bend::KNEE, 1.0);
                assert!(
                    solved.short < 1e-5,
                    "{name}: {} short of {at}",
                    solved.short
                );
                let posed = turned(limb, &solved);
                assert!(posed.tip.distance(at) < 1e-4, "{name}: {}", posed.tip);
                assert!(posed.mid.distance(solved.mid) < 1e-4, "{name}");
                assert!((posed.root.distance(posed.mid) - upper).abs() < 1e-5);
                assert!((posed.mid.distance(posed.tip) - lower).abs() < 1e-5);
                // The middle joint is on the pole's side of the line.
                let along = (at - limb.root).normalize();
                let side = square_to(along, posed.mid - limb.root).unwrap();
                assert!(side.dot(square_to(along, pole).unwrap()) > 0.999, "{name}");
                // The same question has the same answer.
                assert_eq!(solved, solve(limb, at, pole, Bend::KNEE, 1.0));
            }
        }
    }

    #[test]
    fn a_target_out_of_reach_is_pointed_at_and_not_reached() {
        for (name, upper, lower) in LIMBS {
            let limb = hanging(upper, lower);
            let whole = upper + lower;
            let far = limb.root + Vec3::new(0.3, -1.0, 0.4).normalize() * whole * 1.5;
            let solved = solve(limb, far, Vec3::Z, Bend::KNEE, 1.0);
            let posed = turned(limb, &solved);
            let length = posed.root.distance(posed.tip);
            assert!(
                (length - whole * Bend::KNEE.straightest).abs() < 1e-4,
                "{name}"
            );
            assert!(
                (solved.short - (whole * 1.5 - length)).abs() < 1e-4,
                "{name}"
            );
            let aim = (posed.tip - limb.root).normalize();
            assert!(aim.dot((far - limb.root).normalize()) > 0.9999, "{name}");
            assert!((posed.mid.distance(posed.tip) - lower).abs() < 1e-5);

            // Nearer than it folds: the joint stops at its limit.
            let near = limb.root + Vec3::new(0.0, -0.02, 0.01);
            for bend in [Bend::KNEE, Bend::ELBOW] {
                let solved = solve(limb, near, Vec3::Z, bend, 1.0);
                let posed = turned(limb, &solved);
                let folded = (posed.root - posed.mid).angle_between(posed.tip - posed.mid);
                let from_straight = std::f32::consts::PI - folded;
                assert!(
                    (from_straight - bend.most).abs() < 1e-3,
                    "{name}: {from_straight}"
                );
                assert!(solved.short > 0.01);
            }
        }
    }

    /// Handoff 12c. An arm gives way before it is straight: a target
    /// drawn away from the shoulder is followed exactly while the arm
    /// is bent, then by less and less, with no step in how fast the
    /// hand goes, and never past the longest the arm is held.
    #[test]
    fn an_arm_comes_to_its_length_softly() {
        for (name, upper, lower) in &LIMBS[2..] {
            let limb = hanging(*upper, *lower);
            let whole = upper + lower;
            let out = Vec3::new(0.2, -0.3, 1.0).normalize();
            let length = |share: f32| {
                let solved = solve(
                    limb,
                    limb.root + out * whole * share,
                    Vec3::NEG_Y,
                    Bend::ELBOW,
                    1.0,
                );
                (solved.tip.distance(limb.root), solved.short)
            };
            let (mut last, _) = length(0.8);
            let mut last_step = 0.005 * whole;
            for step in 1..=80 {
                let share = 0.8 + 0.005 * step as f32;
                let (now, short) = length(share);
                let moved = now - last;
                if share <= Bend::ELBOW.soft {
                    assert!(short < 1e-5, "{name} at {share}: {short} short");
                }
                assert!(now <= whole * Bend::ELBOW.straightest + 1e-5, "{name}");
                // Always further, and by no more than the step before:
                // the hand slows, it does not stop.
                assert!(moved > 0.0 || share > 1.1, "{name} at {share}");
                assert!(moved <= last_step + 1e-5, "{name} at {share}: a jolt");
                (last, last_step) = (now, moved.max(0.0));
            }
            // At 99% of the arm's length the hand is a few millimetres
            // behind, not at the stop.
            let (_, short) = length(0.99);
            assert!(short > 0.002 && short < 0.012, "{name}: {short}");
        }
    }

    #[test]
    fn a_weight_blends_from_the_pose_to_the_target() {
        for (name, upper, lower) in LIMBS {
            let limb = hanging(upper, lower);
            let at = Vec3::new(0.25, 1.0 - (upper + lower) * 0.6, 0.25);
            let none = solve(limb, at, Vec3::Z, Bend::KNEE, 0.0);
            assert_eq!(turned(limb, &none), limb, "{name}");
            let mut last = 0.0;
            for step in 1..=10 {
                let weight = step as f32 / 10.0;
                let posed = turned(limb, &solve(limb, at, Vec3::X, Bend::KNEE, weight));
                let wanted = limb.tip.lerp(at, weight);
                assert!(posed.tip.distance(wanted) < 1e-4, "{name} at {weight}");
                // It moves evenly: no jump anywhere on the way.
                let moved = posed.tip.distance(limb.tip);
                assert!(moved > last && moved - last < limb.tip.distance(at) * 0.11);
                last = moved;
            }
        }
    }

    /// On the bodies themselves: a foot lifted onto a step and a hand
    /// put out in front, from the standing pose, with the knee and elbow
    /// kept where the clip has them pointing.
    #[test]
    fn the_bodies_limbs_reach() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        for (name, body) in &bodies {
            for side in [Side::Left, Side::Right] {
                let mut pose = clips.pose(body, "idle", 0.0);
                let leg = [Bone::Thigh(side), Bone::Calf(side), Bone::Foot(side)];
                let ankle = pose.position(leg[2]).unwrap();
                // Standing, the leg is all but straight and the little it
                // is bent says nothing of where the knee goes: forward.
                let knee = Vec3::Z;
                let step = ankle + Vec3::new(0.0, 0.2, 0.1);
                let solved = reach(&mut pose, leg, step, knee, Bend::KNEE, 1.0).unwrap();
                assert!(solved.short < 1e-4, "{name}");
                let at = pose.position(leg[2]).unwrap();
                assert!(at.distance(step) < 1e-3, "{name}: the foot is at {at}");
                // The knee went forward, not to the side.
                let bent = pose.position(leg[1]).unwrap();
                assert!(
                    bent.z > ankle.z && (bent.x - ankle.x).abs() < 0.08,
                    "{name}: {bent}"
                );

                let arm = [Bone::UpperArm(side), Bone::LowerArm(side), Bone::Hand(side)];
                let shoulder = pose.position(arm[0]).unwrap();
                let out = shoulder + Vec3::new(0.0, -0.1, 0.4);
                let solved = reach(&mut pose, arm, out, Vec3::NEG_Y, Bend::ELBOW, 1.0).unwrap();
                assert!(solved.short < 1e-4, "{name}");
                let at = pose.position(arm[2]).unwrap();
                assert!(at.distance(out) < 1e-3, "{name}: the hand is at {at}");
                assert!(pose.position(arm[1]).unwrap().y < shoulder.y, "{name}");
                // Further than the arm: not reached, and not stretched.
                let far = shoulder + Vec3::Z * 1.2;
                let before = pose.position(arm[1]).unwrap().distance(shoulder);
                let solved = reach(&mut pose, arm, far, Vec3::NEG_Y, Bend::ELBOW, 1.0).unwrap();
                assert!(solved.short > 0.4, "{name}");
                let after = pose.position(arm[1]).unwrap().distance(shoulder);
                assert!((before - after).abs() < 1e-4, "{name}");
            }
        }
    }
}
