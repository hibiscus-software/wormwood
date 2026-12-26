/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The engine as plain functions of numbers: the torque curve, friction,
//! the idle circuit, the limiter, the starter, and what it burns.
//!
//! Torque at the flywheel is the curve at the engine's speed times the
//! throttle, less the friction for the share of the throttle that is
//! closed: the curve is what the engine gives wide open, friction and all,
//! and the friction figure is what it takes with the throttle shut.

use std::f32::consts::TAU;

use crate::vehicle::definition::powertrain::{Cooling, Engine, Fuel};

/// rad/s to rpm.
pub fn rpm(speed: f32) -> f32 {
    speed * 60.0 / TAU
}

/// rpm to rad/s.
pub fn rad_s(rpm: f32) -> f32 {
    rpm * TAU / 60.0
}

/// Torque with the throttle wide open at `rpm`, N m.
pub fn full_torque(engine: &Engine, rpm: f32) -> f32 {
    let curve = &engine.torque_curve;
    let (first, last) = (curve[0], curve[curve.len() - 1]);
    if rpm <= first.0 {
        // Down to nothing at a standstill, as the square of the speed: at
        // the starter's speed it fires weakly, enough to run up by itself
        // and not enough to pull the vehicle with it.
        let share = (rpm / first.0).max(0.0);
        return engine.torque_scale * first.1 * share * share;
    }
    if rpm >= last.0 {
        return engine.torque_scale * last.1;
    }
    let above = curve.partition_point(|&(at, _)| at <= rpm);
    let ((low, from), (high, to)) = (curve[above - 1], curve[above]);
    engine.torque_scale * (from + (to - from) * (rpm - low) / (high - low))
}

/// What the engine takes to turn at `rpm` with the throttle closed, N m.
pub fn friction(engine: &Engine, rpm: f32) -> f32 {
    engine.friction + engine.friction_per_rpm * rpm.abs()
}

/// The throttle the idle circuit holds by itself at `rpm`: what balances
/// the friction at idle, more as the engine sags below it and none a
/// little above it, and never more than its authority, so an engine
/// dragged down far enough stalls.
pub fn idle_throttle(engine: &Engine, rpm: f32) -> f32 {
    let idle = engine.idle_rpm;
    let (drag, pull) = (friction(engine, idle), full_torque(engine, idle));
    let holds = drag / (drag + pull);
    (holds + engine.idle_gain * (idle - rpm) / idle).clamp(0.0, engine.idle_authority)
}

/// The share of the fuel the limiter leaves at `rpm`: all of it below the
/// band, none above.
pub fn limiter(engine: &Engine, rpm: f32) -> f32 {
    let top = engine.limit_rpm + 0.5 * engine.limit_band_rpm;
    ((top - rpm) / engine.limit_band_rpm).clamp(0.0, 1.0)
}

/// How long the engine must turn above its catching speed before it
/// fires, at this coolant temperature.
pub fn catch_time(engine: &Engine, cooling: &Cooling, temperature: f32) -> f32 {
    let warm = (temperature / cooling.thermostat_c).clamp(0.0, 1.0);
    engine.catch_cold_s + (engine.catch_warm_s - engine.catch_cold_s) * warm
}

/// Litres an hour for `power` watts at the flywheel (not below none).
pub fn fuel_rate(fuel: &Fuel, power: f32) -> f32 {
    fuel.idle_lph + fuel.per_kwh * power.max(0.0) / 1000.0
}

/// Oil pressure, kgf/cm²: it rises with the engine's speed to the relief
/// valve's setting and is thinner hot than cold.
pub fn oil_pressure(cooling: &Cooling, rpm: f32, temperature: f32) -> f32 {
    if rpm <= 0.0 {
        return 0.0;
    }
    let warm = (temperature / cooling.thermostat_c).clamp(0.0, 1.0);
    let thin = 1.3 - 0.3 * warm;
    ((0.6 + 3.4 * (rpm / 2500.0).min(1.0)) * thin).min(4.5)
}

/// What is asked of the engine in a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Firing {
    /// It burns fuel.
    pub running: bool,
    /// The driver's throttle with the hand throttle, 0 to 1.
    pub throttle: f32,
    /// The share of its turns that get fuel: 1, or less as the
    /// carburettor's bowl runs dry.
    pub fuel: f32,
    /// The share of the starter's torque the battery gives; 0 with the
    /// starter off.
    pub starter: f32,
    /// The share of the starter's free speed a tired or cold battery
    /// turns it at.
    pub starter_speed: f32,
    /// The share of its torque the engine gives as it is: worn, hot,
    /// lean, a cylinder short (handoff V7).
    pub power: f32,
    /// The share of its turns that get a spark, and what salts which
    /// ones do not.
    pub spark: f32,
    pub salt: u32,
    /// What is added to the speed the idle circuit holds, rpm.
    pub idle_shift: f32,
    /// A dead cylinder: the share of the lugging shudder it shakes with
    /// at any speed, once a turn.
    pub shake: f32,
}

