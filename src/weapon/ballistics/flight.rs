/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A bullet in the air (handoff W4): drag by the G7 standard, gravity,
//! no wind. No ECS in it.
//!
//! The drag of a bullet of ballistic coefficient `bc` (lb/in², as loads
//! are listed) at speed `v` slows it by
//! `π/8 · ρ · v² · Cd(v / c) / (bc · 703.07)` m/s², where `Cd` is the
//! standard projectile's coefficient at that Mach number and 703.07
//! turns lb/in² into kg/m².

use bevy::prelude::*;
use serde::Deserialize;

/// lb/in² in kg/m².
const LB_IN2: f32 = 703.069_6;

/// The air (`ballistics.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Air {
    /// kg/m³.
    pub density: f32,
    pub sound_ms: f32,
    pub gravity: f32,
}

/// A drag table: the standard projectile's coefficient by Mach number,
/// in rising order.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Drag(pub Vec<(f32, f32)>);

impl Drag {
    /// The coefficient at a Mach number, between the two entries it
    /// lies between.
    pub fn at(&self, mach: f32) -> f32 {
        let table = &self.0;
        let after = table.partition_point(|(at, _)| *at <= mach);
        match (
            after.checked_sub(1).map(|i| table[i]),
            table.get(after).copied(),
        ) {
            (Some((m0, c0)), Some((m1, c1))) => c0 + (c1 - c0) * (mach - m0) / (m1 - m0),
            (Some((_, c)), None) | (None, Some((_, c))) => c,
            (None, None) => 0.0,
        }
    }

    pub fn check(&self, file: &str) {
        assert!(
            self.0.len() >= 2 && self.0.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "{file}: g7: Mach numbers in rising order"
        );
        assert!(
            self.0.iter().all(|(_, cd)| *cd > 0.0),
            "{file}: g7: coefficients above zero"
        );
    }
}

/// What the flight is worked out with.
#[derive(Clone, Copy, Debug)]
pub struct Sky<'a> {
    pub air: Air,
    pub drag: &'a Drag,
    /// Seconds: the longest slice the flight is worked out in.
    pub slice: f32,
}

impl Sky<'_> {
    /// How fast a bullet at this speed is slowing, m/s².
    pub fn slowing(&self, bc_g7: f32, speed: f32) -> f32 {
        let cd = self.drag.at(speed / self.air.sound_ms);
        std::f32::consts::FRAC_PI_8 * self.air.density * speed * speed * cd / (bc_g7 * LB_IN2)
    }

    fn pull(&self, bc_g7: f32, velocity: Vec3) -> Vec3 {
        let speed = velocity.length();
        let drag = if speed > 1e-3 {
            -velocity * (self.slowing(bc_g7, speed) / speed)
        } else {
            Vec3::ZERO
        };
        drag + Vec3::NEG_Y * self.air.gravity
    }

    /// Where a bullet is and how it is going after `seconds`, with
    /// nothing in its way. Worked out in slices of the same length
    /// whatever `seconds` is (the last one shorter), each by the
    /// midpoint rule, so that the path does not depend on how the time
    /// is cut up.
    pub fn fly(&self, bc_g7: f32, mut at: Vec3, mut velocity: Vec3, seconds: f32) -> (Vec3, Vec3) {
        let mut left = seconds;
        while left > 0.0 {
            let h = left.min(self.slice.max(1e-4));
            let half = velocity + self.pull(bc_g7, velocity) * (0.5 * h);
            at += half * h;
            velocity += self.pull(bc_g7, half) * h;
            left -= h;
        }
        (at, velocity)
    }
}

/// A bullet's state `distance` metres downrange.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Downrange {
    /// How far it is above the line it set off along, metres (below is
    /// less than zero).
    pub height: f32,
    pub speed: f32,
    pub seconds: f32,
}

/// A bullet fired level at `speed`, `distance` metres on; nothing if it
/// never gets there in `most` seconds.
pub fn downrange(sky: &Sky, bc_g7: f32, speed: f32, distance: f32, most: f32) -> Option<Downrange> {
    let (mut at, mut velocity, mut seconds) = (Vec3::ZERO, Vec3::NEG_Z * speed, 0.0);
    let h = sky.slice.max(1e-4);
    while seconds < most {
        let (next, going) = sky.fly(bc_g7, at, velocity, h);
        if -next.z >= distance {
            let share = (distance + at.z) / (at.z - next.z);
            return Some(Downrange {
                height: at.y + (next.y - at.y) * share,
                speed: velocity.length() + (going.length() - velocity.length()) * share,
                seconds: seconds + h * share,
            });
        }
        (at, velocity, seconds) = (next, going, seconds + h);
    }
    None
}

