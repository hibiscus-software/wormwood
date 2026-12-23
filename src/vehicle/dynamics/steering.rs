/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Steering geometry. The steering is one number, -1 (full right lock) to
//! 1 (full left); each steered wheel turns by its Ackermann angle, so that
//! all four wheels roll about one point on the line of the rear axle.

use crate::vehicle::definition::chassis::Steering;

/// The curvature (1/m, positive to the left) of the path at `steer`: full
/// lock is the inner wheel at `max_angle`.
pub fn curvature(steering: &Steering, steer: f32, wheelbase: f32, track: f32) -> f32 {
    let lock = steering.max_angle.to_radians().tan();
    // The centre of the turn is `wheelbase / tan(inner)` from the inner
    // wheel, so half a track more from the centreline.
    let tightest = lock / (wheelbase + 0.5 * track * lock);
    steer.clamp(-1.0, 1.0) * tightest
}

/// The angle (radians, positive to the left) of a steered wheel `side`
/// metres to the right of the centreline, on a path of `curvature`.
pub fn wheel_angle(curvature: f32, wheelbase: f32, side: f32) -> f32 {
    (wheelbase * curvature / (1.0 + curvature * side)).atan()
}

/// The steering after `dt` seconds of being asked for `wanted`, at
/// `speed` m/s: lock to lock in `lock_time` at a standstill, half as fast
/// at `slow_speed`.
pub fn turn_towards(steering: &Steering, steer: f32, wanted: f32, speed: f32, dt: f32) -> f32 {
    let rate = 2.0 / steering.lock_time / (1.0 + speed.abs() / steering.slow_speed.max(0.1));
    let step = rate * dt;
    steer + (wanted.clamp(-1.0, 1.0) - steer).clamp(-step, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEELBASE: f32 = 2.380;
    const TRACK: f32 = 1.442;

    fn steering() -> Steering {
        Steering {
            max_angle: 28.0,
            lock_time: 0.9,
            slow_speed: 10.0,
            wheel_turns: 3.0,
            wheel_part: "steering_wheel".into(),
        }
    }

    #[test]
    fn full_lock_is_the_inner_wheel_at_its_angle() {
        let curve = curvature(&steering(), 1.0, WHEELBASE, TRACK);
        // To the left: the left wheel is the inner one.
        let inner = wheel_angle(curve, WHEELBASE, -0.5 * TRACK).to_degrees();
        let outer = wheel_angle(curve, WHEELBASE, 0.5 * TRACK).to_degrees();
        assert!((inner - 28.0).abs() < 1e-3, "{inner}");
        assert!(outer < inner);
        // Ackermann: the cotangents differ by track over wheelbase.
        let cot = |degrees: f32| 1.0 / degrees.to_radians().tan();
        assert!((cot(outer) - cot(inner) - TRACK / WHEELBASE).abs() < 1e-4);
    }

    #[test]
    fn both_wheels_aim_round_one_centre() {
        let curve = curvature(&steering(), 0.6, WHEELBASE, TRACK);
        let radius = 1.0 / curve;
        for side in [-0.5 * TRACK, 0.5 * TRACK] {
            let angle = wheel_angle(curve, WHEELBASE, side);
            // The wheel's axle line meets the rear axle's line at the
            // centre of the turn, `radius` to the left of the centreline.
            let reach = WHEELBASE / angle.tan();
            assert!((reach - (radius + side)).abs() < 1e-3);
        }
    }

    #[test]
    fn right_mirrors_left() {
        let steering = steering();
        let left = curvature(&steering, 0.5, WHEELBASE, TRACK);
        let right = curvature(&steering, -0.5, WHEELBASE, TRACK);
        assert_eq!(left, -right);
        let a = wheel_angle(left, WHEELBASE, -0.5 * TRACK);
        let b = wheel_angle(right, WHEELBASE, 0.5 * TRACK);
        assert!((a + b).abs() < 1e-6);
    }

    #[test]
    fn lock_to_lock_takes_its_time_and_longer_at_speed() {
        let steering = steering();
        let dt = 1.0 / 60.0;
        let time_to_lock = |speed: f32| {
            let (mut steer, mut steps) = (-1.0, 0);
            while steer < 1.0 - 1e-5 {
                steer = turn_towards(&steering, steer, 1.0, speed, dt);
                steps += 1;
            }
            steps as f32 * dt
        };
        assert!((time_to_lock(0.0) - 0.9).abs() < 0.02);
        assert!((time_to_lock(10.0) - 1.8).abs() < 0.03);
    }
}