impl Default for Firing {
    /// A stopped, sound engine.
    fn default() -> Self {
        Self {
            running: false,
            throttle: 0.0,
            fuel: 0.0,
            starter: 0.0,
            starter_speed: 1.0,
            power: 1.0,
            spark: 1.0,
            salt: 0,
            idle_shift: 0.0,
            shake: 0.0,
        }
    }
}

/// What the engine does at one speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turned {
    /// N m on the crank, friction included.
    pub torque: f32,
    /// What holds a stopped engine still, N m: compression and friction,
    /// which give way only to more than this.
    pub hold: f32,
    /// The throttle in effect, with the idle circuit and the limiter.
    pub throttle: f32,
}

/// Whether turn number `turn` of the crank gets fuel when only `share` of
/// them do. The same turns miss every time, so a run can be repeated.
pub fn fires(turn: u32, share: f32) -> bool {
    let scrambled = turn.wrapping_mul(2_654_435_761) >> 16 & 0xff;
    (scrambled as f32 + 0.5) / 256.0 < share
}

/// The engine at `speed` rad/s, `angle` radians and `turn` whole turns
/// round.
pub fn turn(engine: &Engine, firing: &Firing, speed: f32, angle: f32, turn: u32) -> Turned {
    let at = rpm(speed);
    let free = engine.starter_rpm * firing.starter_speed;
    // No battery turns it at no speed: nothing, and not 0 / 0, which
    // went on into the driveline as a NaN and stopped the game (found by
    // handoff VT1c's check of the key with the battery out).
    let starter = if free > 0.0 {
        firing.starter * engine.starter_torque * (1.0 - at / free).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if !firing.running {
        // Turned over, not firing: compression and friction hold it still
        // and, once it turns, the friction drags on it.
        let turning = (at.abs() / 60.0).min(1.0);
        return Turned {
            torque: starter - engine.friction_per_rpm * at,
            hold: engine.compression + (engine.friction - engine.compression) * turning,
            throttle: 0.0,
        };
    }
    let fed = fires(turn, firing.fuel) && fires(turn.wrapping_add(firing.salt), firing.spark);
    let fed = if fed { 1.0 } else { 0.0 };
    // The idle circuit opens further for an engine that gives less: a
    // worn one idles rough, not at half speed.
    let idle = idle_throttle(engine, at - firing.idle_shift);
    let idle = if firing.power < 1.0 && firing.power > 0.0 {
        (idle / firing.power).min(1.0)
    } else {
        idle
    };
    let open = firing.throttle.clamp(0.0, 1.0).max(idle);
    let throttle = open * limiter(engine, at) * fed;
    // What it does not give of its torque it takes as friction: an
    // engine with no power left is only dragged round.
    let pulls = throttle * firing.power;
    let mut torque =
        pulls * full_torque(engine, at) - (1.0 - pulls) * friction(engine, at) + starter;
    torque += engine.lug_shudder * firing.shake * angle.sin();
    // Lugged below idle it fires unevenly: two pulses a turn.
    let lug = ((engine.idle_rpm - at) / (engine.idle_rpm - engine.stall_rpm)).clamp(0.0, 1.0);
    torque += engine.lug_shudder * lug * lug * (2.0 * angle).sin();
    Turned {
        torque,
        hold: 0.0,
        throttle,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The UAZ-469's engine as handoff V3 gives it.
    pub fn umz451() -> Engine {
        Engine {
            idle_rpm: 700.0,
            limit_rpm: 4500.0,
            limit_band_rpm: 200.0,
            stall_rpm: 350.0,
            torque_curve: vec![
                (600.0, 120.0),
                (1000.0, 145.0),
                (1500.0, 160.0),
                (2200.0, 167.0),
                (3000.0, 158.0),
                (4000.0, 131.0),
                (4500.0, 110.0),
            ],
            torque_scale: 1.0,
            friction: 15.0,
            friction_per_rpm: 0.012,
            inertia: 0.25,
            idle_authority: 0.35,
            idle_gain: 2.0,
            lug_shudder: 40.0,
            compression: 120.0,
            starter_torque: 150.0,
            starter_rpm: 400.0,
            catch_rpm: 250.0,
            catch_warm_s: 0.6,
            catch_cold_s: 1.5,
            backfire_rpm: 3000.0,
            backfire_chance: 0.05,
        }
    }

    #[test]
    fn the_torque_curve_is_read_between_its_entries() {
        let engine = umz451();
        for &(at, torque) in &engine.torque_curve {
            assert!((full_torque(&engine, at) - torque).abs() < 1e-3, "{at}");
        }
        // Half way between two entries, and off both ends.
        assert!((full_torque(&engine, 800.0) - 132.5).abs() < 1e-3);
        assert!((full_torque(&engine, 2600.0) - 162.5).abs() < 1e-3);
        assert!((full_torque(&engine, 3500.0) - 144.5).abs() < 1e-3);
        assert!((full_torque(&engine, 300.0) - 30.0).abs() < 1e-3);
        assert_eq!(full_torque(&engine, 0.0), 0.0);
        assert_eq!(full_torque(&engine, -50.0), 0.0);
        assert_eq!(full_torque(&engine, 6000.0), 110.0);
        // The peak is 167 N m at 2,200 rpm, and power peaks at 4,000:
        // 131 N m there is 55 kW.
        let peak = (0..=45)
            .map(|step| full_torque(&engine, step as f32 * 100.0))
            .fold(0.0, f32::max);
        assert_eq!(peak, 167.0);
        let power = |at: f32| full_torque(&engine, at) * rad_s(at);
        assert!((power(4000.0) - 54_900.0).abs() < 100.0);
        assert!(power(4000.0) > power(3500.0) && power(4000.0) > power(4500.0));
    }

    #[test]
    fn the_idle_circuit_balances_friction_at_idle() {
        let engine = umz451();
        let firing = Firing {
            running: true,
            fuel: 1.0,
            ..Default::default()
        };
        // No net torque at idle (the shudder is nothing there).
        let idle = turn(&engine, &firing, rad_s(700.0), 0.0, 0);
        assert!(idle.torque.abs() < 1e-3, "{idle:?}");
        // It pulls back up from below and lets go above.
        assert!(turn(&engine, &firing, rad_s(650.0), 0.0, 0).torque > 5.0);
        assert!(turn(&engine, &firing, rad_s(800.0), 0.0, 0).torque < -5.0);
        // And never with more than its authority.
        assert_eq!(idle_throttle(&engine, 100.0), 0.35);
    }

    #[test]
    fn full_throttle_gives_the_curve_and_a_closed_one_the_friction() {
        let engine = umz451();
        let mut firing = Firing {
            running: true,
            throttle: 1.0,
            fuel: 1.0,
            ..Default::default()
        };
        let open = turn(&engine, &firing, rad_s(2200.0), 0.0, 0);
        assert!((open.torque - 167.0).abs() < 1e-3);
        firing.throttle = 0.0;
        let shut = turn(&engine, &firing, rad_s(2200.0), 0.0, 0);
        assert!((shut.torque + 15.0 + 0.012 * 2200.0).abs() < 1e-3);
    }

    #[test]
    fn the_limiter_cuts_the_fuel_softly() {
        let engine = umz451();
        assert_eq!(limiter(&engine, 4300.0), 1.0);
        assert!((limiter(&engine, 4500.0) - 0.5).abs() < 1e-6);
        assert_eq!(limiter(&engine, 4700.0), 0.0);
    }

    #[test]
    fn a_stopped_engine_holds_against_its_compression() {
        let engine = umz451();
        let stopped = turn(&engine, &Firing::default(), 0.0, 0.0, 0);
        assert_eq!((stopped.torque, stopped.hold), (0.0, 120.0));
        // Turning, only its friction is left.
        let dragged = turn(&engine, &Firing::default(), rad_s(200.0), 0.0, 0);
        assert_eq!(dragged.hold, 15.0);
        assert!((dragged.torque + 2.4).abs() < 1e-4);
    }

    #[test]
    fn fuel_is_drained_at_the_idle_rate_and_by_the_power() {
        let fuel = Fuel {
            tank_l: 39.0,
            idle_lph: 1.2,
            per_kwh: 0.8,
            bowl_l: 0.015,
        };
        assert_eq!(fuel_rate(&fuel, 0.0), 1.2);
        assert_eq!(fuel_rate(&fuel, -4000.0), 1.2);
        assert!((fuel_rate(&fuel, 10_000.0) - 9.2).abs() < 1e-5);
    }

    #[test]
    fn a_dry_bowl_misses_turns() {
        assert!((0..500).all(|turn| fires(turn, 1.0)));
        assert!((0..500).all(|turn| !fires(turn, 0.0)));
        let fired = (0..2000).filter(|&turn| fires(turn, 0.4)).count();
        assert!((700..900).contains(&fired), "{fired}");
    }
}
