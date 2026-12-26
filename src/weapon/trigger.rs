/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The hand on the trigger (handoff W5): when a press of the fire button
//! becomes a press of the trigger, and where the trigger finger is
//! meanwhile. No ECS and no input in it: whoever owns a character steps
//! a [`TriggerHand`] each frame with what the button and the body are
//! doing ([`Pull`]) and passes on what it asks of the action
//! ([`super::fire::Ask`]); the player does in `player::weapon`.
//!
//! A press is kept until the rifle is where it is fired from: at the eye
//! when it is aimed, or else up from the low ready at the `point_fire`
//! placement of `weapon_aim.ron`, which takes a moment. The shot leaves
//! then, whether or not the button is still down, so a short click is
//! one shot at any frame rate. The rifle stays up for `hold_s` after
//! the trigger was last held and then goes back down.
//!
//! The finger lies along the receiver at rest, goes onto the trigger
//! when the selector is off Safe and the weapon is aimed or about to be
//! fired, and is pressed while the trigger is held ([`fingers`]).

use bevy::prelude::Component;

use super::{aim::PointFire, fire::Ask};

/// The finger poses of the right hand on the grip (`hand_poses.ron`).
pub const INDEXED: &str = "HP_GripIndexed";
pub const ON_TRIGGER: &str = "HP_GripOnTrigger";
pub const PRESSED: &str = "HP_GripPressed";

/// `since` is not counted past this, seconds.
const LONG_AGO: f32 = 60.0;

/// What may stop a press of the fire button from reaching the trigger.
/// Every such thing is named here and nowhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Free {
    /// A weapon is raised and all the way up in the hands.
    pub up: bool,
    /// No screen has the pointer (the Gear screen, a menu).
    pub screens_closed: bool,
    /// The left hand is on the rifle, not off to a part of it.
    pub left_on: bool,
    /// The charging handle is not being worked.
    pub not_charging: bool,
    /// The left hand is not at the magazine, a check or a stoppage
    /// (handoff W4b).
    pub not_reloading: bool,
    /// The body is not sprinting.
    pub not_sprinting: bool,
}

impl Free {
    pub fn all(self) -> bool {
        self.up
            && self.screens_closed
            && self.left_on
            && self.not_charging
            && self.not_reloading
            && self.not_sprinting
    }
}

/// One frame of the fire button and the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    /// The fire button is down, and went down this frame.
    pub down: bool,
    pub pressed: bool,
    /// Nothing stops the trigger ([`Free::all`]).
    pub free: bool,
    /// The selector is on Safe.
    pub safe: bool,
    /// The aim is asked for, and the share of the way to the eye the
    /// weapon has come, 0 to 1.
    pub aim_on: bool,
    pub aim: f32,
    /// The ready hold is placed from the view (first person, on the
    /// feet), so the rifle has to come up before an unaimed shot.
    pub placed: bool,
}

/// The hand on the trigger of the weapon that is up, between frames. A
/// component only so that whoever owns the character can keep it there.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct TriggerHand {
    /// The share of the time from the low ready to where an unaimed
    /// shot is fired from that has passed, 0 to 1.
    pub point: f32,
    /// Seconds since the trigger was last held.
    pub since: f32,
    /// A press is waiting for the rifle to be where it is fired from.
    pub pending: bool,
    /// The trigger is held: a press was passed on and no release yet.
    pub held: bool,
    /// How much the finger is on the trigger, and how much of that
    /// pressed, as they have eased.
    pub on_trigger: f32,
    pub pressed: f32,
}

impl Default for TriggerHand {
    fn default() -> Self {
        Self {
            point: 0.0,
            since: LONG_AGO,
            pending: false,
            held: false,
            on_trigger: 0.0,
            pressed: 0.0,
        }
    }
}

impl TriggerHand {
    /// Nothing of it is in use: there is nothing to step.
    pub fn idle(&self) -> bool {
        !self.pending
            && !self.held
            && self.point <= 0.0
            && self.on_trigger <= 0.0
            && self.pressed <= 0.0
            && self.since >= LONG_AGO
    }

