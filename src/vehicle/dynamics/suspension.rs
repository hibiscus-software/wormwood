/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The springs, dampers and bump stops, and how a rigid axle shares their
//! forces between its two wheels. Plain functions of numbers: the step
//! (`super::step`) finds the travel and applies the loads.
//!
//! Travel is measured from where a wheel rests under the standing
//! vehicle: positive is the wheel risen towards the body (bump).

use crate::vehicle::definition::chassis::{Axle, Suspension};

/// One spring and damper with what it carries at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// N/m.
    pub rate: f32,
    /// The mass resting on it, kg.
    pub mass: f32,
    /// The force it makes at rest: that mass's weight, newtons.
    pub preload: f32,
}

/// Leaf friction is full above this closing speed (m/s) and fades to
/// nothing at rest, so a standing spring carries exactly its weight.
const FRICTION_SPEED: f32 = 0.05;

impl Spring {
    /// The spring under `mass` kg that bounces at `frequency_hz`.
    pub fn of(mass: f32, frequency_hz: f32, gravity: f32) -> Self {
        let omega = std::f32::consts::TAU * frequency_hz;
        Self {
            rate: mass * omega * omega,
            mass,
            preload: mass * gravity,
        }
    }

    /// The force at `travel` metres moving at `speed` m/s (positive
    /// closing), over a step of `dt` seconds. Never a pull: a spring does
    /// not hold its wheel down.
    #[cfg(test)]
    pub fn force(&self, suspension: &Suspension, travel: f32, speed: f32, dt: f32) -> f32 {
        self.force_closing(suspension, travel, speed, speed, dt)
    }

    /// The same, where the body is known to be closing on the wheel at
    /// `closing` m/s now. `speed` is measured over the step before, which
    /// is what the damper wants on a bump but is half a step late for a
    /// stop that turns the body round within two steps.
    pub fn force_closing(
        &self,
        suspension: &Suspension,
        travel: f32,
        speed: f32,
        closing: f32,
        dt: f32,
    ) -> f32 {
        let ratio = if speed >= 0.0 {
            suspension.damping_bump
        } else {
            suspension.damping_rebound
        };
        let damper = 2.0 * ratio * (self.rate * self.mass).sqrt() * speed
            + suspension.leaf_friction * self.preload * (speed / FRICTION_SPEED).clamp(-1.0, 1.0);
        let mut stop = self.bump_stop(suspension, travel, closing, dt);
        if closing < 0.0 {
            stop *= suspension.bump_stop_return;
        }
        (self.preload + self.rate * travel + damper + stop).max(0.0)
    }

    /// The bump stop: nothing until the last `bump_stop_length` of the
    /// upward travel, then a rate that grows in proportion to how far in
    /// it is squeezed, reaching `bump_stop_rate` times the spring's at the
    /// end of the travel and going on growing past it.
    ///
    /// A stop this stiff would throw the body back harder than it came
    /// down if its force were taken at the start of a step and held for
    /// the whole of it. The force is the one a step that knew its own end
    /// would use (implicit Euler on the stop alone, the body closing at
    /// `closing` m/s), which leaves a soft stop as it is and makes a hard
    /// one a dead stop.
    pub fn bump_stop(&self, suspension: &Suspension, travel: f32, closing: f32, dt: f32) -> f32 {
        let length = suspension.bump_stop_length;
        let into = travel - (suspension.travel_up - length);
        if into <= 0.0 {
            return 0.0;
        }
        let rate = suspension.bump_stop_rate * self.rate;
        let force = rate * into * into / length;
        let tangent = 2.0 * rate * into / length;
        ((force + dt * tangent * closing) / (1.0 + dt * dt * tangent / self.mass)).max(0.0)
    }
}

/// The two wheels of an axle: travel and its speed at each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxleTravel {
    pub left: f32,
    pub right: f32,
    pub left_speed: f32,
    pub right_speed: f32,
    /// How fast the body is coming down on each now, m/s.
    pub left_closing: f32,
    pub right_closing: f32,
}

