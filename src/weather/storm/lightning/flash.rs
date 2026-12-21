/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! One lightning flash: where it is and how its light runs in time.
//!
//! A flash is a handful of strokes over a few tenths of a second. What a
//! stroke gives off is known as energy, not as a brightness: a first
//! return stroke radiates about 3.7e5 J between 0.4 and 1.1 µm, most of it
//! within a millisecond (Guo & Krider 1982). At roughly 100 lm/W for that
//! spectrum and spread over the whole sphere that is 2.9e6 cd·s. A frame
//! is far longer than the stroke, so what a frame shows is the energy that
//! fell into it divided by its length, which [`Flash::candela_at`] gives:
//! about 1.8e8 cd for the frame of a first stroke at 60 Hz, or 180 lx on
//! the ground a kilometre away.

use bevy::prelude::*;

/// Luminous energy of a median first return stroke, cd·s.
pub const FIRST_STROKE: f32 = 2.9e6;
/// Later return strokes of a flash, relative to the first: lower currents
/// down a channel that is already there (Guo & Krider: a fifth of the
/// peak power).
const LATER_STROKES: (f32, f32) = (0.12, 0.45);
/// A stroke's light: this share in the return stroke itself, the rest in
/// the glow of the channel after it, and how fast each fades, seconds.
const STROKE_SHARE: f32 = 0.7;
const STROKE_DECAY: f32 = 0.0015;
const GLOW_DECAY: f32 = 0.03;
/// Some strokes are followed by a continuing current that keeps the
/// channel lit for tens of milliseconds.
const CONTINUING_CHANCE: f32 = 0.25;
const CONTINUING_DECAY: f32 = 0.12;
/// Return strokes of a ground flash: the chance of one more after each
/// (3 to 4 on average), at most this many, and the time between them,
/// seconds.
const MORE_STROKES: f32 = 0.7;
const MAX_STROKES: usize = 9;
const STROKE_INTERVAL: (f32, f32) = (0.035, 0.11);
/// An in-cloud flash: its pulses, how long it lasts (seconds), the energy
/// of a pulse relative to a first return stroke, and how fast a pulse
/// fades, seconds.
const CLOUD_PULSES: (usize, usize) = (4, 11);
const CLOUD_DURATION: (f32, f32) = (0.2, 0.6);
const CLOUD_PULSE: (f32, f32) = (0.04, 0.3);
const CLOUD_DECAY: (f32, f32) = (0.008, 0.03);
/// A flash is kept this long after its last stroke, seconds.
const AFTERGLOW: f32 = 0.4;

/// Where a flash runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashKind {
    /// Inside the cloud: the sky lights up, no channel is seen.
    InCloud,
    /// From the cloud to the ground.
    Ground,
}

/// One surge of current in a flash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// Seconds after the flash began.
    pub at: f32,
    /// Luminous energy, cd·s.
    pub energy: f32,
    /// Share of it in the fast part, and the two decay times, seconds.
    pub fast: f32,
    pub fast_decay: f32,
    pub slow_decay: f32,
}

impl Stroke {
    /// Share of the stroke's light given off between `from` and `to`
    /// seconds after the flash began.
    fn share(&self, from: f32, to: f32) -> f32 {
        let (a, b) = ((from - self.at).max(0.0), (to - self.at).max(0.0));
        if b <= a {
            return 0.0;
        }
        let part = |decay: f32| (-a / decay).exp() - (-b / decay).exp();
        self.fast * part(self.fast_decay) + (1.0 - self.fast) * part(self.slow_decay)
    }
}

/// A lightning flash.
#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    pub kind: FlashKind,
    /// Where the light comes from: the middle of an in-cloud discharge, or
    /// where a ground flash's channel leaves the cloud (world space).
    pub source: Vec3,
    /// Where a ground flash strikes; under the source for one in the
    /// cloud.
    pub ground: Vec3,
    /// Length of the discharge inside the cloud, metres (how long the
    /// thunder rolls).
    pub reach: f32,
    pub strokes: Vec<Stroke>,
    /// Makes every flash its own (channel shape, thunder takes).
    pub seed: u32,
    /// Seconds since it began.
    pub age: f32,
}

/// A stream of numbers in [0, 1) from a seed.
pub struct Rolls(u64);

