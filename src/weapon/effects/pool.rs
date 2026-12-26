/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The pool of textured quads the weapon effects are made of (handoff
//! W5): each has a life, a velocity and a place on a sheet of frames,
//! and there are never more than the pool holds: when it is full the
//! one nearest its end gives its place to a new one. No ECS here.

use bevy::prelude::*;

/// A sequence of numbers for what varies from one effect to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// The next number, 0 to 1.
    pub fn roll(&mut self) -> f32 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A number between two.
    pub fn between(&mut self, (from, to): (f32, f32)) -> f32 {
        from + (to - from) * self.roll()
    }

    /// One, `spread` more or less.
    pub fn about(&mut self, spread: f32) -> f32 {
        1.0 + (self.roll() * 2.0 - 1.0) * spread
    }

    /// One of `count`.
    pub fn pick(&mut self, count: u8) -> u8 {
        ((self.roll() * f32::from(count)) as u8).min(count.saturating_sub(1))
    }

    /// A direction within `spread` radians of `way`.
    pub fn cone(&mut self, way: Vec3, spread: f32) -> Vec3 {
        let (side, up) = way.any_orthonormal_pair();
        let off = (self.roll().sqrt() * spread).tan();
        let round = self.roll() * std::f32::consts::TAU;
        (way + (side * round.cos() + up * round.sin()) * off).normalize_or(way)
    }
}

/// How a quad is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Facing {
    /// Flat to whoever looks.
    Eye,
    /// From its place out along a line, turned about the line to
    /// whoever looks: a jet.
    Along(Vec3),
    /// Lying along the way it flies, its middle on its place: a spark.
    Flying,
    /// Standing upright on its place, the bottom of its cell there,
    /// turned about the upright to whoever looks: water thrown up.
    Standing,
}

/// Which frames of its sheet a quad shows: `first`, and over its life
/// the `frames - 1` after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frames {
    pub first: u8,
    pub frames: u8,
}

/// One quad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// Where it is and how it moves; in the space of `anchor` if it has
    /// one (a flash stays on its muzzle), else the world's.
    pub at: Vec3,
    pub velocity: Vec3,
    pub anchor: Option<Entity>,
    pub age: f32,
    pub life: f32,
    /// Metres across at first and at the end.
    pub size: (f32, f32),
    /// Its length over its width, for one that lies along a line.
    pub long: f32,
    pub facing: Facing,
    /// Radians it is turned in its own plane, and a second.
    pub roll: f32,
    pub spin: f32,
    /// Linear colour (a glow's is over 1), and how much of it shows.
    pub colour: Vec3,
    pub alpha: f32,
    /// The share of its life it comes in over; it goes out over the
    /// rest, as `(1 - t)^fade`.
    pub fade_in: f32,
    pub fade: f32,
    pub frames: Frames,
    /// How fast it takes the speed of the air, 1/s; metres a second
    /// squared it falls; the share of the wind it takes.
    pub drag: f32,
    pub gravity: f32,
    pub wind: f32,
    /// What made it, for whoever counts its quads by kind; nothing here
    /// reads it.
    pub tag: u8,
}

impl Default for Particle {
    fn default() -> Self {
        Self {
            at: Vec3::ZERO,
            velocity: Vec3::ZERO,
            anchor: None,
            age: 0.0,
            life: 1.0,
            size: (0.1, 0.1),
            long: 1.0,
            facing: Facing::Eye,
            roll: 0.0,
            spin: 0.0,
            colour: Vec3::ONE,
            alpha: 1.0,
            fade_in: 0.0,
            fade: 1.0,
            frames: Frames {
                first: 0,
                frames: 1,
            },
            drag: 0.0,
            gravity: 0.0,
            wind: 0.0,
            tag: 0,
        }
    }
}

impl Particle {
    /// The share of its life it has had.
    pub fn share(&self) -> f32 {
        (self.age / self.life.max(1e-6)).clamp(0.0, 1.0)
    }

    /// How wide it is now, metres.
    pub fn width(&self) -> f32 {
        // Fast at first: a puff opens and then drifts.
        let t = self.share();
        self.size.0 + (self.size.1 - self.size.0) * (1.0 - (1.0 - t) * (1.0 - t))
    }

    /// How much of it shows now.
    pub fn shows(&self) -> f32 {
        let t = self.share();
        let come = if self.fade_in > 0.0 {
            (t / self.fade_in).min(1.0)
        } else {
            1.0
        };
        self.alpha * come * (1.0 - t).max(0.0).powf(self.fade)
    }

    /// The cell of its sheet it shows now.
    pub fn cell(&self) -> u8 {
        let frames = self.frames.frames.max(1);
        let on = ((self.share() * f32::from(frames)) as u8).min(frames - 1);
        self.frames.first + on
    }
}

/// The quads of one sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Pool {
    list: Vec<Particle>,
    most: usize,
}

impl Pool {
    pub fn new(most: usize) -> Self {
        Self {
            list: Vec::with_capacity(most),
            most,
        }
    }

    pub fn most(&self) -> usize {
        self.most
    }

    pub fn live(&self) -> &[Particle] {
        &self.list
    }

