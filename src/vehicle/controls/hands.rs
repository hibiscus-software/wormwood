/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a driver's hands and feet do with keys, as functions of numbers:
//! pedals pressed at a rate, the wheel turned as far as the speed allows
//! and let come back, the key tapped or held, and the indicator cancelled
//! by the wheel.

use crate::vehicle::{
    definition::{
        chassis::Steering,
        controls::{Indicators, KeySteering, Pedals},
    },
    dynamics::{Turn, steering},
};

/// The acceleration of gravity, m/s².
const GRAVITY: f32 = 9.81;

/// A pedal under a key: pressed over `press` seconds while the key is
/// held, let up over `release`.
pub fn pedal(value: f32, held: bool, press: f32, release: f32, dt: f32) -> f32 {
    if held {
        (value + dt / press).min(1.0)
    } else {
        (value - dt / release).max(0.0)
    }
}

/// The foot on the brake under a key. A key is down or up; a foot presses
/// as far as the wheels still turn, because locked front wheels do not
/// steer and stop the vehicle no sooner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrakeFoot {
    /// As far as the pedal goes for now, 0 to 1.
    most: f32,
    /// Where the pedal was when a wheel last locked.
    edge: f32,
    locking: bool,
}

/// Once the wheel turns again the foot goes straight back to this share
/// of where it locked, and feels its way on from there.
const BACK_TO: f32 = 0.85;

impl Default for BrakeFoot {
    fn default() -> Self {
        Self {
            most: 1.0,
            edge: 1.0,
            locking: false,
        }
    }
}

impl BrakeFoot {
    /// The pedal after `dt`. `locking`: a front wheel is held still by
    /// its brake while the vehicle is on the move.
    pub fn step(&mut self, pedals: &Pedals, value: f32, held: bool, locking: bool, dt: f32) -> f32 {
        if !held {
            *self = Self::default();
            return pedal(value, false, pedals.brake_press, pedals.brake_release, dt);
        }
        if locking {
            if !self.locking {
                self.edge = value;
            }
            // Too much: up from where it is.
            self.most = (value.min(self.most) - dt / pedals.brake_ease).max(pedals.brake_least);
        } else {
            let back = BACK_TO * self.edge;
            self.most = if self.most < back {
                (self.most + dt / pedals.brake_press).min(back)
            } else {
                (self.most + dt / pedals.brake_find).min(1.0)
            };
        }
        self.locking = locking;
        if value > self.most {
            (value - dt / pedals.brake_ease).max(self.most)
        } else {
            (value + dt / pedals.brake_press).min(self.most)
        }
    }
}

/// The most lock (0 to 1) a key asks for at `speed` m/s on ground that
/// gives the front tyres a side grip of `grip`: the lock that corners at
/// `limit_g`, or at `limit_grip` of that grip if it is less, and never
/// less than `least_angle` at the wheels. The lock is what a vehicle
/// that follows its front wheels would need, and `understeer` more for
/// what this one pushes wide by at that g.
pub fn steer_limit(
    steering: &Steering,
    keys: &KeySteering,
    (speed, grip): (f32, f32),
    wheelbase: f32,
    track: f32,
) -> f32 {
    let tightest = steering::curvature(steering, 1.0, wheelbase, track);
    let least = keys.least_angle.to_radians().tan() / wheelbase;
    let most_g = keys.limit_g.min(keys.limit_grip * grip);
    let cornering = most_g * GRAVITY / (speed * speed).max(1e-3);
    let wide = (keys.understeer * most_g).to_radians().tan() / wheelbase;
    ((cornering + wide).max(least) / tightest).min(1.0)
}

/// The most a slide is followed, radians at the road wheels.
const SLIDE_MOST: f32 = 1.0;

