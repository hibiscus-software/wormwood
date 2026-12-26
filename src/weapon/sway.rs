/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How a held rifle moves with the body (handoff W5): the breath, the
//! step and the turn of the view, and where it is held at a sprint. No
//! ECS in the core: whoever owns a character steps a [`Sway`] each frame
//! with what the body is doing ([`Body`]) and leaves the result on the
//! character ([`Unsteady`]); `weapon::held` lays it on the placed rifle
//! ([`unsteadied`]), the hands follow, and the bullet leaves along the
//! bore as it then is. Nothing here turns a bullet by itself.
//!
//! - **Breath**, while aiming: a slow figure of eight, wider standing
//!   than crouched than prone, and up to `tired` times as wide as
//!   stamina falls to nothing.
//! - **Step**: the rifle rides up and down twice a stride and turns to
//!   each side once; a third of that aiming, more at a sprint.
//! - **Lag**: the rifle trails a turning view by a little and catches up.
//!
//! All of it runs on the clock it is given: a stopped clock moves
//! nothing. The values are data (`assets/data/weapon_sway.ron`).

use std::f32::consts::TAU;

use bevy::prelude::*;
use serde::Deserialize;

use super::{Corrections, aim::ReadyAt, recoil::kicked};
use crate::core::tiered_textures::on_disk;

const SWAY_FILE: &str = "data/weapon_sway.ron";

/// What follows a view that has stopped is within a twentieth of it this
/// many time constants on (`exp(-3) = 0.05`).
const CAUGHT_UP: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreathTuning {
    pub standing_deg: f32,
    pub crouched_deg: f32,
    pub prone_deg: f32,
    pub period_s: f32,
    /// How many times as wide with stamina at nothing.
    pub tired: f32,
}

impl BreathTuning {
    /// How wide the figure is either way, degrees, for a body at a
    /// crouch height and so far down to prone, `tired` of the way to no
    /// stamina at all.
    pub fn width(&self, crouch: f32, prone: f32, tired: f32) -> f32 {
        let mix = |from: f32, to: f32, share: f32| from + (to - from) * share.clamp(0.0, 1.0);
        let stance = mix(
            mix(self.standing_deg, self.crouched_deg, crouch),
            self.prone_deg,
            prone,
        );
        stance * mix(1.0, self.tired, tired)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BobTuning {
    pub lift_m: f32,
    pub turn_deg: f32,
    /// The share of it that is left aiming.
    pub aimed: f32,
    /// How many times as much at a sprint.
    pub sprint: f32,
    /// The length of a stride of two steps, metres.
    pub stride_m: f32,
    /// The speed at and over which it is whole, metres a second.
    pub full_speed_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LagTuning {
    pub ready_deg: f32,
    pub aimed_deg: f32,
    pub catch_up_s: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SprintTuning {
    /// Where the rifle is held, from the view.
    pub hold: ReadyAt,
    /// Seconds there and back.
    pub blend_s: f32,
}

/// `weapon_sway.ron`.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwayTuning {
    pub breath: BreathTuning,
    pub bob: BobTuning,
    pub lag: LagTuning,
    pub sprint_offset: SprintTuning,
}

impl SwayTuning {
    pub fn load() -> Self {
        let path = on_disk(SWAY_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.breath.period_s > 0.0
                && tuning.bob.stride_m > 0.0
                && tuning.bob.full_speed_ms > 0.0
                && tuning.lag.catch_up_s > 0.0
                && tuning.sprint_offset.blend_s > 0.0,
            "{SWAY_FILE}: the period, the stride, the speed and the times are above zero"
        );
        tuning
    }
}

#[cfg(test)]
impl SwayTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(include_str!("../../assets/data/weapon_sway.ron"), SWAY_FILE)
    }
}

/// What the body is doing this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    /// The share of the way to the eye the weapon is.
    pub aim: f32,
    /// The crouch height, 0 standing to 1 the lowest crouch, and how far
    /// down the body is lying.
    pub crouch: f32,
    pub prone: f32,
    /// How much of its stamina is gone, 0 to 1.
    pub tired: f32,
    /// Speed over the ground, metres a second, and whether that is a
    /// sprint.
    pub speed: f32,
    pub sprinting: bool,
    /// How far the view turned this frame: radians up and to the right.
    pub turned: Vec2,
}

