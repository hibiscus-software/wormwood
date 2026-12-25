/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The tyre: grip against slip, and the friction circle that shares it
//! between driving and cornering. A wheel's spin is its own state, so that
//! a wheel can lock or spin away from the ground's speed; it is stepped
//! with the rest of the driveline in `powertrain::line`.
//!
//! Plain functions of numbers, in the wheel's own frame on the ground:
//! forward along the way it points, side to its right.

use bevy::math::Vec3;

use crate::vehicle::definition::chassis::{Curve, Grip};

/// The grip coefficient of a curve at `slip` (not negative): a straight
/// rise at `stiffness` to `peak`, then a straight fall to `sliding`,
/// reached at `falloff` times the slip of the peak and kept from there.
pub fn grip_at(curve: &Curve, slip: f32, falloff: f32) -> f32 {
    let at_peak = curve.peak / curve.stiffness;
    if slip <= at_peak {
        return curve.stiffness * slip;
    }
    let share = ((slip - at_peak) / (at_peak * (falloff - 1.0))).min(1.0);
    curve.peak + (curve.sliding - curve.peak) * share
}

/// Grip coefficients forward and to the side for a slip ratio and the
/// tangent of a slip angle together, each with the sign of its slip.
///
/// The friction circle: each slip is measured in units of the slip at its
/// own peak, the two make one combined slip, both curves are read at it,
/// and each direction gets its share of the result. Alone, either slip
/// gives its own curve back; together they can never both be at their
/// peaks, so braking in a corner gives up cornering grip.
///
/// Against the side grip the forward slip counts for no more than
/// `spin_counts` times the slip of its peak. Without that a wheel
/// spinning or locked far past its peak has no side grip left at all
/// and the axle it is on goes wherever it is pushed; with it the tyre
/// keeps a share (at 1.5, a little over half of it at its peak's slip
/// angle), as a tread that still bites sideways while it spins does.
pub fn combined(
    grip: &Grip,
    ratio: f32,
    side: f32,
    (falloff, spin_counts): (f32, f32),
) -> (f32, f32) {
    let long_peak = grip.long.peak / grip.long.stiffness;
    let lat_peak = grip.lat.peak / grip.lat.stiffness;
    let (long, lat) = (ratio / long_peak, side / lat_peak);
    let both = long.hypot(lat);
    if both < 1e-6 {
        return (0.0, 0.0);
    }
    let beside = long.clamp(-spin_counts, spin_counts).hypot(lat);
    (
        grip_at(&grip.long, both * long_peak, falloff) * long / both,
        grip_at(&grip.lat, beside * lat_peak, falloff) * lat / beside.max(1e-6),
    )
}

/// How much of its grip a tyre keeps at `load` when it rests at
/// `resting`: a tyre carrying more grips more, but not in proportion.
pub fn load_factor(sensitivity: f32, load: f32, resting: f32) -> f32 {
    if resting <= 0.0 {
        return 1.0;
    }
    (1.0 - sensitivity * (load / resting - 1.0)).clamp(0.5, 1.0 + sensitivity)
}

/// Water, kg/m³.
const WATER_DENSITY: f32 = 1000.0;
/// A tyre's width as a share of its diameter (a UAZ's 8.40-15 is 0.21 m
/// wide and 0.78 m across), and the drag coefficient of a wheel pushed
/// through water: a short cylinder, blunt from every side.
const SECTION: f32 = 0.27;
const WATER_DRAG: f32 = 1.1;

/// The drag of water on a wheel of `radius` that stands `under` metres
/// deep in it and moves `through` it (the wheel's velocity less the
/// water's), newtons: against the motion, by the square of the speed and
/// by the part of the wheel that is under.
pub fn water_drag(radius: f32, under: f32, through: Vec3) -> Vec3 {
    let under = under.clamp(0.0, 2.0 * radius);
    let area = SECTION * 2.0 * radius * under;
    -through * (0.5 * WATER_DENSITY * WATER_DRAG * area * through.length())
}