    /// Moves it on by `dt` seconds and says what is asked of the action,
    /// in order: a press, a release, or both where a short click's shot
    /// leaves after the button was let go.
    pub fn step(&mut self, pull: Pull, tuning: &PointFire, finger_s: f32, dt: f32) -> Vec<Ask> {
        let mut out = Vec::new();
        // On Safe the finger cannot press: nothing is kept, and the
        // rifle is not brought up.
        if !pull.free || pull.safe {
            self.pending = false;
        } else if pull.pressed {
            self.pending = true;
        }
        let aiming = pull.aim_on || pull.aim > 0.0;
        let wants_up =
            pull.free && !aiming && (self.pending || self.held || self.since < tuning.hold_s);
        self.point = if wants_up {
            (self.point + dt / tuning.raise_s).min(1.0)
        } else {
            (self.point - dt / tuning.lower_s).max(0.0)
        };
        let there = if aiming {
            pull.aim >= 1.0
        } else {
            self.point >= 1.0 || !pull.placed
        };
        if self.pending && there {
            self.pending = false;
            self.held = true;
            out.push(Ask::Press);
        }
        if self.held {
            self.since = 0.0;
            if !pull.down || !pull.free {
                self.held = false;
                out.push(Ask::Release);
            }
        } else {
            self.since = (self.since + dt).min(LONG_AGO);
        }
        let on = !pull.safe && pull.free && (pull.aim_on || self.pending || self.held || wants_up);
        let toward = |now: f32, to: bool| {
            let step = dt / finger_s.max(1e-3);
            if to {
                (now + step).min(1.0)
            } else {
                (now - step).max(0.0)
            }
        };
        self.on_trigger = toward(self.on_trigger, on);
        // The press shows even where the click was shorter than a frame.
        self.pressed = toward(self.pressed, self.held || out.contains(&Ask::Press));
        out
    }
}