/// Where the body has a held rifle off its placement: each part on its
/// own, so that each can be switched off (`Corrections`). Angles are
/// degrees up and to the right, about the butt.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Unsteady {
    pub breath: Vec2,
    pub bob: Vec2,
    /// The step's lift, metres up.
    pub lift: f32,
    pub lag: Vec2,
    /// The share of the way to the sprint's hold the rifle is, eased.
    pub sprint: f32,
}

/// The sway of one character's rifle, between frames.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Sway {
    /// How far round the breath's figure, and along the stride, 0 to 1.
    breath: f32,
    stride: f32,
    /// How much of the step's motion there is, as it has eased.
    walking: f32,
    /// How far the rifle trails the view: degrees up and to the right.
    lag: Vec2,
    /// The share of the time to the sprint's hold that has passed.
    sprint: f32,
}

impl Sway {
    /// Moves it on by `dt` seconds and says where the rifle is.
    pub fn step(&mut self, tuning: &SwayTuning, body: Body, dt: f32) -> Unsteady {
        let aim = body.aim.clamp(0.0, 1.0);
        if dt > 0.0 {
            self.breath = (self.breath + dt / tuning.breath.period_s).fract();
            let bob = &tuning.bob;
            self.stride = (self.stride + body.speed * dt / bob.stride_m).fract();
            // The step comes in and goes out over a fifth of a second.
            let wanted = (body.speed / bob.full_speed_ms).clamp(0.0, 1.0);
            let follow = 1.0 - (-dt / 0.07).exp();
            self.walking += (wanted - self.walking) * follow;
            if self.walking < 1e-4 && wanted == 0.0 {
                self.walking = 0.0;
            }
            // The view goes on and the rifle stays behind, as far as it
            // may, and then catches up.
            let lag = &tuning.lag;
            let most = lag.ready_deg + (lag.aimed_deg - lag.ready_deg) * aim;
            let turned = Vec2::new(body.turned.x.to_degrees(), body.turned.y.to_degrees());
            self.lag = (self.lag - turned).clamp_length_max(most)
                * (-dt * CAUGHT_UP / lag.catch_up_s).exp();
            if self.lag.length_squared() < 1e-10 {
                self.lag = Vec2::ZERO;
            }
            let step = dt / tuning.sprint_offset.blend_s;
            self.sprint = if body.sprinting {
                (self.sprint + step).min(1.0)
            } else {
                (self.sprint - step).max(0.0)
            };
        }
        self.at(tuning, body)
    }

    /// Where the rifle is with the clock where it stands.
    pub fn at(&self, tuning: &SwayTuning, body: Body) -> Unsteady {
        let aim = body.aim.clamp(0.0, 1.0);
        let width = tuning.breath.width(body.crouch, body.prone, body.tired) * aim;
        let round = self.breath * TAU;
        let bob = &tuning.bob;
        let much = self.walking
            * (1.0 + (bob.aimed - 1.0) * aim)
            * (1.0 + (bob.sprint - 1.0) * super::carry::ease(self.sprint));
        let along = self.stride * TAU;
        Unsteady {
            // Twice up and down for once across: a figure of eight.
            breath: Vec2::new(0.5 * (2.0 * round).sin(), round.sin()) * width,
            bob: Vec2::new(0.0, along.sin()) * bob.turn_deg * much,
            lift: (2.0 * along).sin() * bob.lift_m * much,
            lag: self.lag,
            sprint: super::carry::ease(self.sprint),
        }
    }
}

