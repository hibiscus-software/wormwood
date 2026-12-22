/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Which clips play, how strongly and how fast, for a speed, a direction
//! and a stance. Nothing here touches the world: these are the sums the
//! driver applies.
//!
//! The rule throughout is that feet do not slide. A stride clip has one
//! speed at which its feet hold the ground (`ClipInfo::speed`). Slower
//! than the slowest stride, the stride is mixed with standing still, which
//! shortens the step. Between two strides (walk and jog, jog and sprint)
//! the two are mixed so that the mix's own step length over its own step
//! time is the speed asked for. Only past the fastest stride is a clip
//! played faster than it was made.

use bevy::prelude::*;

use super::clips::{ClipId, ClipSet};

/// One clip's part in a pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    pub clip: ClipId,
    pub weight: f32,
}

/// A mix of stride clips that are in step with each other.
#[derive(Clone, Debug, Default)]
pub struct Stride {
    pub shares: Vec<Share>,
    /// Strides a second: how fast the shared phase advances.
    pub cadence: f32,
    /// How much of the pose is moving (the rest stands still), 0 to 1.
    pub moving: f32,
}

/// The two directions of `count` evenly spaced ones that a heading lies
/// between, with their weights. `velocity` is x left, y forward.
pub fn directions(velocity: Vec2, count: usize) -> [(usize, f32); 2] {
    if velocity.length_squared() < 1e-8 {
        return [(0, 1.0), (1, 0.0)];
    }
    let turn = velocity
        .x
        .atan2(velocity.y)
        .rem_euclid(std::f32::consts::TAU);
    let place = turn / std::f32::consts::TAU * count as f32;
    let first = place.floor() as usize % count;
    let share = place.fract();
    [(first, 1.0 - share), ((first + 1) % count, share)]
}

/// A set of strides in every direction, mixed for a heading: its speed,
/// the length of its cycle and the clips with their weights.
struct Gait {
    speed: f32,
    duration: f32,
    clips: [Share; 2],
}

fn gait(set: &ClipSet, clips: &[ClipId], velocity: Vec2, scale: f32) -> Gait {
    let [(a, wa), (b, wb)] = directions(velocity, clips.len());
    let (ia, ib) = (set.info(clips[a]), set.info(clips[b]));
    Gait {
        speed: (ia.speed() * wa + ib.speed() * wb) * scale,
        duration: ia.duration * wa + ib.duration * wb,
        clips: [
            Share {
                clip: clips[a],
                weight: wa,
            },
            Share {
                clip: clips[b],
                weight: wb,
            },
        ],
    }
}

/// How much of the faster of two gaits makes their mix move at `speed`
/// without sliding: the mix's step is the mix of the steps, its time the
/// mix of the times.
fn between(slow: &Gait, fast: &Gait, speed: f32) -> f32 {
    let (step_slow, step_fast) = (slow.speed * slow.duration, fast.speed * fast.duration);
    let divisor = (step_fast - step_slow) - speed * (fast.duration - slow.duration);
    if divisor.abs() < 1e-6 {
        return 0.0;
    }
    ((speed * slow.duration - step_slow) / divisor).clamp(0.0, 1.0)
}

fn push(shares: &mut Vec<Share>, clips: &[Share], weight: f32) {
    for share in clips {
        let weight = share.weight * weight;
        if weight > 0.0 {
            shares.push(Share {
                clip: share.clip,
                weight,
            });
        }
    }
}

/// Standing: still, walking, jogging, and sprinting when heading forward.
/// `scale` is the body's leg length over the reference body's.
pub fn standing(set: &ClipSet, velocity: Vec2, scale: f32) -> Stride {
    let speed = velocity.length();
    let walk = gait(set, &set.walk, velocity, scale);
    let jog = gait(set, &set.jog, velocity, scale);
    let mut shares = Vec::with_capacity(6);
    if speed <= walk.speed {
        let moving = speed / walk.speed;
        shares.push(Share {
            clip: set.idle,
            weight: 1.0 - moving,
        });
        push(&mut shares, &walk.clips, moving);
        return Stride {
            shares,
            cadence: 1.0 / walk.duration,
            moving,
        };
    }
    if speed <= jog.speed {
        let fast = between(&walk, &jog, speed);
        push(&mut shares, &walk.clips, 1.0 - fast);
        push(&mut shares, &jog.clips, fast);
        return Stride {
            shares,
            cadence: 1.0 / (walk.duration + (jog.duration - walk.duration) * fast),
            moving: 1.0,
        };
    }
    // Faster than the jog. Only forward is there a sprint to go to; any
    // other way the jog is played faster.
    let sprint_info = set.info(set.sprint);
    let forward = directions(velocity, 8)
        .iter()
        .filter(|(direction, _)| *direction == 0)
        .map(|(_, weight)| *weight)
        .sum::<f32>();
    let sprint = Gait {
        speed: sprint_info.speed() * scale,
        duration: sprint_info.duration,
        clips: [
            Share {
                clip: set.sprint,
                weight: 1.0,
            },
            Share {
                clip: set.sprint,
                weight: 0.0,
            },
        ],
    };
    let fast = between(&jog, &sprint, speed) * forward;
    push(&mut shares, &jog.clips, 1.0 - fast);
    push(&mut shares, &sprint.clips, fast);
    let duration = jog.duration + (sprint.duration - jog.duration) * fast;
    let natural = (jog.speed * jog.duration * (1.0 - fast) + sprint.speed * sprint.duration * fast)
        / duration;
    Stride {
        shares,
        cadence: (speed / natural).max(1.0) / duration,
        moving: 1.0,
    }
}

