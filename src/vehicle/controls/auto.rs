/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The gearbox that changes by itself (the setting `automatic_gearbox`):
//! which gear a driver who knows the vehicle would have the lever in, as
//! a function of numbers.
//!
//! It goes by the road speed, not by the engine's: by what the engine
//! would turn at in each gear at this speed. The engine's own speed
//! flares while the clutch slips, pulling away and through every change,
//! and a gearbox that follows it changes when it should not. And it goes
//! by the foot: with the throttle well down a gear is held until the
//! engine is near its power, with a light foot it is changed early, and
//! a foot put down in too high a gear takes the next one down.
//!
//! It also turns the vehicle round ([`turn_round`]): the brake key held
//! at a standstill takes reverse, and from then on that key is the
//! throttle and the throttle key the brake ([`Keys::feet`]), until the
//! throttle key held at a standstill takes first again.

use crate::vehicle::definition::{controls::Gate, powertrain::Gear};

/// The throttle from which a gear is held longer, and at which it is held
/// longest.
const LIGHT_FOOT: f32 = 0.35;
const HEAVY_FOOT: f32 = 0.85;
/// Seconds over which the gearbox takes the throttle (its time constant):
/// a key is down or up, and a tapped one is a light foot.
pub const FOOT_TIME: f32 = 0.4;
/// The throttle that takes a gear out of neutral.
const ASKED_TO_GO: f32 = 0.05;

/// The speed, m/s, below which the vehicle counts as standing, and the
/// seconds a key is held there before the gearbox turns it round: a stop
/// is a stop first.
pub const STANDING: f32 = 0.3;
pub const TURN_ROUND: f32 = 0.3;

/// The two keys that go and stop, as they are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub throttle: bool,
    pub brake: bool,
}

impl Keys {
    /// What the feet do for the keys with that gear in: the throttle
    /// pedal, then the brake pedal. In reverse the brake key is the way
    /// the vehicle goes, so it is the throttle, and the throttle key
    /// stops it.
    pub fn feet(self, lever: Gear) -> (bool, bool) {
        if lever == Gear::Reverse {
            (self.brake, self.throttle)
        } else {
            (self.throttle, self.brake)
        }
    }
}

/// The gear that turns the vehicle round, if the keys ask for it now:
/// reverse for the brake key held alone at a standstill, first for the
/// throttle key held alone at a standstill in reverse.
pub fn turn_round(lever: Gear, speed: f32, keys: Keys) -> Option<Gear> {
    if speed.abs() > STANDING || keys.throttle == keys.brake {
        return None;
    }
    match (lever, keys.brake) {
        (Gear::Reverse, false) => Some(Gear::First),
        (Gear::Reverse, true) => None,
        (_, true) => Some(Gear::Reverse),
        (_, false) => None,
    }
}

/// What the gearbox looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// The gear the lever is in.
    pub lever: Gear,
    /// The driver's throttle, 0 to 1, as it has been lately
    /// ([`FOOT_TIME`]).
    pub throttle: f32,
    /// Forward speed, m/s.
    pub speed: f32,
    /// The speed below which first goes in (it has no synchromesh).
    pub crash_speed: f32,
    /// The highest gear the box has.
    pub top: Gear,
}

/// The engine speed a gear is changed up at with this much throttle.
pub fn up_rpm(gate: &Gate, throttle: f32) -> f32 {
    let foot = ((throttle - LIGHT_FOOT) / (HEAVY_FOOT - LIGHT_FOOT)).clamp(0.0, 1.0);
    gate.auto_up_easy_rpm + (gate.auto_up_rpm - gate.auto_up_easy_rpm) * foot
}