    /// Adds one. A full pool gives it the place of the one that has had
    /// the most of its life.
    pub fn add(&mut self, particle: Particle) {
        if self.most == 0 {
            return;
        }
        if self.list.len() < self.most {
            self.list.push(particle);
            return;
        }
        let oldest = self
            .list
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.share().total_cmp(&b.1.share()))
            .map_or(0, |(index, _)| index);
        self.list[oldest] = particle;
    }

    /// Moves every one on by `dt` seconds in air that moves at `wind`,
    /// and takes out those whose life is over. A stopped clock moves
    /// nothing.
    pub fn step(&mut self, dt: f32, wind: Vec3) {
        if dt <= 0.0 {
            return;
        }
        self.list.retain_mut(|particle| {
            particle.age += dt;
            if particle.age >= particle.life {
                return false;
            }
            // One on an anchor is in the anchor's space: no air there.
            let air = if particle.anchor.is_some() {
                Vec3::ZERO
            } else {
                wind * particle.wind
            };
            if particle.drag > 0.0 {
                let taken = 1.0 - (-particle.drag * dt).exp();
                particle.velocity += (air - particle.velocity) * taken;
            }
            particle.velocity.y -= particle.gravity * dt;
            particle.at += particle.velocity * dt;
            particle.roll += particle.spin * dt;
            true
        });
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// Takes out those `keep` does not want.
    pub fn retain(&mut self, keep: impl FnMut(&Particle) -> bool) {
        self.list.retain(keep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pool never holds more than its size: the one nearest its end
    /// gives way.
    #[test]
    fn a_full_pool_reuses_the_oldest() {
        let mut pool = Pool::new(4);
        for index in 0..4 {
            pool.add(Particle {
                age: index as f32 * 0.1,
                life: 1.0,
                size: (index as f32, 0.0),
                ..default()
            });
        }
        pool.add(Particle {
            size: (9.0, 0.0),
            ..default()
        });
        assert_eq!(pool.live().len(), 4);
        let sizes: Vec<f32> = pool.live().iter().map(|p| p.size.0).collect();
        assert_eq!(sizes, [0.0, 1.0, 2.0, 9.0]);
        let mut none = Pool::new(0);
        none.add(Particle::default());
        assert!(none.live().is_empty());
    }

    /// Each lives its life and no longer, comes to the speed of the
    /// wind by its drag, falls by its weight, and stands still on a
    /// stopped clock; the same at any frame rate.
    #[test]
    fn particles_live_move_and_end() {
        let smoke = Particle {
            velocity: Vec3::new(0.0, 0.0, -2.0),
            life: 2.0,
            drag: 3.0,
            wind: 1.0,
            ..default()
        };
        let wind = Vec3::new(1.5, 0.0, 0.0);
        let after = |hz: f32, seconds: f32| {
            let mut pool = Pool::new(8);
            pool.add(smoke);
            for _ in 0..(seconds * hz).round() as usize {
                pool.step(1.0 / hz, wind);
            }
            pool
        };
        let at = |hz| after(hz, 1.5).live()[0];
        let sixty = at(60.0);
        // It has all but the wind's speed, and went forward about
        // 2/3 m on what it left with.
        assert!(
            (sixty.velocity - wind).length() < 0.05,
            "{}",
            sixty.velocity
        );
        assert!((sixty.at.z + 2.0 / 3.0).abs() < 0.03, "{}", sixty.at);
        for hz in [30.0, 144.0] {
            assert!((at(hz).at - sixty.at).length() < 0.03, "{hz}");
        }
        assert!(after(60.0, 2.1).live().is_empty());
        let mut pool = after(60.0, 1.0);
        let was = pool.clone();
        pool.step(0.0, wind);
        assert_eq!(pool, was);
        // One that falls.
        let mut pool = Pool::new(1);
        pool.add(Particle {
            gravity: 9.81,
            life: 2.0,
            ..default()
        });
        for _ in 0..120 {
            pool.step(1.0 / 120.0, wind);
        }
        assert!((pool.live()[0].at.y + 4.9).abs() < 0.1);
        assert_eq!(pool.live()[0].at.x, 0.0);
    }

    /// It opens, comes in and goes out, and plays its frames in order.
    #[test]
    fn a_particle_opens_fades_and_plays() {
        let mut particle = Particle {
            life: 1.0,
            size: (0.1, 0.5),
            alpha: 0.4,
            fade_in: 0.1,
            frames: Frames {
                first: 8,
                frames: 4,
            },
            ..default()
        };
        assert_eq!(
            (particle.width(), particle.shows(), particle.cell()),
            (0.1, 0.0, 8)
        );
        particle.age = 0.1;
        assert!((particle.shows() - 0.36).abs() < 1e-5);
        particle.age = 0.5;
        assert!((particle.width() - 0.4).abs() < 1e-5);
        assert_eq!(particle.cell(), 10);
        particle.age = 0.999;
        assert!(particle.shows() < 0.001);
        assert_eq!(particle.cell(), 11);
    }

    /// The dice give the same again from the same seed, stay in their
    /// ranges and keep a cone.
    #[test]
    fn the_dice_repeat() {
        let (mut a, mut b) = (Dice::new(5), Dice::new(5));
        let mut other = Dice::new(6);
        let mut differs = false;
        for _ in 0..200 {
            let roll = a.roll();
            assert_eq!(roll, b.roll());
            assert!((0.0..1.0).contains(&roll));
            differs |= roll != other.roll();
            assert!(a.pick(4) < 4);
            b.pick(4);
            let way = a.cone(Vec3::NEG_Z, 0.3);
            b.cone(Vec3::NEG_Z, 0.3);
            assert!(way.angle_between(Vec3::NEG_Z) <= 0.3 + 1e-4);
            assert!((0.7..=1.3).contains(&a.about(0.3)));
            b.about(0.3);
        }
        assert!(differs);
    }
}