/// The lock (1 full left) that turns the front wheels the way the rear
/// axle is going, for what its tyres slip beyond `from`. `rear_slip` is
/// their slip angle, radians, positive drifting to the right, which the
/// wheels then turn to; `tightest` is the curvature at full lock.
pub fn slide_lock(rear_slip: f32, from: f32, wheelbase: f32, tightest: f32) -> f32 {
    let beyond = (rear_slip - rear_slip.clamp(-from, from)).clamp(-SLIDE_MOST, SLIDE_MOST);
    (-beyond.tan() / (wheelbase * tightest)).clamp(-1.0, 1.0)
}

/// What a slide of the rear asks of the hands, as locks (1 full left);
/// all nothing while the rear grips.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slide {
    /// Where the wheel comes back to with no key held.
    pub follow: f32,
    /// The steering help's opposite lock under a key held into the turn;
    /// nothing with the help off.
    pub help: f32,
    /// The lock that points the front wheels the way the rear is going.
    pub whole: f32,
}

impl Slide {
    /// For rear tyres that slip `rear_slip` radians (positive drifting
    /// to the right) and are at their peak at `peak` radians. `help`:
    /// the steering help is on.
    pub fn of(
        keys: &KeySteering,
        (rear_slip, peak): (f32, f32),
        help: bool,
        (wheelbase, tightest): (f32, f32),
    ) -> Self {
        let lock = |from: f32| slide_lock(rear_slip, from * peak, wheelbase, tightest);
        Self {
            follow: keys.slide_follow * lock(keys.slide_from),
            help: if help {
                keys.help_lock * lock(keys.help_from)
            } else {
                0.0
            },
            whole: lock(0.0),
        }
    }
}

/// What the keys ask of the wheel after `dt`: `key` is 1 (left), -1 or 0;
/// `steer` is what they asked a moment ago. A held key turns it at the
/// steering's rate towards the limit for the speed; let go, it comes back
/// to the middle at a rate that rises with the speed and with what the
/// front tyres carry (`front_load`, 1 at rest), and stays where it is at
/// a standstill. In a slide the middle is where the slide puts it
/// (`slide.follow`), and with the steering help a key held into the turn
/// turns the wheel a little the other way, while one held against the
/// slide may go as far as the slide does.
pub fn steer_by_keys(
    steering: &Steering,
    keys: &KeySteering,
    (steer, key): (f32, f32),
    (speed, front_load): (f32, f32),
    (limit, slide): (f32, Slide),
    dt: f32,
) -> f32 {
    if key != 0.0 {
        let wanted = if slide.help == 0.0 {
            key.signum() * limit
        } else if key.signum() == slide.help.signum() {
            key.signum() * limit.max(slide.whole.abs())
        } else {
            slide.help
        };
        return steering::turn_towards(steering, steer, wanted, speed, dt);
    }
    let pace = (speed.abs() / keys.centre_speed.max(0.1)).min(keys.centre_most);
    let step = keys.centre_rate * pace * front_load.clamp(0.0, 1.5) * dt;
    let centred = steer + (slide.follow - steer).clamp(-step, step);
    if slide.follow != 0.0 {
        // Into a slide the wheel goes as far as the slide does.
        return steering::turn_towards(steering, steer, centred, speed, dt);
    }
    // Faster than the limit allows, it is brought inside it all the same.
    steering::turn_towards(steering, centred, centred.clamp(-limit, limit), speed, dt)
}

/// The line the hands keep with no key held: the heading the vehicle had
/// when the wheel came back to the middle. Nobody drives with the wheel
/// clamped; what a driver does without thinking is here, and it is seen
/// on the wheel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    /// The heading kept, radians to the left of -Z.
    heading: Option<f32>,
}

impl Line {
    /// Whether a line is being kept.
    #[cfg(test)]
    pub fn kept(&self) -> bool {
        self.heading.is_some()
    }

