/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The shape of a ground flash's channel.
//!
//! A stepped leader comes down from the cloud in steps of some tens of
//! metres, each turning a little from the last (photographs give a mean
//! change of direction of about 16° between stretches of 5 to 70 m,
//! whatever the scale: Hill 1968), and forks on the way. The fork that
//! reaches the ground becomes the channel of the return strokes; the
//! others stop in the air and light up with the first stroke only.
//!
//! [`Channel::grow`] walks that: a main channel pulled more and more
//! towards the strike point, branches that leave it downwards and outwards
//! and fade towards their tips, branches of branches, and on every step a
//! smaller zigzag. Everything comes from the flash's seed, so no two are
//! alike and each one is the same every frame.

use bevy::prelude::*;

use super::super::flash::Rolls;

/// Length of a leader step, metres.
const STEP: (f32, f32) = (28.0, 75.0);
/// How much of a step's direction is chance: the main channel and the
/// branches (which wander more).
const WANDER: f32 = 0.3;
const BRANCH_WANDER: f32 = 0.55;
/// Pull of the strike point on the main channel, far above it and close
/// to it.
const PULL: (f32, f32) = (0.25, 1.6);
/// Each step is broken into this many pieces, each moved sideways by up
/// to this share of the step.
const PIECES: usize = 3;
const ZIGZAG: f32 = 0.055;
/// Chance of a branch at a step of the main channel (none in the last
/// part of the way down), and of a branch at a step of a branch.
const BRANCH_CHANCE: f32 = 0.2;
const NO_BRANCH_BELOW: f32 = 0.12;
const TWIG_CHANCE: f32 = 0.07;
/// A branch leaves at this angle from its parent, radians.
const BRANCH_ANGLE: (f32, f32) = (0.3, 1.0);
/// A branch is this long, as a share of the way its parent still has to
/// go, and at least and at most, metres.
const BRANCH_LENGTH: (f32, f32) = (0.25, 0.9);
const BRANCH_METRES: (f32, f32) = (50.0, 600.0);
/// Light of a branch where it leaves relative to the channel that bears
/// it, and at its tip relative to where it leaves.
const BRANCH_LIGHT: (f32, f32) = (0.16, 0.42);
const TIP_LIGHT: f32 = 0.12;
/// Branches pull downwards this much.
const BRANCH_FALL: f32 = 0.3;
/// Most pieces a channel is given.
pub const MAX_PIECES: usize = 1600;

/// One straight piece of a channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub from: Vec3,
    pub to: Vec3,
    /// Light per metre relative to the main channel.
    pub light: f32,
    /// A branch: lit by the first stroke only.
    pub branch: bool,
}

/// A ground flash's channel: the main channel from the cloud to the
/// ground first, then its branches.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub pieces: Vec<Piece>,
    /// Length of the main channel, metres.
    pub length: f32,
}

/// A unit vector, uniform on the sphere.
fn any_direction(rolls: &mut Rolls) -> Vec3 {
    let z = 2.0 * rolls.next() - 1.0;
    let angle = std::f32::consts::TAU * rolls.next();
    let r = (1.0 - z * z).max(0.0).sqrt();
    Vec3::new(r * angle.cos(), z, r * angle.sin())
}

impl Channel {
    /// The channel from `source` (where it leaves the cloud) to `ground`.
    pub fn grow(source: Vec3, ground: Vec3, seed: u32) -> Self {
        let mut rolls = Rolls::new(u64::from(seed) ^ 0x0C4A_77E1);
        let mut channel = Self {
            pieces: Vec::new(),
            length: 0.0,
        };
        let whole = source.distance(ground).max(1.0);
        // The main channel, noting where branches leave it.
        let mut forks = Vec::new();
        let mut at = source;
        let mut heading = (ground - source).normalize_or(Vec3::NEG_Y);
        loop {
            let left = at.distance(ground);
            let step = rolls.span(STEP);
            if left <= 1.2 * step || channel.pieces.len() + PIECES > MAX_PIECES / 2 {
                channel.zigzag(at, ground, 1.0, 1.0, false, &mut rolls);
                break;
            }
            let near = 1.0 - (left / whole).clamp(0.0, 1.0);
            let pull = PULL.0 + (PULL.1 - PULL.0) * near * near;
            let towards = (ground - at) / left;
            heading = (heading + towards * pull + any_direction(&mut rolls) * WANDER)
                .normalize_or(towards);
            let next = at + heading * step;
            channel.zigzag(at, next, 1.0, 1.0, false, &mut rolls);
            if left / whole > NO_BRANCH_BELOW && rolls.next() < BRANCH_CHANCE {
                forks.push((next, heading, left));
            }
            at = next;
        }
        channel.length = channel
            .pieces
            .iter()
            .map(|piece| piece.from.distance(piece.to))
            .sum();
        for (from, heading, left) in forks {
            let light = rolls.span(BRANCH_LIGHT);
            channel.branch(from, heading, left, light, ground.y, 1, &mut rolls);
        }
        channel
    }