/// A rifle placed at `at`, moved as the body has it: turned about
/// `butt` (in its own space) and lifted, by the parts that are switched
/// on.
pub fn unsteadied(
    at: Transform,
    butt: Vec3,
    unsteady: &Unsteady,
    corrections: &Corrections,
) -> Transform {
    let mut turn = Vec2::ZERO;
    let mut lift = 0.0;
    if corrections.sway {
        turn += unsteady.breath;
    }
    if corrections.bob {
        turn += unsteady.bob;
        lift += unsteady.lift;
    }
    if corrections.lag {
        turn += unsteady.lag;
    }
    if turn == Vec2::ZERO && lift == 0.0 {
        return at;
    }
    let mut moved = kicked(at, butt, 0.0, turn.x.to_radians(), turn.y.to_radians());
    moved.translation += moved.rotation * Vec3::Y * lift;
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still(aim: f32) -> Body {
        Body { aim, ..default() }
    }

    /// Over one breath the rifle goes as far to each side as the data
    /// says for the stance and half as far up and down; not at all when
    /// it is not aimed; three times as far with no stamina left.
    #[test]
    fn the_breath_is_as_wide_as_the_stance() {
        let tuning = SwayTuning::from_repository();
        let widest = |body: Body| {
            let mut sway = Sway::default();
            let (mut across, mut up) = (0.0_f32, 0.0_f32);
            let dt = 1.0 / 240.0;
            for _ in 0..(tuning.breath.period_s / dt) as usize + 1 {
                let now = sway.step(&tuning, body, dt);
                across = across.max(now.breath.y.abs());
                up = up.max(now.breath.x.abs());
                assert_eq!((now.bob, now.lift, now.lag), (Vec2::ZERO, 0.0, Vec2::ZERO));
            }
            (across, up)
        };
        let near = |a: f32, b: f32| (a - b).abs() < b * 0.01 + 1e-6;
        let cases = [
            ("standing", still(1.0), 0.12),
            (
                "crouched",
                Body {
                    crouch: 1.0,
                    ..still(1.0)
                },
                0.08,
            ),
            (
                "prone",
                Body {
                    prone: 1.0,
                    ..still(1.0)
                },
                0.03,
            ),
            (
                "standing, spent",
                Body {
                    tired: 1.0,
                    ..still(1.0)
                },
                0.36,
            ),
            (
                "half spent",
                Body {
                    tired: 0.5,
                    ..still(1.0)
                },
                0.24,
            ),
            ("not aiming", still(0.0), 0.0),
        ];
        for (what, body, wanted) in cases {
            let (across, up) = widest(body);
            assert!(near(across, wanted), "{what}: {across} deg across");
            assert!(near(up, wanted * 0.5), "{what}: {up} deg up and down");
        }
    }

    /// Walking, the rifle rides the step by the data's 6 mm and 0.4
    /// degrees, a third of that aiming and more at a sprint; standing
    /// still it does not; and it comes in and goes out without a jump.
    #[test]
    fn the_rifle_rides_the_step() {
        let tuning = SwayTuning::from_repository();
        let most = |body: Body| {
            // The most it can change in a frame: its widest swing at
            // the stride's rate, and no jump over that.
            let rate = std::f32::consts::TAU * 2.0 * body.speed / tuning.bob.stride_m / 120.0;
            let sprint = if body.sprinting {
                tuning.bob.sprint
            } else {
                1.0
            };
            let step = tuning.bob.lift_m * sprint * rate * 1.2 + 1e-5;
            let mut sway = Sway::default();
            let (mut lift, mut turn) = (0.0_f32, 0.0_f32);
            let mut last = Unsteady::default();
            for frame in 0..600 {
                let now = sway.step(&tuning, body, 1.0 / 120.0);
                assert!((now.lift - last.lift).abs() < step, "a jump at {frame}");
                last = now;
                if frame > 120 {
                    lift = lift.max(now.lift.abs());
                    turn = turn.max(now.bob.y.abs());
                }
            }
            (lift, turn)
        };
        let walking = Body {
            speed: 1.6,
            ..still(0.0)
        };
        let (lift, turn) = most(walking);
        assert!((lift - 0.006).abs() < 1e-4 && (turn - 0.4).abs() < 0.005);
        let (lift, turn) = most(Body {
            aim: 1.0,
            ..walking
        });
        assert!((lift - 0.002).abs() < 1e-4 && (turn - 0.4 / 3.0).abs() < 0.005);
        let (slow, _) = most(Body {
            speed: 0.7,
            ..walking
        });
        assert!((slow - 0.003).abs() < 1e-4);
        let (sprint, _) = most(Body {
            speed: 5.0,
            sprinting: true,
            ..walking
        });
        // (Sampled 18 times a rise: a little under its peak.)
        assert!((sprint - 0.015).abs() < 4e-4, "{sprint}");
        assert_eq!(most(still(0.0)), (0.0, 0.0));
    }

    /// A view that turns leaves the rifle behind by no more than 1.5
    /// degrees (0.4 aiming), and 0.15 s after it stops the rifle has
    /// caught up, at any frame rate.
    #[test]
    fn the_rifle_trails_a_turning_view() {
        let tuning = SwayTuning::from_repository();
        for (aim, most) in [(0.0, 1.5), (1.0, 0.4)] {
            for hz in [30.0_f32, 60.0, 144.0] {
                let dt = 1.0 / hz;
                let mut sway = Sway::default();
                // Half a second of turning right at 200 degrees a
                // second, and a little up.
                let rate = Vec2::new(20.0_f32.to_radians(), 200.0_f32.to_radians());
                let mut trailed = Vec2::ZERO;
                for _ in 0..(0.5 * hz) as usize {
                    let body = Body {
                        turned: rate * dt,
                        ..still(aim)
                    };
                    trailed = sway.step(&tuning, body, dt).lag;
                    assert!(trailed.length() <= most + 1e-4, "{hz}: {trailed}");
                }
                // Behind: to the left of a view that goes right.
                assert!(
                    trailed.y < -most * 0.5 && trailed.x < 0.0,
                    "{hz}: {trailed}"
                );
                let mut left = trailed.length();
                for _ in 0..(0.15 * hz).ceil() as usize {
                    left = sway.step(&tuning, still(aim), dt).lag.length();
                }
                assert!(left <= most * 0.06, "{hz}: {left} deg behind after 0.15 s");
            }
        }
    }

    /// A stopped clock moves nothing, whatever the body does; and with
    /// the three switched off the rifle is exactly where it was placed,
    /// so the sighted hold's figures (record 0047) stand.
    #[test]
    fn a_stopped_clock_and_the_switches_leave_the_rifle() {
        let tuning = SwayTuning::from_repository();
        let busy = Body {
            aim: 1.0,
            tired: 0.6,
            speed: 3.0,
            sprinting: true,
            turned: Vec2::new(0.01, 0.03),
            ..default()
        };
        let mut sway = Sway::default();
        for _ in 0..90 {
            sway.step(&tuning, busy, 1.0 / 60.0);
        }
        let was = sway;
        let at = sway.at(&tuning, busy);
        for _ in 0..10 {
            assert_eq!(sway.step(&tuning, busy, 0.0), at);
        }
        assert_eq!(sway, was);
        assert!(at.breath != Vec2::ZERO && at.lift != 0.0 && at.lag != Vec2::ZERO);

        let placed = Transform::from_xyz(0.1, 1.5, -0.3).with_rotation(Quat::from_rotation_y(2.0));
        let butt = Vec3::new(0.0, 0.086, 0.34);
        let off = Corrections {
            sway: false,
            bob: false,
            lag: false,
            ..default()
        };
        assert_eq!(unsteadied(placed, butt, &at, &off), placed);
        // Each alone moves it, by its own part and no more.
        let only = |sway: bool, bob: bool, lag: bool| {
            let moved = unsteadied(
                placed,
                butt,
                &at,
                &Corrections {
                    sway,
                    bob,
                    lag,
                    ..default()
                },
            );
            // How far the bore has turned (small angles: not by the
            // quaternions' own angle, which is coarse there).
            let bore = (placed.rotation.inverse() * moved.rotation) * Vec3::NEG_Z;
            bore.cross(Vec3::NEG_Z).length().asin().to_degrees()
        };
        assert!((only(true, false, false) - at.breath.length()).abs() < 2e-3);
        assert!((only(false, true, false) - at.bob.length()).abs() < 2e-3);
        assert!((only(false, false, true) - at.lag.length()).abs() < 2e-3);
        let all = unsteadied(placed, butt, &at, &Corrections::default());
        assert!(placed.rotation.angle_between(all.rotation).to_degrees() < 3.0);
    }

    /// The sprint's hold comes in and goes out in its time, eased.
    #[test]
    fn the_sprint_hold_blends() {
        let tuning = SwayTuning::from_repository();
        assert_eq!(tuning.sprint_offset.blend_s, 0.25);
        let mut sway = Sway::default();
        let sprinting = Body {
            speed: 5.0,
            sprinting: true,
            ..default()
        };
        let mut last = 0.0;
        let mut took = 0.0;
        while sway.step(&tuning, sprinting, 1.0 / 240.0).sprint < 1.0 {
            took += 1.0 / 240.0;
            let now = sway.at(&tuning, sprinting).sprint;
            assert!(now >= last && now - last < 0.04);
            last = now;
        }
        assert!((took - 0.25_f32).abs() < 0.01, "{took}");
        for _ in 0..80 {
            sway.step(&tuning, still(0.0), 1.0 / 240.0);
        }
        assert_eq!(sway.at(&tuning, still(0.0)).sprint, 0.0);
    }
}