    /// What is asked of the wheel after `dt`, as [`steer_by_keys`] has it
    /// while a key is held or the wheel is on its way back. After that
    /// the hands steer for the turn rate that takes the heading error out
    /// in `line_time`, within `line_most` of the lock. `heading` is
    /// radians to the left, `yaw_rate` rad/s to the left, `tightest` the
    /// curvature at full lock.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        steering: &Steering,
        keys: &KeySteering,
        (steer, key): (f32, f32),
        (speed, front_load): (f32, f32),
        (heading, yaw_rate): (f32, f32),
        (limit, tightest, slide): (f32, f32, Slide),
        dt: f32,
    ) -> f32 {
        let by_keys = || {
            steer_by_keys(
                steering,
                keys,
                (steer, key),
                (speed, front_load),
                (limit, slide),
                dt,
            )
        };
        // A slide is the hands' whole business while it lasts.
        if key != 0.0 || speed < keys.line_speed || slide.follow != 0.0 {
            self.heading = None;
            return by_keys();
        }
        let Some(line) = self.heading else {
            let steer = by_keys();
            if steer == 0.0 && yaw_rate.abs() < keys.line_settle {
                self.heading = Some(heading);
            }
            return steer;
        };
        let error = (line - heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        if error.abs() > keys.line_lost.to_radians() {
            // Knocked or slid off it: the wheel goes back to the middle
            // and the line is taken again where the vehicle settles.
            self.heading = None;
            return by_keys();
        }
        let wanted = (error / keys.line_time.max(1e-3) - yaw_rate) / (speed * tightest).max(1e-3);
        steering::turn_towards(
            steering,
            steer,
            wanted.clamp(-keys.line_most, keys.line_most),
            speed,
            dt,
        )
    }
}

/// The hand on the ignition key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyHand {
    /// Seconds the key has been held, while it is.
    held_for: Option<f32>,
    /// This press turned the ignition on, or has turned the starter: it
    /// does not turn the ignition off when let go.
    spent: bool,
}

/// Where the ignition switch is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Key {
    #[default]
    Off,
    On,
    Starting,
}

impl KeyHand {
    /// Steps the hand: `held` is the key down. A tap turns the ignition
    /// on, or off if it was on; held longer than `hold_s` with the
    /// ignition on and the engine not running it turns the starter for as
    /// long as it is held. Hands back the ignition and the starter.
    pub fn step(
        &mut self,
        (ignition, running): (bool, bool),
        held: bool,
        hold_s: f32,
        dt: f32,
    ) -> (bool, bool) {
        let mut ignition = ignition;
        match (self.held_for, held) {
            (None, true) => {
                self.held_for = Some(0.0);
                self.spent = !ignition;
                ignition = true;
            }
            (Some(time), true) => self.held_for = Some(time + dt),
            (Some(time), false) => {
                if !self.spent && time < hold_s {
                    ignition = false;
                }
                self.held_for = None;
            }
            (None, false) => {}
        }
        let starter = ignition && !running && self.held_for.is_some_and(|time| time >= hold_s);
        self.spent |= starter;
        (ignition, starter)
    }
}

/// Where the switch is for an ignition and a starter.
pub fn key_position(ignition: bool, starter: bool) -> Key {
    match (ignition, starter) {
        (false, _) => Key::Off,
        (true, false) => Key::On,
        (true, true) => Key::Starting,
    }
}

/// Cancels the indicator once the wheel has been turned its way and has
/// come back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Canceller {
    armed: bool,
}

impl Canceller {
    /// `steer` is the wheel, 1 full left. Hands back where the stalk is.
    pub fn step(&mut self, indicators: &Indicators, turn: Turn, steer: f32) -> Turn {
        let way = match turn {
            Turn::Off => {
                self.armed = false;
                return Turn::Off;
            }
            Turn::Left => steer,
            Turn::Right => -steer,
        };
        if way >= indicators.arm {
            self.armed = true;
        } else if self.armed && way <= indicators.cancel {
            self.armed = false;
            return Turn::Off;
        }
        turn
    }
}

/// Whether the indicator lamps are lit `since` seconds after they were
/// switched on: lit first, at `hz` flashes a second.
pub fn flashing(since: f32, hz: f32) -> bool {
    (since * hz).fract() < 0.5
}