impl Rolls {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
    }

    pub fn next(&mut self) -> f32 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn span(&mut self, range: (f32, f32)) -> f32 {
        range.0 + (range.1 - range.0) * self.next()
    }

    /// A factor spread log-normally round 1: `spread` is the standard
    /// deviation of its natural logarithm.
    pub fn log_normal(&mut self, spread: f32) -> f32 {
        // Sum of four uniforms: near enough to normal, bounded.
        let sum: f32 = (0..4).map(|_| self.next()).sum();
        ((sum - 2.0) * 3.0_f32.sqrt() * spread).exp()
    }
}

impl Flash {
    /// A ground flash from `source` at the cloud base to `ground`, as
    /// strong as `strength` median flashes.
    pub fn ground(source: Vec3, ground: Vec3, reach: f32, strength: f32, seed: u32) -> Self {
        let mut rolls = Rolls::new(u64::from(seed));
        let first = FIRST_STROKE * strength * rolls.log_normal(0.5);
        let mut strokes = vec![Self::return_stroke(0.0, first, &mut rolls)];
        let mut at = 0.0;
        while strokes.len() < MAX_STROKES && rolls.next() < MORE_STROKES {
            at += rolls.span(STROKE_INTERVAL);
            let energy = first * rolls.span(LATER_STROKES);
            strokes.push(Self::return_stroke(at, energy, &mut rolls));
        }
        Self {
            kind: FlashKind::Ground,
            source,
            ground,
            reach,
            strokes,
            seed,
            age: 0.0,
        }
    }

    fn return_stroke(at: f32, energy: f32, rolls: &mut Rolls) -> Stroke {
        let continuing = rolls.next() < CONTINUING_CHANCE;
        Stroke {
            at,
            energy,
            fast: STROKE_SHARE,
            fast_decay: STROKE_DECAY,
            slow_decay: if continuing {
                CONTINUING_DECAY
            } else {
                GLOW_DECAY
            },
        }
    }

    /// A flash inside the cloud round `source`, above `ground`.
    pub fn in_cloud(source: Vec3, ground: Vec3, reach: f32, strength: f32, seed: u32) -> Self {
        let mut rolls = Rolls::new(u64::from(seed));
        let count =
            CLOUD_PULSES.0 + (rolls.next() * (CLOUD_PULSES.1 - CLOUD_PULSES.0 + 1) as f32) as usize;
        let duration = rolls.span(CLOUD_DURATION);
        let mut strokes: Vec<Stroke> = (0..count)
            .map(|i| Stroke {
                // The first pulse starts the flash.
                at: if i == 0 { 0.0 } else { duration * rolls.next() },
                energy: FIRST_STROKE * strength * rolls.span(CLOUD_PULSE) * rolls.log_normal(0.4),
                fast: 0.5,
                fast_decay: rolls.span(CLOUD_DECAY),
                slow_decay: 2.0 * CLOUD_DECAY.1,
            })
            .collect();
        strokes.sort_by(|a, b| a.at.total_cmp(&b.at));
        Self {
            kind: FlashKind::InCloud,
            source,
            ground,
            reach,
            strokes,
            seed,
            age: 0.0,
        }
    }

    /// Seconds from its start to its last stroke.
    pub fn duration(&self) -> f32 {
        self.strokes.last().map_or(0.0, |stroke| stroke.at)
    }

    /// Whether its light is gone, when it is shown averaged over
    /// `window` seconds.
    pub fn over(&self, window: f32) -> bool {
        self.age > self.duration() + AFTERGLOW + window.max(0.0)
    }

    /// Luminous energy given off between two ages, cd·s.
    pub fn energy(&self, from: f32, to: f32) -> f32 {
        self.strokes
            .iter()
            .map(|stroke| stroke.energy * stroke.share(from, to))
            .sum()
    }

    /// Mean luminous intensity over the `seconds` up to the age `age`,
    /// cd: what a frame of that length shows.
    pub fn candela_at(&self, age: f32, seconds: f32) -> f32 {
        let seconds = seconds.max(1e-4);
        self.energy(age - seconds, age) / seconds
    }

    /// The same for the first stroke alone (the one that lights the
    /// branches of a ground flash).
    pub fn first_candela_at(&self, age: f32, seconds: f32) -> f32 {
        let seconds = seconds.max(1e-4);
        self.strokes.first().map_or(0.0, |stroke| {
            stroke.energy * stroke.share(age - seconds, age)
        }) / seconds
    }

