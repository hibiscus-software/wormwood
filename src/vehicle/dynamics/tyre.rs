/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The tyre: grip against slip, the friction circle that shares it between
//! driving and cornering, and a wheel's spin, which is its own state so
//! that a wheel can lock or spin away from the ground's speed.
//!
//! Plain functions of numbers, in the wheel's own frame on the ground:
//! forward along the way it points, side to its right.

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
pub fn combined(grip: &Grip, ratio: f32, side: f32, falloff: f32) -> (f32, f32) {
    let long_peak = grip.long.peak / grip.long.stiffness;
    let lat_peak = grip.lat.peak / grip.lat.stiffness;
    let (long, lat) = (ratio / long_peak, side / lat_peak);
    let both = long.hypot(lat);
    if both < 1e-6 {
        return (0.0, 0.0);
    }
    (
        grip_at(&grip.long, both * long_peak, falloff) * long / both,
        grip_at(&grip.lat, both * lat_peak, falloff) * lat / both,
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

/// What a wheel meets in one step.
#[derive(Clone, Copy, Debug)]
pub struct Rolling<'a> {
    pub grip: &'a Grip,
    /// What the grip is scaled by: wetness, load, the drum.
    pub scale: f32,
    pub falloff: f32,
    /// Speed of the contact over the ground, forward and to the right,
    /// m/s.
    pub forward: f32,
    pub sideways: f32,
    /// Slips are measured against no less than this speed, m/s.
    pub floor: f32,
    /// Newtons on the ground.
    pub load: f32,
    pub radius: f32,
    /// kg m².
    pub inertia: f32,
    /// Torque turning the wheel forward, N m.
    pub drive: f32,
    /// Torque that can only slow it (brakes, rolling resistance), N m.
    pub resist: f32,
}

/// What the wheel did in the step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rolled {
    /// The spin at the end, rad/s, positive rolling forward.
    pub spin: f32,
    /// Force on the vehicle, forward and to the right, newtons: the mean
    /// over the step.
    pub forward: f32,
    pub sideways: f32,
    pub slip_ratio: f32,
    /// Radians; positive with the wheel drifting to its right.
    pub slip_angle: f32,
    /// Held still by the brakes at the end of the step.
    pub locked: bool,
}

/// The spin is stepped this many times within a physics step: it changes
/// far faster than the body's speed does.
const SPIN_STEPS: usize = 8;

/// Rolls a wheel spinning at `spin` through `dt` seconds with the
/// ground's speed held.
///
/// Each small step takes the tyre's force from the slip and turns the
/// wheel with the drive torque against it and the resisting torque
/// against its turning, stopping it dead if that would reverse it. While
/// the grip still rises with slip the force follows the spin so closely
/// that a plain step would overshoot; there the step is taken knowing how
/// the force will answer (a linearly implicit step).
pub fn roll(spin: f32, rolling: &Rolling, dt: f32) -> Rolled {
    let Rolling {
        grip,
        scale,
        falloff,
        forward,
        sideways,
        load,
        radius,
        inertia,
        ..
    } = *rolling;
    let against = forward.abs().max(rolling.floor);
    let side = -sideways / against;
    let step = dt / SPIN_STEPS as f32;
    let long_peak = grip.long.peak / grip.long.stiffness;
    let lat_peak = grip.lat.peak / grip.lat.stiffness;
    let mut spin = spin;
    let mut rolled = Rolled::default();
    for _ in 0..SPIN_STEPS {
        let ratio = (spin * radius - forward) / against;
        let (long, lat) = combined(grip, ratio, side, falloff);
        let push = load * scale * long;
        // How the forward force answers the spin, while it still rises.
        let rising = (ratio / long_peak).hypot(side / lat_peak) < 1.0;
        let answer = if rising {
            load * scale * grip.long.stiffness * radius / against
        } else {
            0.0
        };
        let turning = rolling.drive - push * radius;
        let gain = step / inertia / (1.0 + step * answer * radius / inertia);
        spin = if spin == 0.0 {
            // Standing: it starts only against what resists it.
            if turning.abs() <= rolling.resist {
                0.0
            } else {
                gain * (turning - rolling.resist * turning.signum())
            }
        } else {
            let next = spin + gain * (turning - rolling.resist * spin.signum());
            // Nothing that only resists can turn a wheel backwards.
            if next * spin < 0.0 { 0.0 } else { next }
        };
        rolled.forward += push / SPIN_STEPS as f32;
        rolled.sideways += load * scale * lat / SPIN_STEPS as f32;
        rolled.slip_ratio = ratio;
    }
    rolled.spin = spin;
    rolled.slip_angle = (-side).atan();
    rolled.locked = spin == 0.0 && rolling.resist > 0.0;
    rolled
}

#[cfg(test)]
mod tests {
    use super::*;