/// Where a wiper arm is, as a share of its sweep, `phase` (0 to 1) of the
/// way through a sweep there and back.
pub fn wiper_sweep(phase: f32) -> f32 {
    0.5 - 0.5 * (phase * std::f32::consts::TAU).cos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    const DT: f32 = 1.0 / 60.0;
    const WHEELBASE: f32 = 2.380;
    const TRACK: f32 = 1.442;
    /// The rear grips: no slide.
    const GRIPPING: Slide = Slide {
        follow: 0.0,
        help: 0.0,
        whole: 0.0,
    };

    fn data() -> (&'static Steering, &'static KeySteering) {
        let chassis = jeep_def().chassis.as_ref().unwrap();
        (&chassis.steering, &chassis.controls.steering)
    }

    fn seconds(mut value: f32, held: bool, press: f32, release: f32) -> f32 {
        let mut steps = 0;
        while (held && value < 1.0) || (!held && value > 0.0) {
            value = pedal(value, held, press, release, DT);
            steps += 1;
        }
        steps as f32 * DT
    }

    /// While the rear grips nothing is asked; in a slide the released
    /// wheel goes the way the rear is going, further the further it
    /// slides, and the help turns against a key held into the turn but
    /// lets one held against the slide go past the limit.
    #[test]
    fn a_slide_of_the_rear_turns_the_wheel_into_it() {
        let (steering, keys) = data();
        let tightest = steering::curvature(steering, 1.0, WHEELBASE, TRACK);
        let frame = (WHEELBASE, tightest);
        let peak = 0.1;
        let within = Slide::of(keys, (0.9 * keys.slide_from * peak, peak), true, frame);
        assert!(within.follow == 0.0 && within.help == 0.0, "{within:?}");
        // The tail out to the left (the rear drifting right) in a left
        // turn: the wheel goes right.
        let small = Slide::of(keys, (0.25, peak), false, frame);
        let large = Slide::of(keys, (0.5, peak), false, frame);
        assert!(
            small.follow < 0.0 && large.follow < small.follow,
            "{small:?} {large:?}"
        );
        assert_eq!(small.help, 0.0);
        let mirrored = Slide::of(keys, (-0.25, peak), false, frame);
        assert!((mirrored.follow + small.follow).abs() < 1e-6);

        let helped = Slide::of(keys, (0.5, peak), true, frame);
        assert!(helped.help < 0.0 && helped.help.abs() <= helped.whole.abs());
        let limit = 0.2;
        let (mut released, mut into, mut against) = (0.3f32, 0.3f32, 0.3f32);
        for _ in 0..240 {
            let at = (15.0, 1.0);
            released = steer_by_keys(steering, keys, (released, 0.0), at, (limit, helped), DT);
            into = steer_by_keys(steering, keys, (into, 1.0), at, (limit, helped), DT);
            against = steer_by_keys(steering, keys, (against, -1.0), at, (limit, helped), DT);
        }
        assert!((released - helped.follow).abs() < 1e-3, "{released}");
        assert!((into - helped.help).abs() < 1e-3, "{into}");
        assert!(
            (against + limit.max(helped.whole.abs())).abs() < 1e-3,
            "{against}"
        );
        // Without the help the key into the turn has its way.
        let mut alone = 0.0;
        for _ in 0..240 {
            alone = steer_by_keys(
                steering,
                keys,
                (alone, 1.0),
                (15.0, 1.0),
                (limit, large),
                DT,
            );
        }
        assert!((alone - limit).abs() < 1e-3, "{alone}");
    }

    /// The keys ask for less on ground that grips less.
    #[test]
    fn the_keys_ask_less_on_loose_ground() {
        let (steering, keys) = data();
        let at = |grip: f32| steer_limit(steering, keys, (15.0, grip), WHEELBASE, TRACK);
        assert!(at(0.35) < at(0.65) && at(0.65) < at(0.9));
        // On tarmac the g limit rules, as before.
        assert_eq!(at(0.9), at(2.0));
    }

    /// The throttle is right down in 0.25 s and up in 0.15 s; the brake
    /// is on in 0.20 s (the jeep's data).
    #[test]
    fn pedals_ramp_at_their_rates() {
        let pedals = &jeep_def().chassis.as_ref().unwrap().controls.pedals;
        let near = |time: f32, wanted: f32| assert!((time - wanted).abs() <= DT + 1e-4, "{time}");
        near(
            seconds(0.0, true, pedals.throttle_press, pedals.throttle_release),
            0.25,
        );
        near(
            seconds(1.0, false, pedals.throttle_press, pedals.throttle_release),
            0.15,
        );
        near(
            seconds(0.0, true, pedals.brake_press, pedals.brake_release),
            0.20,
        );
        // Half pressed and let go, it comes up from where it was.
        let half = (0..8).fold(0.0, |value, _| pedal(value, true, 0.25, 0.15, DT));
        assert!(half > 0.5 && half < 0.6);
        assert!(pedal(half, false, 0.25, 0.15, DT) < half);
    }

    /// Full lock standing; on the move the lock for 0.6 g and what the
    /// jeep pushes wide by at 0.6 g; never less than `least_angle` at the
    /// wheels.
    #[test]
    fn the_steering_limit_follows_the_speed() {
        let (steering, keys) = data();
        let limit = |kmh: f32| steer_limit(steering, keys, (kmh / 3.6, 0.9), WHEELBASE, TRACK);
        assert_eq!(limit(0.0), 1.0);
        assert_eq!(limit(15.0), 1.0);
        let tightest = steering::curvature(steering, 1.0, WHEELBASE, TRACK);
        for kmh in [25.0, 40.0, 50.0, 60.0, 80.0, 100.0_f32] {
            let speed = kmh / 3.6;
            let wide = (keys.understeer * 0.6).to_radians().tan() / WHEELBASE;
            let g = (limit(kmh) * tightest - wide) * speed * speed / GRAVITY;
            assert!((g - 0.6).abs() < 1e-3, "{kmh} km/h: {g} g");
        }
        assert!(limit(25.0) > limit(40.0) && limit(40.0) > limit(50.0));
        // The least angle is below what 0.6 g asks for at any speed the
        // jeep reaches (the handoff's 4 degrees were 0.83 g at 60 km/h
        // and more than the tyres have at 80: a held key spun it).
        let angle = (limit(300.0) * tightest * WHEELBASE).atan().to_degrees();
        assert!((angle - keys.least_angle).abs() < 0.05, "300 km/h: {angle}");
        assert!(keys.least_angle <= 1.0);
    }

    /// A held key stays inside the limit; lock to lock takes 1.0 s
    /// standing and 2.5 s at 60 km/h.
    #[test]
    fn a_held_key_turns_at_the_steerings_rate() {
        let (steering, keys) = data();
        let time = |speed: f32| {
            let (mut steer, mut steps) = (-1.0, 0);
            while steer < 1.0 - 1e-5 {
                steer = steer_by_keys(
                    steering,
                    keys,
                    (steer, 1.0),
                    (speed, 1.0),
                    (1.0, GRIPPING),
                    DT,
                );
                steps += 1;
            }
            steps as f32 * DT
        };
        assert!((time(0.0) - 1.0).abs() < 0.03, "{}", time(0.0));
        assert!(
            (time(60.0 / 3.6) - 2.5).abs() < 0.06,
            "{}",
            time(60.0 / 3.6)
        );
        // At 80 km/h a key held for five seconds never asks for more than
        // the limit.
        let speed = 80.0 / 3.6;
        let limit = steer_limit(steering, keys, (speed, 0.9), WHEELBASE, TRACK);
        let mut steer = 0.0;
        for _ in 0..300 {
            steer = steer_by_keys(
                steering,
                keys,
                (steer, 1.0),
                (speed, 1.0),
                (limit, GRIPPING),
                DT,
            );
            assert!(steer <= limit + 1e-6);
        }
        assert!((steer - limit).abs() < 1e-5);
    }

    /// Let go, the wheel comes back faster the faster the jeep goes and
    /// the more the front tyres carry, and not at all standing.
    #[test]
    fn the_wheel_centres_with_speed_and_load() {
        let (steering, keys) = data();
        let after = |speed: f32, load: f32| {
            (0..30).fold(0.5, |steer, _| {
                steer_by_keys(
                    steering,
                    keys,
                    (steer, 0.0),
                    (speed, load),
                    (1.0, GRIPPING),
                    DT,
                )
            })
        };
        assert_eq!(after(0.0, 1.0), 0.5);
        let (slow, fast) = (after(5.0, 1.0), after(10.0, 1.0));
        assert!(slow < 0.5 && fast < slow, "{slow} {fast}");
        assert!(after(10.0, 0.5) > fast);
        assert_eq!(after(10.0, 0.0), 0.5);
        // It stops in the middle and does not cross it.
        let settled = (0..600).fold(-0.5, |steer, _| {
            steer_by_keys(
                steering,
                keys,
                (steer, 0.0),
                (15.0, 1.0),
                (1.0, GRIPPING),
                DT,
            )
        });
        assert_eq!(settled, 0.0);
    }

    /// With no key held the hands keep the heading: they steer back to
    /// it within their small share of the lock, not below their speed,
    /// not while a key is held, and they let a line go that is far off.
    #[test]
    fn the_hands_keep_the_line() {
        let (steering, keys) = data();
        let tightest = steering::curvature(steering, 1.0, WHEELBASE, TRACK);
        let speed = 60.0 / 3.6;
        let step = |line: &mut Line, steer, key, speed, heading: f32, yaw| {
            line.step(
                steering,
                keys,
                (steer, key),
                (speed, 1.0),
                (heading, yaw),
                (1.0, tightest, GRIPPING),
                DT,
            )
        };
        let mut line = Line::default();
        // Slow, or turning: no line yet.
        assert_eq!(step(&mut line, 0.0, 0.0, 1.0, 0.0, 0.0), 0.0);
        assert!(!line.kept());
        assert_eq!(step(&mut line, 0.0, 0.0, speed, 0.0, 0.1), 0.0);
        assert!(!line.kept());
        // Settled: taken, and nothing asked while on it.
        assert_eq!(step(&mut line, 0.0, 0.0, speed, 0.2, 0.0), 0.0);
        assert!(line.kept());
        // Half a degree to the right of it: steered left, a little.
        let mut steer = 0.0;
        for _ in 0..120 {
            steer = step(
                &mut line,
                steer,
                0.0,
                speed,
                0.2 - 0.5_f32.to_radians(),
                0.0,
            );
        }
        assert!(steer > 0.0 && steer <= keys.line_most, "{steer}");
        // Turning back towards it fast enough already: the wheel eases.
        let eased = step(
            &mut line,
            steer,
            0.0,
            speed,
            0.2 - 0.5_f32.to_radians(),
            0.2,
        );
        assert!(eased < steer);
        // A key takes the wheel and the line is forgotten.
        assert!(step(&mut line, steer, -1.0, speed, 0.0, 0.0) < steer);
        assert!(!line.kept());
        // Far off the line it is let go.
        step(&mut line, 0.0, 0.0, speed, 0.0, 0.0);
        assert!(line.kept());
        step(&mut line, 0.0, 0.0, speed, 0.3, 0.0);
        assert!(!line.kept());
    }

    /// Off, on, starting: a tap turns it on, a hold cranks, letting go
    /// leaves it on, a tap turns it off.
    #[test]
    fn the_key_taps_and_holds() {
        let hold = 0.3;
        let mut hand = KeyHand::default();
        let mut state = (false, false);
        let run = |hand: &mut KeyHand, state: &mut (bool, bool), running, held, steps| {
            for _ in 0..steps {
                *state = hand.step((state.0, running), held, hold, DT);
            }
        };
        // A tap: on, and it stays on.
        run(&mut hand, &mut state, false, true, 3);
        assert_eq!(key_position(state.0, state.1), Key::On);
        run(&mut hand, &mut state, false, false, 3);
        assert_eq!(key_position(state.0, state.1), Key::On);
        // Held: the starter after the hold, for as long as it is held.
        run(&mut hand, &mut state, false, true, 10);
        assert_eq!(key_position(state.0, state.1), Key::On);
        run(&mut hand, &mut state, false, true, 20);
        assert_eq!(key_position(state.0, state.1), Key::Starting);
        // Let go before it catches: on, not running.
        run(&mut hand, &mut state, false, false, 3);
        assert_eq!(key_position(state.0, state.1), Key::On);
        // Held again and it catches: the starter lets go by itself.
        run(&mut hand, &mut state, false, true, 30);
        assert!(state.1);
        run(&mut hand, &mut state, true, true, 2);
        assert_eq!(state, (true, false));
        run(&mut hand, &mut state, true, false, 2);
        assert_eq!(state, (true, false));
        // A tap with the engine running: off.
        run(&mut hand, &mut state, true, true, 3);
        assert!(state.0);
        run(&mut hand, &mut state, true, false, 1);
        assert_eq!(key_position(state.0, state.1), Key::Off);
        // From off, one long press turns it on and cranks.
        run(&mut hand, &mut state, false, true, 30);
        assert_eq!(key_position(state.0, state.1), Key::Starting);
        run(&mut hand, &mut state, false, false, 1);
        assert_eq!(key_position(state.0, state.1), Key::On);
    }

    /// The indicator stays on until the wheel has been turned its way and
    /// has come back.
    #[test]
    fn the_indicator_cancels_after_the_turn() {
        let indicators = &jeep_def().chassis.as_ref().unwrap().controls.indicators;
        let mut canceller = Canceller::default();
        let mut step = |turn, steer| canceller.step(indicators, turn, steer);
        // Straight on, and a wobble: it stays.
        assert_eq!(step(Turn::Left, 0.0), Turn::Left);
        assert_eq!(step(Turn::Left, 0.1), Turn::Left);
        assert_eq!(step(Turn::Left, 0.0), Turn::Left);
        // Turning the other way does not cancel it.
        assert_eq!(step(Turn::Left, -0.6), Turn::Left);
        assert_eq!(step(Turn::Left, 0.0), Turn::Left);
        // Into the turn, and back out of it.
        assert_eq!(step(Turn::Left, 0.6), Turn::Left);
        assert_eq!(step(Turn::Left, 0.2), Turn::Left);
        assert_eq!(step(Turn::Left, 0.04), Turn::Off);
        // The right one, the other way.
        assert_eq!(step(Turn::Right, -0.5), Turn::Right);
        assert_eq!(step(Turn::Right, 0.0), Turn::Off);
        // Switched off by hand it forgets.
        assert_eq!(step(Turn::Left, 0.6), Turn::Left);
        assert_eq!(step(Turn::Off, 0.6), Turn::Off);
        assert_eq!(step(Turn::Left, 0.0), Turn::Left);
    }

    #[test]
    fn the_flasher_and_the_wipers_keep_time() {
        // 1.5 Hz: lit for a third of a second, dark for a third.
        assert!(flashing(0.0, 1.5) && flashing(0.3, 1.5));
        assert!(!flashing(0.4, 1.5) && !flashing(0.6, 1.5));
        assert!(flashing(0.7, 1.5));
        // Parked at the start and the end of a sweep, across in the
        // middle.
        assert!(wiper_sweep(0.0).abs() < 1e-6);
        assert!((wiper_sweep(0.5) - 1.0).abs() < 1e-6);
        assert!(wiper_sweep(1.0).abs() < 1e-5);
    }
}
