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
        self.force_closing(suspension, travel, speed, speed, 0.0, dt)
    }

    /// The same, where the body is known to be closing on the wheel at
    /// `closing` m/s now. `speed` is measured over the step before, which
    /// is what the damper wants on a bump but is half a step late for a
    /// stop that turns the body round within two steps. The bump stop is
    /// met `cut` metres sooner than the suspension's travel says (an axle
    /// with less room above it).
    pub fn force_closing(
        &self,
        suspension: &Suspension,
        travel: f32,
        speed: f32,
        closing: f32,
        cut: f32,
        dt: f32,
    ) -> f32 {
        let ratio = if speed >= 0.0 {
            suspension.damping_bump
        } else {
            suspension.damping_rebound
        };
        let damper = 2.0 * ratio * (self.rate * self.mass).sqrt() * speed
            + suspension.leaf_friction * self.preload * (speed / FRICTION_SPEED).clamp(-1.0, 1.0);
        let mut stop = self.bump_stop(suspension, travel + cut, closing, dt);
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
        axle.bump_cut,
        dt,
    );
    let right = springs.1.force_closing(
        suspension,
        at_spring(travel.right, travel.left),
        at_spring(travel.right_speed, travel.left_speed),
        at_spring(travel.right_closing, travel.left_closing),
        axle.bump_cut,
        dt,
    );
    let (sum, difference) = (left + right, (left - right) * ratio);
    let tilt = travel.left - travel.right;
    let across = axle.anti_roll * tilt
        + side_force * axle.roll_centre / track
        + roll_stop(
            axle,
            suspension,
            springs,
            (tilt, travel.left_closing - travel.right_closing),
            dt,
        );
    (
        (0.5 * (sum + difference) + across).max(0.0),
        (0.5 * (sum - difference) - across).max(0.0),
    )
}

/// The loads of the four wheels of a bogie (handoff VT1), newtons: for the
/// left side and the right, the wheel ahead and the wheel behind.
///
/// On each side a beam pivoted on the frame carries one wheel at each
/// end. The spring is at the pivot, so what it feels is the mean of its
/// two wheels' travel, and the beam gives each wheel half of what the
/// spring makes: the two share the side's load equally however far one
/// stands above the other. Across the vehicle the two pivots are the
/// ends of one rigid axle (`axle_loads`, with `axle` the first of the
/// pair). A wheel hanging at the end of its droop is held there by its
/// stop, which takes its half; and each wheel meets its own bump stop
/// at the top of its own travel.
///
/// `travel` is the axle ahead's and the axle behind's; `masses` the mass
/// resting on each wheel and `grounded` whether it is on the ground, by
/// side then end.
#[allow(clippy::too_many_arguments)]
pub fn beam_loads(
    axle: &Axle,
    suspension: &Suspension,
    springs: (Spring, Spring),
    travel: (AxleTravel, AxleTravel),
    masses: [[f32; 2]; 2],
    grounded: [[bool; 2]; 2],
    track: f32,
    side_force: f32,
    dt: f32,
) -> [[f32; 2]; 2] {
    let (ahead, behind) = travel;
    let mean = |a: f32, b: f32| 0.5 * (a + b);
    let pivots = AxleTravel {
        left: mean(ahead.left, behind.left),
        right: mean(ahead.right, behind.right),
        left_speed: mean(ahead.left_speed, behind.left_speed),
        right_speed: mean(ahead.right_speed, behind.right_speed),
        left_closing: mean(ahead.left_closing, behind.left_closing),
        right_closing: mean(ahead.right_closing, behind.right_closing),
    };
    // The stops are each wheel's own, below.
    let unstopped = Suspension {
        bump_stop_rate: 0.0,
        ..suspension.clone()
    };
    let (left, right) = axle_loads(axle, &unstopped, springs, pivots, track, side_force, dt);
    let stop = |mass: f32, travel: f32, closing: f32| {
        let own = Spring::of(mass, axle.frequency_hz, springs.0.preload / springs.0.mass);
        let stop = own.bump_stop(suspension, travel + axle.bump_cut, closing, dt);
        if closing < 0.0 {
            stop * suspension.bump_stop_return
        } else {
            stop
        }
    };
    let side = |on: f32, at: usize, travel: [(f32, f32); 2]| {
        [0, 1].map(|end| {
            if grounded[at][end] {
                0.5 * on + stop(masses[at][end], travel[end].0, travel[end].1)
            } else {
                0.0
            }
        })
    };
    [
        side(
            left,
            0,
            [
                (ahead.left, ahead.left_closing),
                (behind.left, behind.left_closing),
            ],
        ),
        side(
            right,
            1,
            [
                (ahead.right, ahead.right_closing),
                (behind.right, behind.right_closing),
            ],
        ),
    ]
}