/// The finger poses of the right hand on the grip in a hold and the
/// share each has: `on_trigger` how much the finger is on the trigger,
/// `pressed` how much of that it is pressed. They add up to one.
pub fn fingers(on_trigger: f32, pressed: f32) -> [(&'static str, f32); 3] {
    let (on, pressed) = (on_trigger.clamp(0.0, 1.0), pressed.clamp(0.0, 1.0));
    [
        (INDEXED, 1.0 - on),
        (ON_TRIGGER, on * (1.0 - pressed)),
        (PRESSED, on * pressed),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::{
            Definitions,
            defs::{DefId, FireMode},
            instance::Chamber,
        },
        weapon::{
            action::{self, Action, Did},
            aim::AimTuning,
        },
    };

    const FREE: Free = Free {
        up: true,
        screens_closed: true,
        left_on: true,
        not_charging: true,
        not_reloading: true,
        not_sprinting: true,
    };

    fn pull(down: bool, pressed: bool) -> Pull {
        Pull {
            down,
            pressed,
            free: true,
            safe: false,
            aim_on: false,
            aim: 0.0,
            placed: true,
        }
    }

    /// Each thing that stops the trigger does so alone, and with any of
    /// them a press asks nothing of the action and brings nothing up.
    #[test]
    fn every_refusal_stops_the_press() {
        let tuning = AimTuning::from_repository();
        assert!(FREE.all());
        let each = [
            Free { up: false, ..FREE },
            Free {
                screens_closed: false,
                ..FREE
            },
            Free {
                left_on: false,
                ..FREE
            },
            Free {
                not_charging: false,
                ..FREE
            },
            Free {
                not_reloading: false,
                ..FREE
            },
            Free {
                not_sprinting: false,
                ..FREE
            },
        ];
        for free in each {
            assert!(!free.all(), "{free:?}");
            let mut hand = TriggerHand::default();
            let mut asked = Vec::new();
            for frame in 0..60 {
                let pull = Pull {
                    free: free.all(),
                    ..pull(true, frame == 0)
                };
                asked.extend(hand.step(pull, &tuning.point_fire, tuning.finger_s, 1.0 / 60.0));
            }
            assert!(asked.is_empty(), "{free:?}: {asked:?}");
            assert_eq!(hand, TriggerHand::default(), "{free:?}");
        }
        // A trigger that is held when one of them begins is let go.
        let mut hand = TriggerHand::default();
        let step = |hand: &mut TriggerHand, pull: Pull| {
            hand.step(pull, &tuning.point_fire, tuning.finger_s, 1.0 / 60.0)
        };
        let mut asked = step(&mut hand, pull(true, true));
        for _ in 0..20 {
            asked.extend(step(&mut hand, pull(true, false)));
        }
        assert_eq!(asked, [Ask::Press]);
        let stopped = Pull {
            free: false,
            ..pull(true, false)
        };
        assert_eq!(step(&mut hand, stopped), [Ask::Release]);
        assert!(!hand.held);
    }

    /// On Safe a press does nothing: no press of the trigger, the rifle
    /// stays at the low ready and the finger along the receiver, aimed
    /// or not.
    #[test]
    fn safe_keeps_the_finger_off() {
        let tuning = AimTuning::from_repository();
        for aim_on in [false, true] {
            let mut hand = TriggerHand::default();
            for frame in 0..60 {
                let pull = Pull {
                    safe: true,
                    aim_on,
                    aim: if aim_on { 1.0 } else { 0.0 },
                    ..pull(true, frame % 10 == 0)
                };
                let asked = hand.step(pull, &tuning.point_fire, tuning.finger_s, 1.0 / 60.0);
                assert!(asked.is_empty());
            }
            assert_eq!((hand.point, hand.on_trigger, hand.pressed), (0.0, 0.0, 0.0));
            assert_eq!(fingers(hand.on_trigger, hand.pressed)[0], (INDEXED, 1.0));
        }
    }

    /// The finger: along the receiver at rest; on the trigger off Safe
    /// when the aim or a shot is asked for; pressed while the trigger is
    /// held; each change over `finger_s`, and the three shares always
    /// one pose's worth.
    #[test]
    fn the_finger_pose_follows_the_state() {
        let tuning = AimTuning::from_repository();
        assert_eq!(tuning.finger_s, 0.08);
        let dt = 1.0 / 240.0;
        let mut hand = TriggerHand::default();
        let run = |hand: &mut TriggerHand, pull: Pull, seconds: f32| {
            let mut took = None;
            let was = (hand.on_trigger, hand.pressed);
            for frame in 0..(seconds / dt).round() as usize {
                hand.step(
                    Pull {
                        pressed: pull.pressed && frame == 0,
                        ..pull
                    },
                    &tuning.point_fire,
                    tuning.finger_s,
                    dt,
                );
                let total: f32 = fingers(hand.on_trigger, hand.pressed)
                    .iter()
                    .map(|(_, share)| share)
                    .sum();
                assert!((total - 1.0).abs() < 1e-5);
                let settled = (hand.on_trigger, hand.pressed) != was
                    && [hand.on_trigger, hand.pressed]
                        .iter()
                        .all(|share| *share == 0.0 || *share == 1.0);
                if settled && took.is_none() {
                    took = Some((frame + 1) as f32 * dt);
                }
            }
            took
        };
        let pose = |hand: &TriggerHand| {
            fingers(hand.on_trigger, hand.pressed)
                .into_iter()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap()
        };
        // At rest.
        run(&mut hand, pull(false, false), 0.5);
        assert_eq!(pose(&hand), (INDEXED, 1.0));
        // Aiming, off Safe: on the trigger, in 0.08 s.
        let aiming = Pull {
            aim_on: true,
            aim: 1.0,
            ..pull(false, false)
        };
        let took = run(&mut hand, aiming, 0.5).unwrap();
        assert!((took - 0.08).abs() < 0.01, "{took}");
        assert_eq!(pose(&hand), (ON_TRIGGER, 1.0));
        // The trigger held: pressed.
        let firing = Pull {
            down: true,
            pressed: true,
            ..aiming
        };
        let took = run(&mut hand, firing, 0.5).unwrap();
        assert!((took - 0.08).abs() < 0.01, "{took}");
        assert_eq!(pose(&hand), (PRESSED, 1.0));
        // Let go, still aiming: on the trigger; the aim over: indexed.
        run(&mut hand, aiming, 0.5);
        assert_eq!(pose(&hand), (ON_TRIGGER, 1.0));
        run(&mut hand, pull(false, false), 2.0);
        assert_eq!(pose(&hand), (INDEXED, 1.0));
        // Not aiming, a press: on the trigger as the rifle comes up, and
        // still there while it is held up after the shot.
        run(&mut hand, pull(false, true), 0.3);
        assert_eq!(pose(&hand), (ON_TRIGGER, 1.0));
        run(&mut hand, pull(false, false), 1.5);
        assert_eq!(pose(&hand), (INDEXED, 1.0));
    }

    /// From the low ready a press fires only once the rifle is at the
    /// placement, 0.12 s on; it stays up 0.6 s after the trigger was
    /// let go and is down again 0.25 s later. Aimed, the press waits
    /// for the eye. Where the ready is the take's (third person) it
    /// fires at once.
    #[test]
    fn a_press_from_the_low_ready_waits_for_the_placement() {
        let tuning = AimTuning::from_repository();
        let point = tuning.point_fire;
        assert_eq!(
            (point.raise_s, point.hold_s, point.lower_s),
            (0.12, 0.6, 0.25)
        );
        for hz in [30.0_f32, 60.0, 144.0] {
            let dt = 1.0 / hz;
            let mut hand = TriggerHand::default();
            let mut fired_at = None;
            let mut down_at = None;
            let mut was_up = false;
            for frame in 0..(3.0 * hz) as usize {
                let now = (frame + 1) as f32 * dt;
                // Held for a quarter of a second.
                let asked = hand.step(pull(now < 0.25, frame == 0), &point, tuning.finger_s, dt);
                if asked.contains(&Ask::Press) {
                    assert!(
                        hand.point >= 1.0,
                        "{hz}: fired {} of the way up",
                        hand.point
                    );
                    fired_at = Some(now);
                }
                was_up |= hand.point >= 1.0;
                if was_up && hand.point <= 0.0 && down_at.is_none() {
                    down_at = Some(now);
                }
            }
            let (fired_at, down_at) = (fired_at.unwrap(), down_at.unwrap());
            assert!(
                (fired_at - 0.12).abs() <= dt + 1e-4,
                "{hz}: fired at {fired_at}"
            );
            // Let go at 0.25 s, 0.6 s held up, 0.25 s down.
            assert!(
                (down_at - (0.25 + 0.6 + 0.25)).abs() <= 3.0 * dt,
                "{hz}: down at {down_at}"
            );
        }
        // Aimed: not until the weapon is at the eye.
        let mut hand = TriggerHand::default();
        let mut aim = 0.0_f32;
        let mut asked = Vec::new();
        for frame in 0..60 {
            aim = (aim + 1.0 / 15.0).min(1.0);
            let pull = Pull {
                aim_on: true,
                aim,
                ..pull(true, frame == 0)
            };
            let now = hand.step(pull, &point, tuning.finger_s, 1.0 / 60.0);
            assert!(now.is_empty() || aim >= 1.0, "fired {aim} of the way up");
            asked.extend(now);
            assert_eq!(hand.point, 0.0, "the eye's is not the point placement");
        }
        assert_eq!(asked, [Ask::Press]);
        // The take's ready: at once.
        let mut hand = TriggerHand::default();
        let third = Pull {
            placed: false,
            ..pull(true, true)
        };
        assert_eq!(
            hand.step(third, &point, tuning.finger_s, 1.0 / 60.0),
            [Ask::Press]
        );
    }

    /// Semi gives one shot for each press at any frame rate, however
    /// short the click and however long the hold, and none between.
    #[test]
    fn semi_is_one_shot_a_press() {
        let tuning = AimTuning::from_repository();
        let defs = Definitions::from_repository();
        let ball: DefId = defs.find("AMMO_556X45_M855").unwrap();
        for hz in [24.0_f32, 30.0, 60.0, 144.0, 500.0] {
            let dt = 1.0 / hz;
            let mut hand = TriggerHand::default();
            let mut action = Action {
                chamber: Chamber::Live(ball),
                mode: FireMode::Semi,
                ..Action::default()
            };
            let mut rounds = vec![ball; 29];
            let mut shots = 0;
            // Three presses a second apart: a click of one frame, a
            // tenth of a second, and a hold of most of the second.
            let held = [dt * 0.5, 0.1, 0.8];
            for frame in 0..(3.0 * hz) as usize {
                let now = frame as f32 * dt;
                let press = (now + 1e-4) as usize;
                let into = now - press as f32;
                let down = into < held[press];
                let pressed = down && frame == (press as f32 * hz).ceil() as usize;
                let asked = hand.step(pull(down, pressed), &tuning.point_fire, tuning.finger_s, dt);
                let mut did = Vec::new();
                for ask in asked {
                    match ask {
                        Ask::Press => {
                            did.extend(action.press(Some(&mut rounds), 700.0, &mut action::none));
                        }
                        Ask::Release => action.release(),
                        _ => unreachable!(),
                    }
                }
                did.extend(
                    action
                        .tick(dt, Some(&mut rounds), 700.0, &mut action::none)
                        .into_iter()
                        .map(|(_, did)| did),
                );
                shots += did
                    .iter()
                    .filter(|did| matches!(did, Did::Fired { .. }))
                    .count();
            }
            assert_eq!(shots, 3, "{hz} frames a second");
            assert!(!action.trigger && !hand.held);
        }
    }
}