/// The way a bullet has to leave `muzzle` at `speed` to cross the sight
/// line (from `eye` along `along`) `zero` metres out, with the weapon
/// upright: all in the weapon's own space, +Y up. The line and the bore
/// are a few centimetres apart, so the bullet climbs to the line.
pub fn zeroed(
    sky: &Sky,
    bc_g7: f32,
    speed: f32,
    muzzle: Vec3,
    eye: Vec3,
    along: Vec3,
    zero: f32,
) -> Option<Vec3> {
    let along = along.try_normalize()?;
    let mark = eye + along * zero;
    let reach = (mark - muzzle).length();
    // What it falls on the way there, fired level: aim that much high.
    // The fall is along the weapon's down, and is the same along the
    // lifted way to within the cosine of a few thousandths.
    let fall = -downrange(sky, bc_g7, speed, reach, 10.0)?.height;
    let aim = (mark + Vec3::Y * fall - muzzle).try_normalize()?;
    Some(aim)
}

/// The share of a round Gaussian's shots that land within `k` sigmas of
/// its middle is `1 - exp(-k²/2)`: the sigma, radians, of a group
/// `moa` minutes wide that holds `share` of the shots.
pub fn sigma(moa: f32, share: f32) -> f32 {
    let k = (-2.0 * (1.0 - share.clamp(0.01, 0.999)).ln()).sqrt();
    (moa / 60.0).to_radians() * 0.5 / k
}