    /// One step from `from` to `to`, in pieces that zigzag, its light
    /// going from `light_from` to `light_to`.
    fn zigzag(
        &mut self,
        from: Vec3,
        to: Vec3,
        light_from: f32,
        light_to: f32,
        branch: bool,
        rolls: &mut Rolls,
    ) {
        let step = from.distance(to);
        let mut previous = from;
        for i in 1..=PIECES {
            let t = i as f32 / PIECES as f32;
            let mut point = from.lerp(to, t);
            if i < PIECES {
                point += any_direction(rolls) * (ZIGZAG * step);
            }
            let light = light_from + (light_to - light_from) * (t - 0.5 / PIECES as f32);
            self.pieces.push(Piece {
                from: previous,
                to: point,
                light,
                branch,
            });
            previous = point;
        }
    }

    /// A branch leaving `from`, where its parent was heading `heading`
    /// with `left` metres to go.
    #[expect(clippy::too_many_arguments, reason = "one fork's state")]
    fn branch(
        &mut self,
        from: Vec3,
        heading: Vec3,
        left: f32,
        light: f32,
        floor: f32,
        depth: u32,
        rolls: &mut Rolls,
    ) {
        let length = (left * rolls.span(BRANCH_LENGTH)).clamp(BRANCH_METRES.0, BRANCH_METRES.1);
        // Turned away from the parent about any axis across it.
        let axis = heading
            .cross(any_direction(rolls))
            .try_normalize()
            .unwrap_or(Vec3::X);
        let mut heading = Quat::from_axis_angle(axis, rolls.span(BRANCH_ANGLE)) * heading;
        let mut at = from;
        let mut gone = 0.0;
        while gone < length && self.pieces.len() + PIECES <= MAX_PIECES {
            let step = rolls.span(STEP).min(length - gone + 1.0);
            heading = (heading + Vec3::NEG_Y * BRANCH_FALL + any_direction(rolls) * BRANCH_WANDER)
                .normalize_or(Vec3::NEG_Y);
            let mut next = at + heading * step;
            // A branch stops in the air.
            next.y = next.y.max(floor + 20.0);
            let fade = |gone: f32| light * (1.0 + (TIP_LIGHT - 1.0) * (gone / length).min(1.0));
            self.zigzag(at, next, fade(gone), fade(gone + step), true, rolls);
            gone += step;
            if depth < 2 && gone < 0.7 * length && rolls.next() < TWIG_CHANCE * 2.0 / depth as f32 {
                let twig = fade(gone) * rolls.span((0.4, 0.8));
                self.branch(next, heading, length - gone, twig, floor, depth + 1, rolls);
            }
            at = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grown(seed: u32) -> Channel {
        Channel::grow(
            Vec3::new(250.0, 900.0, -100.0),
            Vec3::new(0.0, 12.0, 0.0),
            seed,
        )
    }

    #[test]
    fn the_main_channel_joins_the_cloud_to_the_ground() {
        for seed in 0..50 {
            let channel = grown(seed);
            let main: Vec<&Piece> = channel.pieces.iter().filter(|p| !p.branch).collect();
            assert_eq!(main[0].from, Vec3::new(250.0, 900.0, -100.0));
            assert_eq!(main.last().unwrap().to, Vec3::new(0.0, 12.0, 0.0));
            // Unbroken.
            assert!(main.windows(2).all(|w| w[0].to == w[1].from));
            // Tortuous: longer than the straight line, but not lost.
            let straight = 923.0;
            assert!(
                channel.length > 1.03 * straight && channel.length < 2.0 * straight,
                "{seed}: {}",
                channel.length
            );
            assert!(channel.pieces.len() <= MAX_PIECES);
        }
    }

    #[test]
    fn branches_are_fainter_and_stop_in_the_air() {
        let mut branched = 0;
        for seed in 0..50 {
            let channel = grown(seed);
            let branches: Vec<&Piece> = channel.pieces.iter().filter(|p| p.branch).collect();
            branched += usize::from(!branches.is_empty());
            for piece in &branches {
                assert!(piece.light > 0.0 && piece.light < 0.5, "{}", piece.light);
                assert!(piece.to.y > 12.0);
            }
        }
        // Nearly every flash forks.
        assert!(branched >= 45, "{branched}");
    }

    #[test]
    fn no_two_alike() {
        assert_eq!(grown(4), grown(4));
        let (a, b) = (grown(4), grown(5));
        assert_ne!(a.pieces.len(), b.pieces.len());
        assert!((a.length - b.length).abs() > 1.0);
    }

    #[test]
    fn the_channel_turns_as_leaders_do() {
        // Mean change of direction between pieces of the main channel:
        // photographs give about 16 degrees.
        let mut sum = 0.0;
        let mut count = 0;
        for seed in 0..30 {
            let channel = grown(seed);
            let main: Vec<&Piece> = channel.pieces.iter().filter(|p| !p.branch).collect();
            for w in main.windows(2) {
                let a = (w[0].to - w[0].from).normalize();
                let b = (w[1].to - w[1].from).normalize();
                sum += a.dot(b).clamp(-1.0, 1.0).acos().to_degrees();
                count += 1;
            }
        }
        let mean = sum / count as f32;
        assert!((10.0..24.0).contains(&mean), "{mean}");
    }
}
