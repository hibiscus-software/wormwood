/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Fitting a pack's shoulder straps to the body that wears it.
//!
//! A pack scene has its back panel at its origin, the bag behind it
//! (`+z`) and its straps in front (`-z`), looped round a chest that is
//! not this body's. Scaling the loops cannot make them lie on a shoulder
//! and a chest they were not shaped for, so they are wrapped instead.
//!
//! Seen from the side, each strap runs round the torso. Round a point
//! in the middle of the torso, the body's surface is some distance away
//! in every direction ([`Surface`]), and so is the inside of the strap.
//! Each strap vertex is moved along its direction from that point by the
//! difference, so the inside of the strap comes to lie a finger's width
//! off the shirt, over the shoulder and down the chest, and the strap
//! keeps its thickness. The move comes in over the first centimetres
//! from the back panel, where the strap is sewn to the bag.
//!
//! The body is taken in the pose it was bound in, with the pack where
//! its mount is in that pose.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::super::model::PackFit;

/// Directions round the torso the surface is known in.
const TURNS: usize = 72;
/// Strips across the body, each this wide, from this far to one side.
const STRIP: f32 = 0.015;
const STRIPS: usize = 40;
const SIDE: f32 = STRIP * STRIPS as f32 * 0.5;
/// The part of the body about the pack that is looked at, metres up and
/// down from the pack's origin.
const SPAN: f32 = 0.45;
/// How far above the pack's origin the middle of a strap's loop is.
const MIDDLE_UP: f32 = 0.02;
/// The strap is fully moved this far in front of the back panel, and
/// not at all nearer than `SEWN`.
const SEWN: f32 = 0.01;
const FREE: f32 = 0.06;
/// A strap is never pushed further out than this, where the body's
/// surface is near enough to be the torso's side, front or shoulder.
const MOST_OUT: f32 = 0.08;
/// Further than this from the middle the direction runs down the inside
/// of the torso and there is no surface to lie on: there a strap is
/// pushed out no more than `LEAST_OUT`.
const TORSO: f32 = 0.22;
const LEAST_OUT: f32 = 0.015;

/// How far the body's surface is from the middle of the torso, in each
/// direction round it and each strip across it, in the pack's space.
pub struct Surface {
    middle: Vec2,
    /// `[strip][turn]`, metres; `None` where the body is not.
    body: Vec<[Option<f32>; TURNS]>,
}

fn turn_of(at: Vec2) -> f32 {
    (at.y.atan2(at.x) + PI) / TAU * TURNS as f32
}

fn strip_of(x: f32) -> Option<usize> {
    let strip = ((x + SIDE) / STRIP).floor();
    (strip >= 0.0 && strip < STRIPS as f32).then_some(strip as usize)
}

/// The value between the two directions either side of `turn`.
fn between(row: &[Option<f32>; TURNS], turn: f32) -> Option<f32> {
    let turn = turn - 0.5;
    let low = turn.floor();
    let share = turn - low;
    let a = row[(low as isize).rem_euclid(TURNS as isize) as usize];
    let b = row[(low as isize + 1).rem_euclid(TURNS as isize) as usize];
    match (a, b) {
        (Some(a), Some(b)) => Some(a + (b - a) * share),
        (one, other) => one.or(other),
    }
}

/// Evens a row out: each direction the mean of itself and its
/// neighbours.
fn evened(row: &[Option<f32>; TURNS]) -> [Option<f32>; TURNS] {
    let mut out = [None; TURNS];
    for (turn, slot) in out.iter_mut().enumerate() {
        let near = [TURNS - 1, 0, 1].map(|step| row[(turn + step) % TURNS]);
        let known: Vec<f32> = near.into_iter().flatten().collect();
        if row[turn].is_some() {
            *slot = Some(known.iter().sum::<f32>() / known.len() as f32);
        }
    }
    out
}

impl Surface {
    /// From the points of the body's surface, in the pack's space.
    pub fn new(points: &[Vec3]) -> Option<Self> {
        // The middle of the torso, front to back, at the loop's height.
        let (mut front, mut back) = (f32::MAX, f32::MIN);
        for point in points {
            if (point.y - MIDDLE_UP).abs() < 0.05 && point.x.abs() < 0.15 {
                front = front.min(point.z);
                back = back.max(point.z);
            }
        }
        if front >= back {
            return None;
        }
        let middle = Vec2::new((front + back) * 0.5, MIDDLE_UP);
        let mut body = vec![[None::<f32>; TURNS]; STRIPS];
        for point in points {
            if point.y.abs() > SPAN {
                continue;
            }
            let Some(strip) = strip_of(point.x) else {
                continue;
            };
            let from = Vec2::new(point.z, point.y) - middle;
            let turn = (turn_of(from) as usize).min(TURNS - 1);
            let slot = &mut body[strip][turn];
            *slot = Some(slot.map_or(from.length(), |far| far.max(from.length())));
        }
        // A strap is three strips wide: it lies on the highest of them.
        let narrow = body.clone();
        for (strip, row) in body.iter_mut().enumerate() {
            for (turn, slot) in row.iter_mut().enumerate() {
                let low = strip.saturating_sub(1);
                let high = (strip + 1).min(STRIPS - 1);
                *slot = (low..=high)
                    .filter_map(|near| narrow[near][turn])
                    .reduce(f32::max);
            }
            *row = evened(row);
        }
        Some(Self { middle, body })
    }