    const FALLOFF: f32 = 4.0;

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
            let (long, lat) = combined(&grip, slip, 0.0, FALLOFF);
            assert!((long - grip_at(&grip.long, slip, FALLOFF)).abs() < 1e-6);
            assert_eq!(lat, 0.0);
            let (long, lat) = combined(&grip, 0.0, -slip, FALLOFF);
            assert_eq!(long, 0.0);
            assert!((lat + grip_at(&grip.lat, slip, FALLOFF)).abs() < 1e-6);
        }
    }

    /// The friction circle: whatever the two slips, the force is inside
    /// the circle of the peak, and braking takes from cornering.
    #[test]
    fn the_two_grips_share_one_circle() {
        let grip = tarmac();
        for i in 0..40 {
            for j in 0..40 {
                let (ratio, side) = (i as f32 * 0.03 - 0.6, j as f32 * 0.03 - 0.6);
                let (long, lat) = combined(&grip, ratio, side, FALLOFF);
                assert!(long.hypot(lat) <= 0.9 + 1e-5, "{ratio} {side}");
            }
        }
        // Cornering at the peak's slip angle, then braking as well.
        let at_peak = grip.lat.peak / grip.lat.stiffness;
        let (_, cornering) = combined(&grip, 0.0, at_peak, FALLOFF);
        let (braking, with_braking) = combined(&grip, -0.1, at_peak, FALLOFF);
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

    fn rolling(grip: &Grip, forward: f32, drive: f32, resist: f32) -> Rolling<'_> {
        Rolling {
            grip,
            scale: 1.0,
            falloff: FALLOFF,
            forward,
            sideways: 0.0,
            floor: 1.0,
            load: 4000.0,
            radius: 0.395,
            inertia: 2.5,
            drive,
            resist,
        }
    }

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn a_free_wheel_keeps_the_grounds_speed() {
        let grip = tarmac();
        // From standing on ground passing at 10 m/s it spins up and stays.
        let mut spin = 0.0;
        for _ in 0..120 {
            spin = roll(spin, &rolling(&grip, 10.0, 0.0, 0.0), DT).spin;
        }
        assert!((spin * 0.395 - 10.0).abs() < 1e-3, "{spin}");
        let rolled = roll(spin, &rolling(&grip, 10.0, 0.0, 0.0), DT);
        assert!(rolled.forward.abs() < 1.0);
        assert!(!rolled.locked);
    }

    #[test]
    fn a_hard_brake_locks_the_wheel_and_it_slides() {
        let grip = tarmac();
        let mut spin = 10.0 / 0.395;
        let mut rolled = Rolled::default();
        for _ in 0..60 {
            // More brake torque than the tyre can turn the wheel against.
            rolled = roll(spin, &rolling(&grip, 10.0, 0.0, 3000.0), DT);
            spin = rolled.spin;
        }
        assert!(rolled.locked);
        assert_eq!(spin, 0.0);
        assert!((rolled.slip_ratio + 1.0).abs() < 1e-6);
        // Sliding grip, pushing the vehicle back.
        assert!((rolled.forward + 0.7 * 4000.0).abs() < 1.0, "{rolled:?}");
    }

    #[test]
    fn a_light_brake_slows_without_locking() {
        let grip = tarmac();
        let mut spin = 10.0 / 0.395;
        let mut rolled = Rolled::default();
        for _ in 0..60 {
            rolled = roll(spin, &rolling(&grip, 10.0, 0.0, 600.0), DT);
            spin = rolled.spin;
        }
        assert!(!rolled.locked);
        // The tyre passes the brake's torque on to the ground.
        assert!((rolled.forward + 600.0 / 0.395).abs() < 5.0, "{rolled:?}");
        assert!(rolled.slip_ratio < 0.0 && rolled.slip_ratio > -0.1);
    }

    #[test]
    fn too_much_torque_spins_the_wheel_up() {
        let grip = tarmac();
        let mut spin = 0.0;
        let mut rolled = Rolled::default();
        for _ in 0..60 {
            rolled = roll(spin, &rolling(&grip, 0.0, 2500.0, 0.0), DT);
            spin = rolled.spin;
        }
        assert!(rolled.slip_ratio > 1.0);
        assert!((rolled.forward - 0.7 * 4000.0).abs() < 1.0);
    }

    /// The spin settles without ringing however stiff the tyre is against
    /// the wheel's small inertia: a step change in drive ends at a steady
    /// slip, approached from one side.
    #[test]
    fn the_spin_does_not_ring() {
        let grip = tarmac();
        let mut spin = 2.0 / 0.395;
        let mut last = 0.0;
        for step in 0..120 {
            let rolled = roll(spin, &rolling(&grip, 2.0, 500.0, 0.0), DT);
            if step > 0 {
                assert!(rolled.slip_ratio >= last - 1e-5, "step {step}");
            }
            last = rolled.slip_ratio;
            spin = rolled.spin;
        }
        // The drive's force, all of it on the ground.
        let rolled = roll(spin, &rolling(&grip, 2.0, 500.0, 0.0), DT);
        assert!((rolled.forward - 500.0 / 0.395).abs() < 2.0, "{rolled:?}");
    }
}