/// Turns a way off by a random angle of that sigma: `u` and `v` are
/// two rolls from 0 up to 1.
pub fn scattered(way: Vec3, sigma: f32, u: f32, v: f32) -> Vec3 {
    // Box and Muller: two rolls to two normal deviates.
    let radius = (-2.0 * (1.0 - u).max(1e-9).ln()).sqrt() * sigma;
    let turn = std::f32::consts::TAU * v;
    let side = way.any_orthonormal_vector();
    let up = way.cross(side);
    (way + (side * turn.cos() + up * turn.sin()) * radius.tan()).normalize_or(way)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weapon::ballistics::Rules;

    /// M855 as it is listed: 948 m/s from a 508 mm barrel, G7 0.151.
    const M855: (f32, f32) = (948.0, 0.151);

    fn drop_from_zero(sky: &Sky, speed: f32, bc: f32, zero: f32, at: f32, sight: f32) -> f32 {
        // Fired level the bullet is `fall(x)` under the bore's line; the
        // line of sight starts `sight` above the bore and meets the
        // bullet at `zero`.
        let fall = |x: f32| -downrange(sky, bc, speed, x, 10.0).unwrap().height;
        fall(at) + sight - (fall(zero) + sight) * at / zero
    }

    /// M855 from a 20 inch barrel against known figures: about two
    /// thirds of its speed left at 300 m (within 15%), and with a 200 m
    /// zero between 0.2 and 0.3 m under the line of sight at 300 m.
    ///
    /// The handoff gives "about 0.3 m" for the second. A point-mass G7
    /// solution with these inputs gives 0.25 m measured from a line
    /// through the bore and 0.22 m with sights 66 mm over it; this
    /// code agrees with one worked separately to the millimetre, so the
    /// figure stands and the difference is in record 0048.
    #[test]
    fn m855_flies_as_published() {
        let rules = Rules::from_repository();
        let sky = rules.sky();
        let (speed, bc) = M855;
        let at_300 = downrange(&sky, bc, speed, 300.0, 10.0).unwrap();
        let kept = at_300.speed / speed;
        assert!((kept - 0.667).abs() < 0.667 * 0.15, "kept {kept}");
        // Sights 66 mm over the bore, as on an AR.
        let low = drop_from_zero(&sky, speed, bc, 200.0, 300.0, 0.066);
        assert!((0.20..0.30).contains(&low), "{low} m low at 300");
        assert!((low - 0.216).abs() < 0.005, "{low} m: the worked figure");
        let bore = drop_from_zero(&sky, speed, bc, 200.0, 300.0, 0.0);
        assert!(
            (bore - 0.249).abs() < 0.005,
            "{bore} m from the bore's line"
        );
        assert!((at_300.speed - 648.5).abs() < 2.0, "{} m/s", at_300.speed);
        println!(
            "M855, 508 mm barrel: {:.0} m/s at 300 m ({:.1}% kept), {:.3} m low at 300 m from a 200 m zero, {:.3} s",
            at_300.speed,
            kept * 100.0,
            low,
            at_300.seconds
        );
    }

    /// The path is the same however the time is cut up: a step of a
    /// thirtieth, a sixtieth or a hundred and forty-fourth of a second.
    #[test]
    fn the_path_does_not_depend_on_the_step() {
        let rules = Rules::from_repository();
        let sky = rules.sky();
        let (speed, bc) = M855;
        let ends: Vec<(Vec3, Vec3)> = [30.0_f32, 60.0, 144.0, 1000.0]
            .into_iter()
            .map(|hertz| {
                let (mut at, mut velocity) = (Vec3::ZERO, Vec3::NEG_Z * speed);
                let steps = (0.6 * hertz).round() as usize;
                for _ in 0..steps {
                    (at, velocity) = sky.fly(bc, at, velocity, 0.6 / steps as f32);
                }
                (at, velocity)
            })
            .collect();
        for (at, velocity) in &ends[1..] {
            assert!(at.distance(ends[0].0) < 0.02, "{at} against {}", ends[0].0);
            assert!(velocity.distance(ends[0].1) < 0.5);
        }
        // And it is a real path: some 400 m out and well over a metre down.
        assert!((380.0..470.0).contains(&-ends[0].0.z), "{}", ends[0].0);
        assert!(ends[0].0.y < -1.0);
    }

    /// The table is read between its entries and held past its ends.
    #[test]
    fn the_table_is_read_between_entries() {
        let drag = Drag(vec![(0.0, 0.1), (1.0, 0.3), (2.0, 0.2)]);
        assert!((drag.at(0.5) - 0.2).abs() < 1e-6);
        assert!((drag.at(1.5) - 0.25).abs() < 1e-6);
        assert_eq!(drag.at(-1.0), 0.1);
        assert_eq!(drag.at(9.0), 0.2);
        assert_eq!(drag.at(1.0), 0.3);
    }

    /// A zeroed bullet crosses the line of sight at the zero, and sits
    /// a sight's height under it at the muzzle.
    #[test]
    fn a_zeroed_bullet_crosses_the_line_at_the_zero() {
        let rules = Rules::from_repository();
        let sky = rules.sky();
        let (speed, bc) = (848.0, 0.151);
        let muzzle = Vec3::new(0.0, 0.0, -0.6);
        let eye = Vec3::new(0.0, 0.065, 0.1);
        for zero in [25.0, 50.0, 100.0, 200.0] {
            let way = zeroed(&sky, bc, speed, muzzle, eye, Vec3::NEG_Z, zero).unwrap();
            assert!(way.y > 0.0, "the bore looks up at the line");
            // Fly it to the zero and see how far off the line it is.
            let (mut at, mut velocity) = (muzzle, way * speed);
            while -at.z < zero - eye.z {
                let before = at;
                (at, velocity) = sky.fly(bc, at, velocity, 0.0005);
                if -at.z >= zero - eye.z {
                    let share = (zero - eye.z + before.z) / (before.z - at.z);
                    at = before.lerp(at, share);
                    break;
                }
            }
            assert!(
                (at.y - eye.y).abs() < 0.004,
                "zero {zero}: {} off",
                at.y - eye.y
            );
            assert!(at.x.abs() < 1e-3);
        }
    }

    /// A group of the width asked: 95% of the shots within it.
    #[test]
    fn scatter_makes_a_group_of_the_width_asked() {
        let sigma = sigma(2.0, 0.95);
        let mut chance = crate::weapon::ballistics::Chance::new(7);
        let half = (1.0_f32 / 60.0).to_radians();
        let shots = 4000;
        let inside = (0..shots)
            .filter(|_| {
                let way = scattered(Vec3::NEG_Z, sigma, chance.roll(), chance.roll());
                // Its sine, which is the angle this near to nothing.
                way.cross(Vec3::NEG_Z).length() <= half
            })
            .count();
        let share = inside as f32 / shots as f32;
        assert!((share - 0.95).abs() < 0.02, "{share}");
    }
}