/// The load each wheel of a rigid axle puts on the ground, newtons
/// (left, right), before a wheel that is off the ground is let go.
///
/// The springs sit `spring_track` apart on a beam whose wheels are `track`
/// apart, so each spring moves with the beam where it is bolted to it, and
/// the beam shares the two spring forces between the wheels by its
/// leverage: bounce is resisted in full, roll by the square of the ratio.
/// `side_force` is what the ground pushes the axle's tyres sideways with
/// (positive to the right): the part of it below the roll centre reaches
/// the body through the beam, loading one wheel and unloading the other
/// without tilting the body.
pub fn axle_loads(
    axle: &Axle,
    suspension: &Suspension,
    springs: (Spring, Spring),
    travel: AxleTravel,
    track: f32,
    side_force: f32,
    dt: f32,
) -> (f32, f32) {
    let ratio = (axle.spring_track / track).min(1.0);
    let at_spring = |own: f32, other: f32| {
        let (mid, half) = ((own + other) * 0.5, (own - other) * 0.5);
        mid + ratio * half
    };
    let left = springs.0.force_closing(
        suspension,
        at_spring(travel.left, travel.right),
        at_spring(travel.left_speed, travel.right_speed),
        at_spring(travel.left_closing, travel.right_closing),
        dt,
    );
    let right = springs.1.force_closing(
        suspension,
        at_spring(travel.right, travel.left),
        at_spring(travel.right_speed, travel.left_speed),
        at_spring(travel.right_closing, travel.left_closing),
        dt,
    );
    let (sum, difference) = (left + right, (left - right) * ratio);
    let across =
        axle.anti_roll * (travel.left - travel.right) + side_force * axle.roll_centre / track;
    (
        (0.5 * (sum + difference) + across).max(0.0),
        (0.5 * (sum - difference) - across).max(0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::definition::chassis::Driven;

    const G: f32 = 9.81;
    const DT: f32 = 1.0 / 60.0;

    fn suspension() -> Suspension {
        Suspension {
            travel_up: 0.1,
            travel_down: 0.1,
            damping_bump: 0.3,
            damping_rebound: 0.45,
            bump_stop_length: 0.02,
            bump_stop_rate: 10.0,
            bump_stop_return: 0.3,
            leaf_friction: 0.0,
        }
    }

    fn axle(spring_track: f32, anti_roll: f32) -> Axle {
        Axle {
            node: "axle".into(),
            left: 0,
            right: 1,
            frequency_hz: 1.5,
            anti_roll,
            spring_track,
            roll_centre: 0.4,
            steered: false,
            driven: Driven::Never,
            handbrake: false,
        }
    }

    #[test]
    fn a_spring_at_rest_carries_the_weight_on_it() {
        let spring = Spring::of(440.0, 1.5, G);
        assert!((spring.force(&suspension(), 0.0, 0.0, DT) - 440.0 * G).abs() < 1e-2);
        // 1.5 Hz: the rate that mass bounces at.
        let period = std::f32::consts::TAU * (spring.mass / spring.rate).sqrt();
        assert!((1.0 / period - 1.5).abs() < 1e-4);
    }

    #[test]
    fn the_damper_is_stiffer_in_rebound() {
        let spring = Spring::of(440.0, 1.5, G);
        let suspension = suspension();
        let rest = spring.force(&suspension, 0.0, 0.0, DT);
        let closing = spring.force(&suspension, 0.0, 0.5, DT) - rest;
        let opening = rest - spring.force(&suspension, 0.0, -0.5, DT);
        assert!(closing > 0.0);
        assert!((opening / closing - 0.45 / 0.3).abs() < 1e-3);
    }

    #[test]
    fn the_leaves_rub_against_either_movement_and_not_at_rest() {
        let spring = Spring::of(440.0, 1.5, G);
        let rubbing = Suspension {
            leaf_friction: 0.05,
            ..suspension()
        };
        let weight = 440.0 * G;
        let extra = |speed: f32| {
            spring.force(&rubbing, 0.0, speed, DT) - spring.force(&suspension(), 0.0, speed, DT)
        };
        assert_eq!(extra(0.0), 0.0);
        assert!((extra(1.0) - 0.05 * weight).abs() < 1e-2);
        assert!((extra(-1.0) + 0.05 * weight).abs() < 1e-2);
        // No more at 3 m/s than at 1: it is friction, not a damper.
        assert!((extra(3.0) - extra(1.0)).abs() < 1e-2);
    }

    #[test]
    fn a_spring_never_pulls() {
        let spring = Spring::of(440.0, 1.5, G);
        assert_eq!(spring.force(&suspension(), -0.3, -4.0, DT), 0.0);
    }

    #[test]
    fn the_bump_stop_is_progressive_and_starts_from_nothing() {
        let spring = Spring::of(440.0, 1.5, G);
        let suspension = suspension();
        assert_eq!(spring.bump_stop(&suspension, 0.08, 0.0, DT), 0.0);
        let stops: Vec<f32> = [0.085, 0.09, 0.095, 0.1, 0.12]
            .iter()
            .map(|&travel| spring.bump_stop(&suspension, travel, 0.0, DT))
            .collect();
        assert!(stops[0] > 0.0);
        assert!(stops.windows(2).all(|pair| pair[1] > pair[0]));
        // Each half of the stop adds more than the half before it.
        assert!(stops[3] - stops[1] > stops[1]);
    }

    #[test]
    fn an_axle_at_rest_puts_its_weight_on_its_wheels() {
        let springs = (Spring::of(440.0, 1.5, G), Spring::of(440.0, 1.5, G));
        let (left, right) = axle_loads(
            &axle(1.0, 0.0),
            &suspension(),
            springs,
            AxleTravel::default(),
            1.442,
            0.0,
            DT,
        );
        assert!((left - 440.0 * G).abs() < 1e-2);
        assert!((right - 440.0 * G).abs() < 1e-2);
    }

    /// One wheel pushed up loads it and, through the beam, eases the
    /// other: less so the closer together the springs are.
    #[test]
    fn inboard_springs_resist_roll_less_than_bounce() {
        let springs = (Spring::of(440.0, 1.5, G), Spring::of(440.0, 1.5, G));
        let suspension = suspension();
        let rolled = AxleTravel {
            left: 0.03,
            right: -0.03,
            ..Default::default()
        };
        let loads = |spring_track: f32, anti_roll: f32| {
            axle_loads(
                &axle(spring_track, anti_roll),
                &suspension,
                springs,
                rolled,
                1.442,
                0.0,
                DT,
            )
        };
        let (wide_left, wide_right) = loads(1.442, 0.0);
        let (narrow_left, narrow_right) = loads(1.0, 0.0);
        // Roll moves load across and leaves the total alone.
        assert!((wide_left + wide_right - 2.0 * 440.0 * G).abs() < 1e-1);
        assert!((narrow_left + narrow_right - 2.0 * 440.0 * G).abs() < 1e-1);
        let ratio = (narrow_left - narrow_right) / (wide_left - wide_right);
        assert!((ratio - (1.0f32 / 1.442).powi(2)).abs() < 1e-3, "{ratio}");
        // An anti-roll bar adds to it.
        let (barred_left, barred_right) = loads(1.0, 4000.0);
        assert!(barred_left - barred_right > narrow_left - narrow_right);
        // Bounce is resisted in full wherever the springs are.
        let bounced = AxleTravel {
            left: 0.03,
            right: 0.03,
            ..Default::default()
        };
        let (left, _) = axle_loads(
            &axle(1.0, 0.0),
            &suspension,
            springs,
            bounced,
            1.442,
            0.0,
            DT,
        );
        assert!((left - (440.0 * G + springs.0.rate * 0.03)).abs() < 1e-1);
    }

    #[test]
    fn side_force_loads_the_outer_wheel() {
        let springs = (Spring::of(440.0, 1.5, G), Spring::of(440.0, 1.5, G));
        // The ground pushes the tyres to the right: a right turn, the
        // left wheel on the outside.
        let (left, right) = axle_loads(
            &axle(1.0, 0.0),
            &suspension(),
            springs,
            AxleTravel::default(),
            1.442,
            3000.0,
            DT,
        );
        assert!((left - right - 2.0 * 3000.0 * 0.4 / 1.442).abs() < 1e-1);
    }
}