/// One still clip and one set of strides: still below the stride's speed,
/// the stride played faster above it. Crouched and prone movement.
pub fn single(
    set: &ClipSet,
    still: ClipId,
    strides: &[ClipId],
    velocity: Vec2,
    scale: f32,
) -> Stride {
    let speed = velocity.length();
    let stride = gait(set, strides, velocity, scale);
    let moving = (speed / stride.speed).min(1.0);
    let mut shares = vec![Share {
        clip: still,
        weight: 1.0 - moving,
    }];
    push(&mut shares, &stride.clips, moving);
    shares.retain(|share| share.weight > 0.0);
    Stride {
        shares,
        cadence: (speed / stride.speed).max(1.0) / stride.duration,
        moving,
    }
}

/// Smooth step from 0 to 1.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weight_of(stride: &Stride, clip: ClipId) -> f32 {
        stride
            .shares
            .iter()
            .filter(|share| share.clip == clip)
            .map(|share| share.weight)
            .sum()
    }

    /// The speed a mix of in-step clips moves at with its feet still: its
    /// step length times its cadence.
    fn ground_speed(set: &ClipSet, stride: &Stride) -> f32 {
        let step: f32 = stride
            .shares
            .iter()
            .map(|share| set.info(share.clip).travel.length() * share.weight)
            .sum();
        step * stride.cadence
    }

    #[test]
    fn headings_pick_their_neighbours() {
        assert_eq!(directions(Vec2::Y, 8), [(0, 1.0), (1, 0.0)]);
        let [(a, wa), (b, wb)] = directions(Vec2::new(1.0, 0.0), 8);
        assert_eq!((a, b), (2, 3));
        assert!((wa - 1.0).abs() < 1e-5 && wb.abs() < 1e-5);
        let [(a, wa), (b, wb)] = directions(Vec2::new(-1.0, 1.0), 8);
        assert_eq!((a, b), (7, 0));
        assert!((wa - 1.0).abs() < 1e-4 && wb.abs() < 1e-4);
        let [(a, _), (b, _)] = directions(Vec2::new(-1.0, 0.0), 4);
        assert_eq!((a, b), (3, 0));
    }

    /// At every speed and heading the mix's own step and cadence give the
    /// speed asked for: the feet do not slide.
    #[test]
    fn feet_hold_the_ground_at_every_speed() {
        let set = ClipSet::from_repository();
        for heading in 0..16 {
            let turn = heading as f32 / 16.0 * std::f32::consts::TAU;
            let way = Vec2::new(turn.sin(), turn.cos());
            for tenth in 1..=90 {
                let speed = tenth as f32 * 0.1;
                let stride = standing(&set, way * speed, 1.0);
                let total: f32 = stride.shares.iter().map(|share| share.weight).sum();
                assert!((total - 1.0).abs() < 1e-4, "weights sum to {total}");
                let moved = ground_speed(&set, &stride);
                assert!(
                    (moved - speed).abs() < 0.02 * speed.max(1.0),
                    "heading {heading}, {speed} m/s: the feet move {moved} m/s"
                );
            }
            for tenth in 1..=20 {
                let speed = tenth as f32 * 0.1;
                let stride = single(&set, set.crouch_idle, &set.crouch_walk, way * speed, 1.0);
                let moved = ground_speed(&set, &stride);
                assert!(
                    (moved - speed).abs() < 0.02,
                    "crouched, heading {heading}, {speed} m/s: the feet move {moved} m/s"
                );
            }
        }
    }

    #[test]
    fn standing_still_is_all_idle_and_sprint_is_forward_only() {
        let set = ClipSet::from_repository();
        let still = standing(&set, Vec2::ZERO, 1.0);
        assert_eq!(weight_of(&still, set.idle), 1.0);
        assert_eq!(still.moving, 0.0);
        let forward = standing(&set, Vec2::Y * 8.0, 1.0);
        assert!(weight_of(&forward, set.sprint) > 0.5);
        let sideways = standing(&set, Vec2::X * 8.0, 1.0);
        assert_eq!(weight_of(&sideways, set.sprint), 0.0);
    }

    /// A body with shorter legs takes shorter steps: the same speed needs
    /// more of the faster clip.
    #[test]
    fn shorter_legs_step_shorter() {
        let set = ClipSet::from_repository();
        let tall = standing(&set, Vec2::Y * 3.0, 1.0);
        let short = standing(&set, Vec2::Y * 3.0, 0.9);
        assert!(weight_of(&short, set.jog[0]) > weight_of(&tall, set.jog[0]));
    }
}