/// The stop a rigid axle meets when one wheel stands `roll_limit` above
/// the other: newtons moved from the lower wheel to the higher, growing
/// as a bump stop's does, so that past the limit the body rolls with the
/// axle. `tilt` is the left wheel's travel less the right's and `closing`
/// how fast that is growing, m/s. As the bump stop's, the force is the
/// one a step that knew its own end would use, so a hard stop is a dead
/// stop and never a kick.
pub fn roll_stop(
    axle: &Axle,
    suspension: &Suspension,
    springs: (Spring, Spring),
    (tilt, closing): (f32, f32),
    dt: f32,
) -> f32 {
    let into = tilt.abs() - axle.roll_limit;
    if axle.roll_limit <= 0.0 || into <= 0.0 {
        return 0.0;
    }
    let length = suspension.bump_stop_length;
    let rate = suspension.bump_stop_rate * 0.5 * (springs.0.rate + springs.1.rate);
    let force = rate * into * into / length;
    let tangent = 2.0 * rate * into / length;
    // What it moves across pushes one side up and the other down: the
    // tilt answers twice over, each side with its own mass.
    let ease = 1.0 / springs.0.mass + 1.0 / springs.1.mass;
    let closing = closing * tilt.signum();
    ((force + dt * tangent * closing) / (1.0 + dt * dt * tangent * ease)).max(0.0) * tilt.signum()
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
            bump_cut: 0.0,
            roll_limit: 0.0,
            steered: false,
            driven: Driven::Never,
            side_stiffness: 1.0,
            side_peak: 1.0,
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

    /// An axle with less room meets its bump stop sooner, and one with a
    /// roll limit stands against being tilted past it.
    #[test]
    fn an_axle_can_have_stops_of_its_own() {
        let springs = (Spring::of(440.0, 1.7, G), Spring::of(440.0, 1.7, G));
        let suspension = suspension();
        let bounced = |travel: f32| AxleTravel {
            left: travel,
            right: travel,
            ..Default::default()
        };
        let mut cut = axle(1.0, 0.0);
        cut.bump_cut = 0.01;
        let load = |axle: &Axle, travel: f32| {
            axle_loads(axle, &suspension, springs, bounced(travel), 1.442, 0.0, DT).0
        };
        // The stop starts 0.02 m before the end: at 0.08, or 0.07.
        assert_eq!(load(&cut, 0.069), load(&axle(1.0, 0.0), 0.069));
        assert!(load(&cut, 0.075) > load(&axle(1.0, 0.0), 0.075));
        // And it is the same stop, a centimetre sooner.
        let stop = |axle: &Axle, travel: f32, free: f32| load(axle, travel) - load(axle, free);
        let plain = axle(1.0, 0.0);
        let (sooner, later) = (
            stop(&cut, 0.075, 0.065) - (load(&plain, 0.075) - load(&plain, 0.065)),
            stop(&plain, 0.085, 0.075) - (load(&plain, 0.075) - load(&plain, 0.065)),
        );
        assert!(
            (sooner - later).abs() < 0.01 * later,
            "{sooner} against {later}"
        );

        let mut limited = axle(1.0, 0.0);
        limited.roll_limit = 0.04;
        let tilted = |axle: &Axle, tilt: f32| {
            let travel = AxleTravel {
                left: 0.5 * tilt,
                right: -0.5 * tilt,
                ..Default::default()
            };
            let (left, right) = axle_loads(axle, &suspension, springs, travel, 1.442, 0.0, DT);
            left - right
        };
        assert_eq!(tilted(&limited, 0.04), tilted(&axle(1.0, 0.0), 0.04));
        let (free, stopped) = (tilted(&axle(1.0, 0.0), 0.06), tilted(&limited, 0.06));
        assert!(stopped > 2.0 * free, "{stopped} against {free}");
        // The other way round it pushes the other way.
        assert!((tilted(&limited, -0.06) + stopped).abs() < 1.0);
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