/// What a tyre meets in one step.
#[derive(Clone, Copy, Debug)]
pub struct Rolling<'a> {
    pub grip: &'a Grip,
    /// What the grip is scaled by: wetness, load, the drum.
    pub scale: f32,
    pub falloff: f32,
    /// The most a forward slip counts against the side grip, in slips
    /// of its peak (see `combined`).
    pub spin_counts: f32,
    /// Speed of the contact over the ground, forward and to the right,
    /// m/s.
    pub forward: f32,
    pub sideways: f32,
    /// Slips are measured against no less than this speed, m/s.
    pub floor: f32,
    /// Newtons on the ground.
    pub load: f32,
    pub radius: f32,
}

/// What the tyre does at one spin of its wheel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Felt {
    /// Force on the vehicle, forward and to the right, newtons.
    pub push: f32,
    pub side: f32,
    pub slip_ratio: f32,
    /// Radians; positive with the wheel drifting to its right.
    pub slip_angle: f32,
    /// How the forward force answers the spin, newtons for each rad/s,
    /// while the grip still rises with slip; nothing past the peak.
    pub answer: f32,
}

/// The tyre's forces with its wheel spinning at `spin` rad/s.
///
/// While the grip still rises with slip the force follows the spin so
/// closely that a plain step of the spin would overshoot; `answer` lets
/// the step be taken knowing how the force will answer (a linearly
/// implicit step, in `powertrain::line`).
pub fn feel(spin: f32, rolling: &Rolling) -> Felt {
    let Rolling {
        grip,
        scale,
        falloff,
        spin_counts,
        forward,
        sideways,
        load,
        radius,
        ..
    } = *rolling;
    let against = forward.abs().max(rolling.floor);
    let side = -sideways / against;
    let long_peak = grip.long.peak / grip.long.stiffness;
    let lat_peak = grip.lat.peak / grip.lat.stiffness;
    let ratio = (spin * radius - forward) / against;
    let (long, lat) = combined(grip, ratio, side, (falloff, spin_counts));
    let rising = (ratio / long_peak).hypot(side / lat_peak) < 1.0;
    Felt {
        push: load * scale * long,
        side: load * scale * lat,
        slip_ratio: ratio,
        slip_angle: (-side).atan(),
        answer: if rising {
            load * scale * grip.long.stiffness * radius / against
        } else {
            0.0
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FALLOFF: f32 = 4.0;
    /// The whole friction circle: a forward slip counts in full.
    const WHOLE: (f32, f32) = (FALLOFF, f32::INFINITY);

    /// Water drags a wheel against its way through it, by the square of
    /// the speed and by how much of the wheel is under; no more once the
    /// whole wheel is.
    #[test]
    fn water_drags_a_wheel_by_what_is_under() {
        let radius = 0.39;
        let ahead = Vec3::new(0.0, 0.0, -3.0);
        let half = water_drag(radius, radius, ahead);
        assert!(half.z > 0.0 && half.x == 0.0 && half.y == 0.0);
        // Half a UAZ wheel at 3 m/s: 0.5 * 1000 * 1.1 * (0.27 * 0.78 *
        // 0.39) * 9, some 400 N.
        assert!((half.length() - 406.6).abs() < 1.0, "{}", half.length());
        assert_eq!(water_drag(radius, 0.0, ahead), Vec3::ZERO);
        assert!(
            (water_drag(radius, 2.0 * radius, ahead).length() / half.length() - 2.0).abs() < 1e-4
        );
        assert_eq!(
            water_drag(radius, 5.0, ahead),
            water_drag(radius, 2.0 * radius, ahead)
        );
        let faster = water_drag(radius, radius, 2.0 * ahead);
        assert!((faster.length() / half.length() - 4.0).abs() < 1e-4);
        // Standing in a current, the wheel is pushed downstream.
        assert!(water_drag(radius, radius, -Vec3::X).x > 0.0);
    }

    fn tarmac() -> Grip {
        Grip {
            long: Curve {
                stiffness: 9.0,
                peak: 0.9,
                sliding: 0.7,
            },
            lat: Curve {
                stiffness: 7.0,
                peak: 0.9,
                sliding: 0.7,
            },
            rolling: 0.015,
            wet_grip: 0.75,
            wet_rolling: 0.0,
            sink: 0.0,
        }
    }

    #[test]
    fn the_curve_rises_to_its_peak_and_falls_to_sliding() {
        let curve = tarmac().long;
        assert_eq!(grip_at(&curve, 0.0, FALLOFF), 0.0);
        assert!((grip_at(&curve, 0.05, FALLOFF) - 0.45).abs() < 1e-6);
        // The peak is where the rise reaches it.
        assert!((grip_at(&curve, 0.1, FALLOFF) - 0.9).abs() < 1e-6);
        // Half way down the fall.
        assert!((grip_at(&curve, 0.25, FALLOFF) - 0.8).abs() < 1e-6);
        assert!((grip_at(&curve, 0.4, FALLOFF) - 0.7).abs() < 1e-6);
        assert!((grip_at(&curve, 3.0, FALLOFF) - 0.7).abs() < 1e-6);
        // Nowhere above the peak.
        for step in 0..400 {
            assert!(grip_at(&curve, step as f32 * 0.005, FALLOFF) <= 0.9 + 1e-6);
        }
    }

    #[test]
    fn one_slip_alone_gives_its_own_curve() {
        let grip = tarmac();
        for slip in [0.02, 0.1, 0.3, 1.0] {
            let (long, lat) = combined(&grip, slip, 0.0, WHOLE);
            assert!((long - grip_at(&grip.long, slip, FALLOFF)).abs() < 1e-6);
            assert_eq!(lat, 0.0);
            let (long, lat) = combined(&grip, 0.0, -slip, WHOLE);
            assert_eq!(long, 0.0);
            assert!((lat + grip_at(&grip.lat, slip, FALLOFF)).abs() < 1e-6);
        }
    }

    /// A wheel spinning far past its peak keeps the side grip it had at
    /// `spin_counts` peaks of forward slip, and loses none of its push.
    #[test]
    fn a_spinning_wheel_keeps_some_side_grip() {
        let grip = tarmac();
        let at_peak = grip.lat.peak / grip.lat.stiffness;
        let (push, whole) = combined(&grip, 3.0, at_peak, WHOLE);
        let (same_push, kept) = combined(&grip, 3.0, at_peak, (FALLOFF, 1.5));
        assert!(whole < 0.03, "{whole}");
        assert!(kept > 0.4 && kept < 0.9, "{kept}");
        assert_eq!(push, same_push);
        // Below the cap nothing changes.
        assert_eq!(
            combined(&grip, 0.12, at_peak, WHOLE),
            combined(&grip, 0.12, at_peak, (FALLOFF, 1.5))
        );
    }

    /// The friction circle: whatever the two slips, the force is inside
    /// the circle of the peak, and braking takes from cornering.
    #[test]
    fn the_two_grips_share_one_circle() {
        let grip = tarmac();
        for i in 0..40 {
            for j in 0..40 {
                let (ratio, side) = (i as f32 * 0.03 - 0.6, j as f32 * 0.03 - 0.6);
                let (long, lat) = combined(&grip, ratio, side, WHOLE);
                assert!(long.hypot(lat) <= 0.9 + 1e-5, "{ratio} {side}");
            }
        }
        // Cornering at the peak's slip angle, then braking as well.
        let at_peak = grip.lat.peak / grip.lat.stiffness;
        let (_, cornering) = combined(&grip, 0.0, at_peak, WHOLE);
        let (braking, with_braking) = combined(&grip, -0.1, at_peak, WHOLE);
        assert!((cornering - 0.9).abs() < 1e-6);
        assert!(braking < 0.0);
        assert!(with_braking < 0.75 * cornering, "{with_braking}");
    }

    #[test]
    fn a_heavier_load_grips_a_little_less_per_newton() {
        assert_eq!(load_factor(0.12, 4000.0, 4000.0), 1.0);
        assert!((load_factor(0.12, 6000.0, 4000.0) - 0.94).abs() < 1e-6);
        assert!(load_factor(0.12, 2000.0, 4000.0) > 1.0);
        // But the grip in newtons still grows with the load.
        let grip = |load: f32| load * load_factor(0.12, load, 4000.0);
        assert!(grip(6000.0) > grip(4000.0));
    }
}