    /// All its light, cd·s.
    #[cfg(test)]
    pub fn total_energy(&self) -> f32 {
        self.strokes.iter().map(|stroke| stroke.energy).sum()
    }

    /// Distance from a place to the nearest part of the flash, metres:
    /// what the first thunder travels.
    pub fn distance(&self, at: Vec3) -> f32 {
        self.nearest(at).distance(at)
    }

    /// The part of the flash nearest to a place.
    pub fn nearest(&self, at: Vec3) -> Vec3 {
        match self.kind {
            FlashKind::InCloud => self.source,
            FlashKind::Ground => {
                // The channel, taken as straight.
                let along = self.source - self.ground;
                let t = ((at - self.ground).dot(along) / along.length_squared().max(1e-6))
                    .clamp(0.0, 1.0);
                self.ground + along * t
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bolt(seed: u32) -> Flash {
        Flash::ground(
            Vec3::new(300.0, 900.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            4000.0,
            1.0,
            seed,
        )
    }

    #[test]
    fn a_frame_shows_the_energy_that_fell_into_it() {
        let mut flash = bolt(7);
        // Whatever the frame rate, the frames add up to all the light.
        for hz in [30.0_f32, 60.0, 144.0] {
            let dt = 1.0 / hz;
            let mut sum = 0.0;
            flash.age = 0.0;
            while !flash.over(0.0) {
                flash.age += dt;
                sum += flash.candela_at(flash.age, dt) * dt;
            }
            let all = flash.total_energy();
            assert!((sum - all).abs() < 0.02 * all, "{hz}: {sum} of {all}");
        }
        // The first frame at 60 Hz holds most of the first stroke: of the
        // order of 1e8 cd.
        let peak = flash.candela_at(1.0 / 60.0, 1.0 / 60.0);
        assert!((2e7..2e9).contains(&peak), "{peak}");
    }

    #[test]
    fn no_two_flashes_alike() {
        let mut counts = std::collections::BTreeSet::new();
        let mut mean = 0.0;
        for seed in 0..200 {
            let flash = bolt(seed);
            assert!((1..=MAX_STROKES).contains(&flash.strokes.len()));
            assert!(flash.duration() < 1.0);
            // Later strokes are weaker than the first.
            let first = flash.strokes[0].energy;
            assert!(flash.strokes.iter().skip(1).all(|s| s.energy < first));
            counts.insert(flash.strokes.len());
            mean += flash.strokes.len() as f32 / 200.0;
        }
        assert!(counts.len() >= 6, "{counts:?}");
        assert!((2.5..4.5).contains(&mean), "{mean}");
        assert_ne!(bolt(1), bolt(2));
        assert_eq!(bolt(3), bolt(3));
    }

    #[test]
    fn a_cloud_flash_flickers() {
        let flash = Flash::in_cloud(Vec3::new(0.0, 5000.0, 0.0), Vec3::ZERO, 5000.0, 1.0, 11);
        assert!(flash.strokes.len() >= CLOUD_PULSES.0);
        assert!((0.0..=CLOUD_DURATION.1).contains(&flash.duration()));
        assert_eq!(flash.strokes[0].at, 0.0);
        assert_eq!(flash.distance(Vec3::ZERO), 5000.0);
    }

    #[test]
    fn thunder_comes_from_the_nearest_part_of_the_channel() {
        let flash = bolt(5);
        // At the strike point: no distance. Far off: about the horizontal
        // distance.
        assert!(flash.distance(Vec3::ZERO) < 1e-3);
        let far = flash.distance(Vec3::new(-3000.0, 0.0, 0.0));
        assert!((far - 3000.0).abs() < 1.0, "{far}");
    }

    #[test]
    fn rolls_are_uniform() {
        let mut rolls = Rolls::new(42);
        let n = 4000;
        let mean: f32 = (0..n).map(|_| rolls.next()).sum::<f32>() / n as f32;
        assert!((mean - 0.5).abs() < 0.03, "{mean}");
        let spread: f32 = (0..n).map(|_| rolls.log_normal(0.5).ln()).sum::<f32>() / n as f32;
        assert!(spread.abs() < 0.05, "{spread}");
    }
}
