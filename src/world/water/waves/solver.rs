/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Shallow water on a square grid: the depth of the water in every cell
//! and its velocity through every face between two cells.
//!
//! One step moves the velocities (what the water carries with it, the
//! slope of the surface, the bed's friction, the pull back to the river's
//! own current), then the water (what crosses each face, never more than
//! the cell it leaves holds). A face is shut where the higher surface of
//! its two cells does not reach over the higher bed, which is all there
//! is to wetting and drying.
//!
//! The method is the one WateryJS's beach solver uses (staggered grid,
//! upwind momentum, friction solved implicitly, outflow limited to the
//! cell's content, an edge that lets waves leave); the code is our own.
//! See `docs/decisions/0045-shallow-water.md`.

use bevy::math::Vec2;

/// Gravity, m/s².
pub const G: f32 = 9.81;
/// A face with less water over it than this is shut, metres.
pub const DRY: f32 = 1.0e-3;
/// The bed of a cell that holds no water and never will, metres over
/// the still level.
pub const WALL: f32 = 100.0;

/// What the water is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// The bed's friction (quadratic), and the drag of a thin film
    /// (laminar, m²/s).
    pub friction: f32,
    pub film: f32,
    /// No face runs faster than this, m/s.
    pub max_speed: f32,
    /// How fast a face is pulled back to the river's own current, 1/s.
    pub restore: f32,
    /// Foam: the convergence over which the water breaks (1/s), how fast
    /// foam is made past it, and how long it lasts, seconds.
    pub breaking: f32,
    pub foaming: f32,
    pub foam_life: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            friction: 0.004,
            film: 1.0e-5,
            max_speed: 6.0,
            restore: 0.25,
            breaking: 0.55,
            foaming: 1.1,
            foam_life: 5.0,
        }
    }
}

/// The water of a square window of `n` by `n` cells.
#[derive(Clone, Debug)]
pub struct Grid {
    pub n: usize,
    /// The edge of a cell, metres.
    pub cell: f32,
    /// Whether waves leave through the window's edges (the river) or
    /// are thrown back by them (a basin).
    pub open: bool,
    pub tuning: Tuning,
    /// Per cell: the bed against the still level (negative under water),
    /// the depth of the water, and the foam on it (0 to 1.5).
    pub bed: Vec<f32>,
    pub depth: Vec<f32>,
    pub foam: Vec<f32>,
    /// The velocity through the faces across X: `(n + 1) * n`, face
    /// `z * (n + 1) + x` lying between cells `x - 1` and `x` of row `z`.
    pub u: Vec<f32>,
    /// The velocity through the faces across Z: `n * (n + 1)`, face
    /// `z * n + x` lying between rows `z - 1` and `z` of column `x`.
    pub w: Vec<f32>,
    /// The river's own current through the same faces.
    pub u_rest: Vec<f32>,
    pub w_rest: Vec<f32>,
    // Scratch: the velocities being made, and the flow through each face.
    u_next: Vec<f32>,
    w_next: Vec<f32>,
    flow_u: Vec<f32>,
    flow_w: Vec<f32>,
    scale: Vec<f32>,
}

impl Grid {
    /// A dry window: every cell a wall until its bed is set.
    pub fn new(n: usize, cell: f32, open: bool) -> Self {
        Self {
            n,
            cell,
            open,
            tuning: Tuning::default(),
            bed: vec![WALL; n * n],
            depth: vec![0.0; n * n],
            foam: vec![0.0; n * n],
            u: vec![0.0; (n + 1) * n],
            w: vec![0.0; n * (n + 1)],
            u_rest: vec![0.0; (n + 1) * n],
            w_rest: vec![0.0; n * (n + 1)],
            u_next: vec![0.0; (n + 1) * n],
            w_next: vec![0.0; n * (n + 1)],
            flow_u: vec![0.0; (n + 1) * n],
            flow_w: vec![0.0; n * (n + 1)],
            scale: vec![1.0; n * n],
        }
    }

    /// The surface of a cell against the still level, metres.
    #[cfg_attr(not(test), expect(dead_code, reason = "what the tests measure"))]
    pub fn surface(&self, x: usize, z: usize) -> f32 {
        let i = z * self.n + x;
        self.bed[i] + self.depth[i]
    }

    /// The water in the window, m³.
    #[cfg_attr(not(test), expect(dead_code, reason = "what the tests measure"))]
    pub fn volume(&self) -> f64 {
        let area = f64::from(self.cell * self.cell);
        self.depth.iter().map(|d| f64::from(*d) * area).sum()
    }