/// The gear to have the lever in. `rpm_in` is what the engine turns at in
/// a gear at this road speed. Reverse is left as it is (it is taken and
/// left by [`turn_round`], or by the lever), and so is neutral until the
/// throttle is pressed.
pub fn choose(gate: &Gate, seen: &Seen, rpm_in: impl Fn(Gear) -> f32) -> Gear {
    let slow = seen.speed.abs() <= seen.crash_speed;
    let up = up_rpm(gate, seen.throttle);
    match seen.lever {
        Gear::Reverse => Gear::Reverse,
        Gear::Neutral => {
            if seen.throttle <= ASKED_TO_GO || seen.speed < -seen.crash_speed {
                Gear::Neutral
            } else if slow {
                Gear::First
            } else {
                // Rolling: the lowest gear the engine is not past its
                // change in.
                (2..seen.top.number())
                    .map(Gear::numbered)
                    .find(|gear| rpm_in(*gear) < up)
                    .unwrap_or(seen.top)
            }
        }
        lever => {
            let rpm = rpm_in(lever);
            let lower = lever.stepped(-1);
            // First is taken again only at a crawl.
            let may_go_down = match lever {
                Gear::First => false,
                Gear::Second => slow,
                _ => true,
            };
            if rpm > up && lever != seen.top {
                lever.stepped(1)
            } else if may_go_down
                && (rpm < gate.auto_down_rpm
                    || (seen.throttle >= HEAVY_FOOT && rpm_in(lower) < gate.auto_kick_rpm))
            {
                lower
            } else {
                lever
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::{powertrain::engine, tests::jeep_def};

    /// The jeep's gate, and what its engine turns at in a gear at a road
    /// speed in high range.
    fn jeep() -> (Gate, impl Fn(f32) -> Box<dyn Fn(Gear) -> f32>, f32) {
        let def = jeep_def();
        let chassis = def.chassis.as_ref().unwrap();
        let train = chassis.powertrain.clone();
        let radius = def.wheels.radius;
        let rpm_at = move |speed: f32| -> Box<dyn Fn(Gear) -> f32> {
            let train = train.clone();
            Box::new(move |gear: Gear| {
                let ratio =
                    train.gearbox.ratio(gear) * train.transfer.high * train.transfer.final_drive;
                engine::rpm(ratio * speed / radius)
            })
        };
        (
            chassis.controls.gate.clone(),
            rpm_at,
            chassis.powertrain.gearbox.crash_speed,
        )
    }

    /// The speed, m/s, at which the engine turns at `rpm` in `gear`.
    fn speed_at(rpm_at: &impl Fn(f32) -> Box<dyn Fn(Gear) -> f32>, gear: Gear, rpm: f32) -> f32 {
        rpm / rpm_at(1.0)(gear)
    }

    #[test]
    fn a_heavy_foot_holds_a_gear_and_a_light_one_changes_early() {
        let (gate, rpm_at, crash_speed) = jeep();
        let seen = |lever, throttle, speed| Seen {
            lever,
            throttle,
            speed,
            crash_speed,
            top: Gear::Fourth,
        };
        let at = |gear, rpm| speed_at(&rpm_at, gear, rpm);
        let between = 0.5 * (gate.auto_up_easy_rpm + gate.auto_up_rpm);
        for gear in [Gear::First, Gear::Second, Gear::Third] {
            let speed = at(gear, between);
            let auto = |throttle| choose(&gate, &seen(gear, throttle, speed), rpm_at(speed));
            assert_eq!(auto(1.0), gear, "held with the foot down");
            assert_eq!(auto(0.2), gear.stepped(1), "changed with a light foot");
            let speed = at(gear, gate.auto_up_rpm + 50.0);
            assert_eq!(
                choose(&gate, &seen(gear, 1.0, speed), rpm_at(speed)),
                gear.stepped(1)
            );
        }
        // Fourth is the last.
        let speed = at(Gear::Fourth, gate.auto_up_rpm + 300.0);
        assert_eq!(
            choose(&gate, &seen(Gear::Fourth, 1.0, speed), rpm_at(speed)),
            Gear::Fourth
        );
    }

    /// A change up never lands where the next look would change down
    /// again, with a light foot or a heavy one: no hunting.
    #[test]
    fn a_change_does_not_ask_for_the_one_back() {
        let (gate, rpm_at, crash_speed) = jeep();
        for throttle in [0.0, 0.2, 0.5, 0.7, 1.0] {
            for gear in [Gear::First, Gear::Second, Gear::Third] {
                // Just changed up, and the speed fell a tenth on the way.
                let speed = 0.9 * speed_at(&rpm_at, gear, up_rpm(&gate, throttle) + 1.0);
                let seen = Seen {
                    lever: gear.stepped(1),
                    throttle,
                    speed,
                    crash_speed,
                    top: Gear::Fourth,
                };
                assert_eq!(
                    choose(&gate, &seen, rpm_at(speed)),
                    gear.stepped(1),
                    "{} at throttle {throttle}",
                    gear.name()
                );
            }
        }
    }

    #[test]
    fn it_changes_down_before_the_engine_lugs_and_when_the_foot_goes_down() {
        let (gate, rpm_at, crash_speed) = jeep();
        let seen = |lever, throttle, speed| Seen {
            lever,
            throttle,
            speed,
            crash_speed,
            top: Gear::Fourth,
        };
        let lugging = speed_at(&rpm_at, Gear::Fourth, gate.auto_down_rpm - 50.0);
        assert_eq!(
            choose(&gate, &seen(Gear::Fourth, 0.0, lugging), rpm_at(lugging)),
            Gear::Third
        );
        // Kickdown: 1,600 rpm in fourth is 2,500 in third.
        let easy = speed_at(&rpm_at, Gear::Fourth, 1600.0);
        assert_eq!(
            choose(&gate, &seen(Gear::Fourth, 0.5, easy), rpm_at(easy)),
            Gear::Fourth
        );
        assert_eq!(
            choose(&gate, &seen(Gear::Fourth, 1.0, easy), rpm_at(easy)),
            Gear::Third
        );
        // Second gives way to first only at a crawl, whatever the foot.
        let rolling = 2.0 * crash_speed;
        for throttle in [0.0, 1.0] {
            assert_eq!(
                choose(
                    &gate,
                    &seen(Gear::Second, throttle, rolling),
                    rpm_at(rolling)
                ),
                Gear::Second
            );
        }
        let crawl = 0.5 * crash_speed;
        assert_eq!(
            choose(&gate, &seen(Gear::Second, 0.0, crawl), rpm_at(crawl)),
            Gear::First
        );
        assert_eq!(
            choose(&gate, &seen(Gear::First, 0.0, 0.0), rpm_at(0.0)),
            Gear::First
        );
    }

    /// The brake key held alone at a standstill takes reverse, the
    /// throttle key held alone at a standstill in reverse takes first,
    /// and in reverse the two keys change feet.
    #[test]
    fn the_keys_turn_it_round_at_a_standstill() {
        let back = Keys {
            throttle: false,
            brake: true,
        };
        let ahead = Keys {
            throttle: true,
            brake: false,
        };
        let both = Keys {
            throttle: true,
            brake: true,
        };
        for lever in [Gear::Neutral, Gear::First, Gear::Second] {
            assert_eq!(turn_round(lever, 0.0, back), Some(Gear::Reverse));
            assert_eq!(turn_round(lever, 0.2, back), Some(Gear::Reverse));
            assert_eq!(turn_round(lever, 2.0, back), None, "still rolling");
            assert_eq!(turn_round(lever, 0.0, ahead), None);
            assert_eq!(turn_round(lever, 0.0, both), None);
            assert_eq!(turn_round(lever, 0.0, Keys::default()), None);
            assert_eq!(ahead.feet(lever), (true, false));
        }
        assert_eq!(turn_round(Gear::Reverse, 0.0, ahead), Some(Gear::First));
        assert_eq!(turn_round(Gear::Reverse, -2.0, ahead), None, "braking");
        assert_eq!(turn_round(Gear::Reverse, 0.0, back), None);
        assert_eq!(turn_round(Gear::Reverse, 0.0, both), None);
        assert_eq!(back.feet(Gear::Reverse), (true, false));
        assert_eq!(ahead.feet(Gear::Reverse), (false, true));
    }

    #[test]
    fn neutral_waits_for_the_throttle_and_reverse_is_left_alone() {
        let (gate, rpm_at, crash_speed) = jeep();
        let seen = |lever, throttle, speed| Seen {
            lever,
            throttle,
            speed,
            crash_speed,
            top: Gear::Fourth,
        };
        assert_eq!(
            choose(&gate, &seen(Gear::Neutral, 0.0, 0.0), rpm_at(0.0)),
            Gear::Neutral
        );
        assert_eq!(
            choose(&gate, &seen(Gear::Neutral, 0.5, 0.0), rpm_at(0.0)),
            Gear::First
        );
        // Rolling at 50 km/h in neutral: straight into a gear that fits.
        let rolling = 50.0 / 3.6;
        let taken = choose(&gate, &seen(Gear::Neutral, 0.5, rolling), rpm_at(rolling));
        assert!(matches!(taken, Gear::Third | Gear::Fourth), "{taken:?}");
        for (throttle, speed) in [(0.0, 0.0), (1.0, 0.0), (1.0, -3.0)] {
            assert_eq!(
                choose(&gate, &seen(Gear::Reverse, throttle, speed), rpm_at(speed)),
                Gear::Reverse
            );
        }
    }
}