    /// The body's surface in a direction, in the strip at `x` or the
    /// nearest one toward the middle of the body that has any there.
    fn body_at(&self, x: f32, turn: f32) -> Option<f32> {
        let strip = strip_of(x)?;
        let inward: Vec<usize> = if strip >= STRIPS / 2 {
            (STRIPS / 2..=strip).rev().collect()
        } else {
            (strip..STRIPS / 2).collect()
        };
        inward
            .into_iter()
            .find_map(|strip| between(&self.body[strip], turn))
    }

    /// Fits the straps among `positions` (a pack's mesh, in its own
    /// space) to the body.
    pub fn fit(&self, fit: PackFit, positions: &mut [[f32; 3]]) {
        let free = |z: f32| ((-z - SEWN) / (FREE - SEWN)).clamp(0.0, 1.0);
        // The straps come in to the width of the shoulders first.
        for position in positions.iter_mut() {
            position[0] *= 1.0 + (fit.strap_width - 1.0) * free(position[2]);
        }
        // The inside of each strap, left and right, in each direction,
        // and how far to one side the strap runs there.
        let mut inside = [[None::<f32>; TURNS]; 2];
        let mut across = [[(0.0_f32, 0_u32); TURNS]; 2];
        for position in positions.iter() {
            if free(position[2]) <= 0.0 {
                continue;
            }
            let from = Vec2::new(position[2], position[1]) - self.middle;
            let turn = (turn_of(from) as usize).min(TURNS - 1);
            let side = usize::from(position[0] >= 0.0);
            let slot = &mut inside[side][turn];
            *slot = Some(slot.map_or(from.length(), |near| near.min(from.length())));
            across[side][turn].0 += position[0];
            across[side][turn].1 += 1;
        }
        // Each stretch of strap moves as one piece, by what brings its
        // inside onto the body under its middle: moved point by point, a
        // buckle or a fold would be crushed flat.
        let mut moves = [[None::<f32>; TURNS]; 2];
        for side in 0..2 {
            for turn in 0..TURNS {
                let (sum, count) = across[side][turn];
                let Some(strap) = inside[side][turn] else {
                    continue;
                };
                let body = self.body_at(sum / count as f32, turn as f32 + 0.5);
                moves[side][turn] = body.map(|body| {
                    let most = if body > TORSO { LEAST_OUT } else { MOST_OUT };
                    (body + fit.strap_clearance - strap).min(most)
                });
            }
            // Evened twice, so the move changes gently along the strap.
            moves[side] = evened(&evened(&moves[side]));
        }
        for position in positions.iter_mut() {
            let share = free(position[2]);
            if share <= 0.0 {
                continue;
            }
            let from = Vec2::new(position[2], position[1]) - self.middle;
            let side = usize::from(position[0] >= 0.0);
            let Some(out) = between(&moves[side], turn_of(from)) else {
                continue;
            };
            let to = self.middle + from.normalize_or_zero() * (from.length() + out * share);
            position[2] = to.x;
            position[1] = to.y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body that is a cylinder lying across, 0.1 m in radius, behind a
    /// strap that loops 0.16 m out from the same middle.
    #[test]
    fn a_loose_loop_is_drawn_onto_the_body() {
        let middle = Vec2::new(-0.1, MIDDLE_UP);
        let ring = |radius: f32, x: f32| {
            (0..720).map(move |step| {
                let turn = step as f32 / 720.0 * TAU;
                Vec3::new(
                    x,
                    middle.y + radius * turn.sin(),
                    middle.x + radius * turn.cos(),
                )
            })
        };
        let body: Vec<Vec3> = (-12..=12)
            .flat_map(|strip| ring(0.1, strip as f32 * 0.01))
            .collect();
        let surface = Surface::new(&body).expect("there is a body");
        let mut strap: Vec<[f32; 3]> = ring(0.16, 0.1)
            .chain(ring(0.165, 0.1))
            .map(|point| point.to_array())
            .collect();
        let fit = PackFit {
            strap_clearance: 0.005,
            ..PackFit::default()
        };
        let made = strap.clone();
        surface.fit(fit, &mut strap);
        for ([_, y, z], [_, _, made_z]) in strap.into_iter().zip(made) {
            let from = (Vec2::new(z, y) - middle).length();
            let z = made_z;
            if z < -FREE {
                // Free of the bag: the inside lies 5 mm off the body and
                // the outside 5 mm further.
                assert!((0.103..0.113).contains(&from), "{from} at z {z}");
            } else if z >= -SEWN {
                assert!((0.159..0.166).contains(&from), "{from} at z {z}");
            }
        }
    }
}