    /// The longest step at which the waves of the deepest water here
    /// stay stable, seconds, with a tenth to spare: a wave may cross no
    /// more than 1/sqrt(2) of a cell in a step.
    #[cfg_attr(not(test), expect(dead_code, reason = "what the tests measure"))]
    pub fn safe_step(&self) -> f32 {
        let deepest = self.depth.iter().copied().fold(0.0, f32::max);
        0.9 * std::f32::consts::FRAC_1_SQRT_2 * self.cell / (G * deepest).sqrt().max(1.0e-3)
    }

    /// One step of `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        self.momentum(dt);
        self.continuity(dt);
    }

    /// The water over a face between two cells: none unless the higher
    /// surface reaches over the higher bed.
    fn over(&self, a: usize, b: usize) -> f32 {
        let (bed_a, bed_b) = (self.bed[a], self.bed[b]);
        (bed_a + self.depth[a]).max(bed_b + self.depth[b]) - bed_a.max(bed_b)
    }

    /// The new velocity of one face. `v` is its own, `back` and `ahead`
    /// its neighbours along itself, `low` and `high` its neighbours to
    /// either side, `cross` the water's speed across it, `fall` the rise
    /// of the surface over it and `over` the water on it.
    #[expect(clippy::too_many_arguments, reason = "the faces round one face")]
    fn moved(
        &self,
        dt: f32,
        v: f32,
        (back, ahead): (f32, f32),
        (low, high): (f32, f32),
        cross: f32,
        rise: f32,
        rest: f32,
        over: f32,
    ) -> f32 {
        let tuning = &self.tuning;
        let inv = 1.0 / self.cell;
        // What the water carries: from upstream, along and across.
        let along = if v > 0.0 { v - back } else { ahead - v };
        let across = if cross > 0.0 { v - low } else { high - v };
        let pushed = v + dt
            * (-(v * along + cross * across) * inv - G * rise * inv + tuning.restore * (rest - v));
        // The bed holds it back, the more the thinner the water.
        let speed = (pushed * pushed + cross * cross).sqrt();
        let held = 1.0 + dt * (tuning.friction * speed / over + tuning.film / (over * over));
        (pushed / held).clamp(-tuning.max_speed, tuning.max_speed)
    }

    fn momentum(&mut self, dt: f32) {
        let n = self.n;
        let row = n + 1;
        // Faces across X.
        for z in 0..n {
            for x in 1..n {
                let (a, b) = (z * n + x - 1, z * n + x);
                let f = z * row + x;
                let over = self.over(a, b);
                if over <= DRY {
                    self.u_next[f] = 0.0;
                    continue;
                }
                let v = self.u[f];
                let cross = 0.25
                    * (self.w[z * n + x - 1]
                        + self.w[z * n + x]
                        + self.w[(z + 1) * n + x - 1]
                        + self.w[(z + 1) * n + x]);
                let low = if z > 0 { self.u[f - row] } else { v };
                let high = if z + 1 < n { self.u[f + row] } else { v };
                let rise = self.bed[b] + self.depth[b] - self.bed[a] - self.depth[a];
                self.u_next[f] = self.moved(
                    dt,
                    v,
                    (self.u[f - 1], self.u[f + 1]),
                    (low, high),
                    cross,
                    rise,
                    self.u_rest[f],
                    over,
                );
            }
            // The window's two edges.
            self.u_next[z * row] = self.edge(z * n, self.u_rest[z * row], -1.0);
            self.u_next[z * row + n] = self.edge(z * n + n - 1, self.u_rest[z * row + n], 1.0);
        }
        // Faces across Z.
        for z in 1..n {
            for x in 0..n {
                let (a, b) = ((z - 1) * n + x, z * n + x);
                let f = z * n + x;
                let over = self.over(a, b);
                if over <= DRY {
                    self.w_next[f] = 0.0;
                    continue;
                }
                let v = self.w[f];
                let cross = 0.25
                    * (self.u[(z - 1) * row + x]
                        + self.u[(z - 1) * row + x + 1]
                        + self.u[z * row + x]
                        + self.u[z * row + x + 1]);
                let low = if x > 0 { self.w[f - 1] } else { v };
                let high = if x + 1 < n { self.w[f + 1] } else { v };
                let rise = self.bed[b] + self.depth[b] - self.bed[a] - self.depth[a];
                self.w_next[f] = self.moved(
                    dt,
                    v,
                    (self.w[f - n], self.w[f + n]),
                    (low, high),
                    cross,
                    rise,
                    self.w_rest[f],
                    over,
                );
            }
        }
        for x in 0..n {
            self.w_next[x] = self.edge(x, self.w_rest[x], -1.0);
            self.w_next[n * n + x] = self.edge((n - 1) * n + x, self.w_rest[n * n + x], 1.0);
        }
        std::mem::swap(&mut self.u, &mut self.u_next);
        std::mem::swap(&mut self.w, &mut self.w_next);
    }

    /// The velocity through a face on the window's edge, whose one cell
    /// is `inside`; `out` is +1 where the face's own direction leaves
    /// the window. A wave that reaches it goes on out at its own speed:
    /// the water runs out by as much as the surface stands over the
    /// still level, and in by as much as it stands under.
    fn edge(&self, inside: usize, rest: f32, out: f32) -> f32 {
        if !self.open {
            return 0.0;
        }
        let still = -self.bed[inside];
        if still < 0.05 || self.depth[inside] <= DRY {
            return 0.0;
        }
        let raised = self.depth[inside] - still;
        let v = rest + out * (G / still).sqrt() * raised;
        v.clamp(-self.tuning.max_speed, self.tuning.max_speed)
    }

    fn continuity(&mut self, dt: f32) {
        let n = self.n;
        let row = n + 1;
        // What crosses each face in a second, m²/s: the velocity times
        // the water of the cell it leaves, no more than stands over the
        // face.
        for z in 0..n {
            for x in 0..=n {
                let f = z * row + x;
                let v = self.u[f];
                self.flow_u[f] = if x == 0 {
                    v * self.depth[z * n]
                } else if x == n {
                    v * self.depth[z * n + n - 1]
                } else {
                    let (a, b) = (z * n + x - 1, z * n + x);
                    let from = if v > 0.0 { a } else { b };
                    v * self.depth[from].min(self.over(a, b).max(0.0))
                };
            }
        }
        for z in 0..=n {
            for x in 0..n {
                let f = z * n + x;
                let v = self.w[f];
                self.flow_w[f] = if z == 0 {
                    v * self.depth[x]
                } else if z == n {
                    v * self.depth[(n - 1) * n + x]
                } else {
                    let (a, b) = ((z - 1) * n + x, z * n + x);
                    let from = if v > 0.0 { a } else { b };
                    v * self.depth[from].min(self.over(a, b).max(0.0))
                };
            }
        }
        // No cell gives more than it holds.
        let rate = dt / self.cell;
        for z in 0..n {
            for x in 0..n {
                let i = z * n + x;
                let leaving = (self.flow_u[z * row + x + 1].max(0.0)
                    + (-self.flow_u[z * row + x]).max(0.0)
                    + self.flow_w[(z + 1) * n + x].max(0.0)
                    + (-self.flow_w[z * n + x]).max(0.0))
                    * rate;
                self.scale[i] = if leaving > self.depth[i] {
                    self.depth[i] / leaving
                } else {
                    1.0
                };
            }
        }
        for z in 0..n {
            for x in 0..=n {
                let f = z * row + x;
                // The cell the water leaves; none beyond the edge.
                let from = if self.flow_u[f] > 0.0 {
                    (x > 0).then(|| z * n + x - 1)
                } else {
                    (x < n).then(|| z * n + x)
                };
                if let Some(from) = from {
                    let s = self.scale[from];
                    if s < 1.0 {
                        self.flow_u[f] *= s;
                        self.u[f] *= s;
                    }
                }
            }
        }
        for z in 0..=n {
            for x in 0..n {
                let f = z * n + x;
                let from = if self.flow_w[f] > 0.0 {
                    (z > 0).then(|| (z - 1) * n + x)
                } else {
                    (z < n).then(|| z * n + x)
                };
                if let Some(from) = from {
                    let s = self.scale[from];
                    if s < 1.0 {
                        self.flow_w[f] *= s;
                        self.w[f] *= s;
                    }
                }
            }
        }
        let tuning = self.tuning;
        let fade = (-dt / tuning.foam_life).exp();
        for z in 0..n {
            for x in 0..n {
                let i = z * n + x;
                let gain = self.flow_u[z * row + x] - self.flow_u[z * row + x + 1]
                    + self.flow_w[z * n + x]
                    - self.flow_w[(z + 1) * n + x];
                let depth = (self.depth[i] + gain * rate).max(0.0);
                self.depth[i] = depth;
                // Where the water runs together faster than it can rise,
                // it breaks.
                let closing = -(self.u[z * row + x + 1] - self.u[z * row + x]
                    + self.w[(z + 1) * n + x]
                    - self.w[z * n + x])
                    / self.cell;
                let mut foam = self.foam[i] * fade;
                if closing > tuning.breaking && depth > 0.02 {
                    foam += dt * tuning.foaming * (closing - tuning.breaking);
                }
                self.foam[i] = if depth > DRY { foam.min(1.5) } else { 0.0 };
            }
        }
    }

    /// A body in the water at `at` (in cells from the window's corner),
    /// `radius` cells across, moving at `velocity` m/s: the water round
    /// it is dragged along with it, by `grip` of the difference
    /// (0 to 1), and thrown outward at `splash` m/s (a body falling in).
    pub fn disturb(&mut self, at: Vec2, radius: f32, velocity: Vec2, grip: f32, splash: f32) {
        let n = self.n as i32;
        let row = self.n + 1;
        let reach = radius.ceil() as i32 + 1;
        let centre = (at.x.floor() as i32, at.y.floor() as i32);
        let weight = |p: Vec2| {
            let d = (p - at).length() / radius.max(1.0e-3);
            let w = (1.0 - d * d).max(0.0);
            (w * w, (p - at).normalize_or_zero())
        };
        for z in (centre.1 - reach).max(0)..(centre.1 + reach + 1).min(n) {
            for x in (centre.0 - reach).max(1)..(centre.0 + reach + 1).min(n) {
                let (x, z) = (x as usize, z as usize);
                if self.over(z * self.n + x - 1, z * self.n + x) <= DRY {
                    continue;
                }
                let (w, away) = weight(Vec2::new(x as f32, z as f32 + 0.5));
                let f = z * row + x;
                self.u[f] += (velocity.x - self.u[f]) * (grip * w).min(1.0) + splash * w * away.x;
            }
        }
        for z in (centre.1 - reach).max(1)..(centre.1 + reach + 1).min(n) {
            for x in (centre.0 - reach).max(0)..(centre.0 + reach + 1).min(n) {
                let (x, z) = (x as usize, z as usize);
                if self.over((z - 1) * self.n + x, z * self.n + x) <= DRY {
                    continue;
                }
                let (w, away) = weight(Vec2::new(x as f32 + 0.5, z as f32));
                let f = z * self.n + x;
                self.w[f] += (velocity.y - self.w[f]) * (grip * w).min(1.0) + splash * w * away.y;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// A basin with an uneven bed, wholly under water, with banks along
    /// two sides.
    fn basin(n: usize) -> Grid {
        let mut grid = Grid::new(n, 0.3, false);
        for z in 0..n {
            for x in 0..n {
                let (fx, fz) = (x as f32 / n as f32, z as f32 / n as f32);
                // A bank at each end of X, 0.4 m over the water.
                let bank = if !(0.1..0.9).contains(&fx) { 0.4 } else { -3.0 };
                let bed: f32 = bank + 0.8 * (7.0 * fx).sin() * (5.0 * fz).cos().abs();
                grid.bed[z * n + x] = bed;
                grid.depth[z * n + x] = (-bed).max(0.0);
            }
        }
        grid
    }

    /// Still water over any bed stays still.
    #[test]
    fn a_lake_at_rest_stays_at_rest() {
        let mut grid = basin(48);
        let before = grid.depth.clone();
        for _ in 0..1000 {
            grid.step(DT);
        }
        let moved = grid
            .depth
            .iter()
            .zip(&before)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(moved < 1.0e-5, "the depth moved by {moved}");
        assert!(grid.u.iter().chain(&grid.w).all(|v| v.abs() < 1.0e-5));
    }

    /// A heap of water spreads, loses nothing, never goes under zero,
    /// stays bounded and dies down; the banks stay dry.
    #[test]
    fn a_heap_of_water_spreads_and_is_kept() {
        let n = 64;
        let mut grid = basin(n);
        for z in 28..36 {
            for x in 28..36 {
                grid.depth[z * n + x] += 0.3;
            }
        }
        let volume = grid.volume();
        let mut highest = 0.0f32;
        for step in 0..3000 {
            grid.step(DT);
            assert!(grid.depth.iter().all(|d| *d >= 0.0 && d.is_finite()));
            if step > 60 {
                for z in 0..n {
                    for x in 8..56 {
                        highest = highest.max(grid.surface(x, z));
                    }
                }
            }
        }
        let lost = ((grid.volume() - volume) / volume).abs();
        assert!(lost < 1.0e-4, "volume changed by {lost}");
        assert!(highest < 0.3, "the water rose to {highest}");
        // After 50 s the basin is all but level again: the heap, spread
        // over the basin, would raise it 5 mm.
        let (lo, hi) = (0..n)
            .flat_map(|z| (10..54).map(move |x| (x, z)))
            .map(|(x, z)| grid.surface(x, z))
            .fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(s), hi.max(s)));
        assert!(hi - lo < 0.02, "still {lo} to {hi}");
        // The banks, 0.4 m up, were never reached.
        for z in 0..n {
            assert_eq!(grid.depth[z * n + 2], 0.0);
            assert_eq!(grid.depth[z * n + n - 3], 0.0);
        }
    }

    /// The same heap in a window with open edges: the waves leave, and
    /// the water comes back to its level.
    #[test]
    fn waves_leave_an_open_window() {
        let n = 64;
        let mut grid = Grid::new(n, 0.3, true);
        grid.bed.fill(-2.0);
        grid.depth.fill(2.0);
        for z in 28..36 {
            for x in 28..36 {
                grid.depth[z * n + x] += 0.2;
            }
        }
        // The wave crosses the 10 m to the edge in a little over 2 s.
        for _ in 0..600 {
            grid.step(DT);
        }
        let off = grid
            .depth
            .iter()
            .map(|d| (d - 2.0).abs())
            .fold(0.0, f32::max);
        assert!(off < 0.01, "after 10 s the surface is still {off} off");
    }

    /// What happens on the left of a mirrored basin happens on the right.
    #[test]
    fn the_water_knows_no_left_or_right() {
        let n = 40;
        let flat = |grid: &mut Grid| {
            grid.bed.fill(-1.5);
            grid.depth.fill(1.5);
        };
        let (mut one, mut other) = (Grid::new(n, 0.3, false), Grid::new(n, 0.3, false));
        flat(&mut one);
        flat(&mut other);
        one.depth[20 * n + 8] += 0.2;
        other.depth[20 * n + n - 1 - 8] += 0.2;
        for _ in 0..200 {
            one.step(DT);
            other.step(DT);
        }
        for z in 0..n {
            for x in 0..n {
                let (a, b) = (one.depth[z * n + x], other.depth[z * n + n - 1 - x]);
                assert!((a - b).abs() < 1.0e-4, "{a} against {b} at {x}, {z}");
            }
        }
    }

    /// The river's deepest water at the game's step: a chequered surface,
    /// the pattern a step too long would feed, dies away.
    #[test]
    fn the_deepest_water_is_stable_at_the_games_step() {
        let n = 32;
        let mut grid = Grid::new(n, 0.3, false);
        grid.bed.fill(-7.5);
        for z in 0..n {
            for x in 0..n {
                grid.depth[z * n + x] = 7.5 + if (x + z) % 2 == 0 { 0.01 } else { -0.01 };
            }
        }
        assert!(grid.safe_step() >= DT, "safe step {}", grid.safe_step());
        for _ in 0..600 {
            grid.step(DT);
        }
        let rough = (0..n * n - 1)
            .map(|i| (grid.depth[i] - grid.depth[i + 1]).abs())
            .fold(0.0, f32::max);
        // They began 0.02 apart; 7.5 m of water has little friction
        // to take them down, but they must not grow.
        assert!(rough < 0.015, "the chequers stand at {rough}");
    }

    /// A body wading through still water leaves a wake, and drags the
    /// water under it along.
    #[test]
    fn a_wading_body_moves_the_water() {
        let n = 64;
        let mut grid = Grid::new(n, 0.3, true);
        grid.bed.fill(-1.0);
        grid.depth.fill(1.0);
        let volume = grid.volume();
        for step in 0..120 {
            let at = Vec2::new(16.0 + step as f32 * DT * 1.5 / 0.3, 32.0);
            grid.disturb(at, 1.5, Vec2::new(1.5, 0.0), 8.0 * DT, 0.0);
            grid.step(DT);
        }
        // 2 s at 1.5 m/s: the body is 3 m (10 cells) on.
        let ahead = grid.u[32 * 65 + 27];
        assert!(ahead > 0.3, "the water at the body runs at {ahead}");
        let raised = grid
            .depth
            .iter()
            .map(|d| (d - 1.0).abs())
            .fold(0.0, f32::max);
        assert!((0.005..0.5).contains(&raised), "the wake stands {raised}");
        assert!(((grid.volume() - volume) / volume).abs() < 0.01);
    }
}
