/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! `assets/data/movement.ron`: the numbers the player moves by. What is
//! the same for every body is here (the capsule's radius, the step); what
//! differs between bodies is measured from the skeleton
//! (`BodyMeasurements`).

use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    character::{procedural::PoseTuning, skeleton::BodyMeasurements},
    core::tiered_textures::on_disk,
};

/// The data file, relative to the asset root.
const MOVEMENT_FILE: &str = "data/movement.ron";

/// Movement tuning, as the data file gives it. Lengths in metres.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Movement {
    /// Radius of the controller's capsule, the same for every body.
    pub capsule_radius: f32,
    /// The highest step taken without a jump, the same for every body.
    pub step_height: f32,
    /// The steepest slope that is walked on, degrees.
    pub max_slope: f32,
    /// How far below the capsule the ground is still felt.
    pub ground_probe: f32,
    pub terminal_speed: f32,
    /// The body's mass when it pushes things, kg.
    pub push_mass: f32,
    pub speeds: Speeds,
    pub acceleration: Acceleration,
    pub jump: Jump,
    pub air: Air,
    pub wading: Wading,
    pub stance: StanceTuning,
    pub lean: LeanTuning,
    pub look: LookTuning,
    pub sight: SightTuning,
    pub breath: BreathTuning,
    /// How the procedural layers are shared out over the body's joints
    /// (`character::procedural`).
    pub pose: PoseTuning,
}

/// Top speeds on level ground moving forward, m/s, and what takes from
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speeds {
    pub walk: f32,
    pub jog: f32,
    pub sprint: f32,
    /// At the full crouch.
    pub crouch: f32,
    pub crouch_walk: f32,
    pub crawl: f32,
    pub crawl_walk: f32,
    /// The power the stance is raised to for its share of the way from the
    /// standing speed to the crouch's.
    pub stance_curve: f32,
    /// Shares of the forward speed.
    pub backward: f32,
    pub sideways: f32,
    /// The share of speed lost per unit of gradient, up and down.
    pub uphill: f32,
    pub downhill: f32,
    /// The most a slope takes.
    pub slope_limit: f32,
}

/// m/s gained a second.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Acceleration {
    pub ground: f32,
    pub stop: f32,
    pub air: f32,
    pub prone: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Jump {
    /// Height of a standing jump at its top, metres.
    pub height: f32,
    /// Seconds after leaving an edge during which a jump still works.
    pub coyote_time: f32,
    /// Seconds a press is remembered before landing.
    pub buffer: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Air {
    /// Seconds off the ground before the body counts as in the air.
    pub grace: f32,
    /// Falling speeds, m/s, from which a landing shows and is heavy.
    pub light_landing: f32,
    pub heavy_landing: f32,
    /// The share of speed left right after a heavy landing.
    pub heavy_slow: f32,
    /// Seconds for it to come back.
    pub recovery: f32,
    /// The least of a heavy landing's knee bend that a landing shows.
    pub lightest_bend: f32,
    /// Metres the view dips on a heavy landing, and the seconds it takes
    /// to go down and to come back.
    pub camera_dip: f32,
    pub camera_dip_down: f32,
    pub camera_dip_back: f32,
}

/// Moving in water (handoff M3). Depths are of the water over the feet,
/// metres.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wading {
    /// No slower than on land up to this depth.
    pub free: f32,
    /// The share of the land speed at each depth after it.
    pub paces: [(f32, f32); 2],
    pub no_sprint: f32,
    pub no_jump: f32,
    /// Deeper than this the feet leave the bed and the body treads water.
    pub tread: f32,
    /// Treading water: the top speed, m/s, and m/s gained a second.
    pub tread_speed: f32,
    pub tread_acceleration: f32,
    /// What brings a treading body to its depth: m/s² for each metre it
    /// is from it, and the water's drag on its rising and sinking, 1/s.
    pub buoyancy: f32,
    pub drag: f32,
    /// The share of the current's speed that carries a treading body.
    pub push: f32,
}

impl Wading {
    /// The share of the land speed in water `depth` deep.
    pub fn pace(&self, depth: f32) -> f32 {
        let mut from = (self.free, 1.0);
        for &(at, share) in &self.paces {
            if depth <= at {
                let t = ((depth - from.0) / (at - from.0)).clamp(0.0, 1.0);
                return from.1 + (share - from.1) * t;
            }
            from = (at, share);
        }
        from.1
    }

    /// The share of the current's speed that carries a body in water
    /// `depth` deep.
    pub fn carried(&self, depth: f32) -> f32 {
        let up = ((depth - self.free) / (self.tread - self.free)).clamp(0.0, 1.0);
        self.push * up * up
    }
}

/// How the body crouches and lies down. Heights and lengths are shares of
/// the body's height (`BodyMeasurements::height`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StanceTuning {
    /// Notches of the wheel from standing to the full crouch.
    pub steps: u32,
    /// The capsule's height at the full crouch.
    pub crouch_height: f32,
    /// Seconds the capsule takes to follow a change of stance.
    pub change_time: f32,
    /// Radius of the prone collider, a capsule lying along the body.
    pub prone_radius: f32,
    /// Its whole length.
    pub prone_length: f32,
    /// How far its middle is ahead of the hips.
    pub prone_centre: f32,
    /// Where the ground is felt under a prone body: ahead of and behind
    /// the hips (shares of the body's height) and to either side (metres).
    pub prone_feel_ahead: f32,
    pub prone_feel_behind: f32,
    pub prone_feel_aside: f32,
    /// Seconds a prone body takes to settle to a change of slope.
    pub prone_settle_time: f32,
    /// Degrees a second a prone body turns to follow the view.
    pub prone_turn_rate: f32,
    /// Seconds each change to and from prone takes.
    pub stand_to_prone: f32,
    pub crouch_to_prone: f32,
    pub prone_to_crouch: f32,
    pub prone_to_stand: f32,
}

/// How far a lean goes in a posture.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeanLimit {
    /// The roll of the upper body at the full lean, degrees.
    pub angle: f32,
    /// How far the head goes to the side at the full lean, metres: the
    /// room that is looked for beside the body.
    pub head_offset: f32,
}

/// How the player's body breathes (handoff 12): at rest, and worked
/// hard, between the two by how hard it has been moving.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreathTuning {
    /// Breaths a minute and their depth, 0 to 1, at rest.
    pub rest_rate: f32,
    pub rest_depth: f32,
    /// The same after moving at `hard_speed`, m/s, for a while.
    pub hard_rate: f32,
    pub hard_depth: f32,
    pub hard_speed: f32,
    /// Seconds the breath takes to quicken, and to settle again.
    pub quicken_time: f32,
    pub settle_time: f32,
}

impl BreathTuning {
    /// How worked the body is, 0 to 1, after `dt` seconds more at
    /// `speed`.
    pub fn worked(&self, worked: f32, speed: f32, dt: f32) -> f32 {
        let wanted = (speed / self.hard_speed).clamp(0.0, 1.0);
        let time = if wanted > worked {
            self.quicken_time
        } else {
            self.settle_time
        };
        worked + (wanted - worked) * (1.0 - (-dt / time).exp())
    }

    /// Breaths a minute and their depth for a body that worked.
    pub fn breath(&self, worked: f32) -> (f32, f32) {
        let worked = worked.clamp(0.0, 1.0);
        (
            self.rest_rate + (self.hard_rate - self.rest_rate) * worked,
            self.rest_depth + (self.hard_depth - self.rest_depth) * worked,
        )
    }
}

/// Where the view is from with a weapon at the eye (handoff W3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum SightBase {
    /// Where the stance has the eye: the rifle is brought to it.
    StanceEye,
    /// Where the sighted take has the eye, blended in with the aim.
    TakeEye,
}

/// How far the stance's eye is moved as the aim comes up, by the crouch
/// height: metres to the right, up and back in the view's own frame.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SightOffsets {
    pub standing: Vec3,
    pub half: Vec3,
    pub crouched: Vec3,
}

impl SightOffsets {
    /// At a stance: 0 standing, 1 the lowest crouch.
    pub fn at(&self, stance: f32) -> Vec3 {
        let stance = stance.clamp(0.0, 1.0);
        if stance < 0.5 {
            self.standing.lerp(self.half, stance * 2.0)
        } else {
            self.half.lerp(self.crouched, stance * 2.0 - 1.0)
        }
    }
}

/// The most the eye is moved as the aim comes up, metres (handoff W3a).
pub const SIGHT_OFFSET_MOST: f32 = 0.03;

/// The view with a weapon at the eye (`sight` in `movement.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SightTuning {
    pub base: SightBase,
    /// The same on every body.
    pub offset: SightOffsets,
}

impl SightTuning {
    /// How far the eye is moved with the aim all the way up, at a
    /// stance; nothing with `TakeEye`, where the take has the eye.
    pub fn offset(&self, stance: f32) -> Vec3 {
        if self.base == SightBase::TakeEye {
            return Vec3::ZERO;
        }
        self.offset.at(stance)
    }
}

/// How far up and down the view goes, degrees (handoff 12).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookTuning {
    pub up: f32,
    pub down: f32,
    /// Lying down.
    pub prone_up: f32,
    pub prone_down: f32,
    /// The furthest the upper body turns to a side of the way the body
    /// faces.
    pub turn: f32,
    /// Standing still, how far round the view goes before the body
    /// turns on the spot, and how fast it then turns, degrees a second.
    pub turn_start: f32,
    pub turn_rate: f32,
    /// How fast a moving body turns to the view, degrees a second.
    pub moving_turn_rate: f32,
    /// Below this speed over the ground the body is standing still, m/s.
    pub still_below: f32,
}

impl LookTuning {
    /// The lowest and the highest pitch of the view, radians, for a body
    /// that is `lying` (0 upright, 1 prone).
    pub fn pitch(&self, lying: f32) -> (f32, f32) {
        let lying = lying.clamp(0.0, 1.0);
        let up = self.up + (self.prone_up - self.up) * lying;
        let down = self.down + (self.prone_down - self.down) * lying;
        (-down.to_radians(), up.to_radians())
    }
}

/// Leaning to the side (handoff 12).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeanTuning {
    pub standing: LeanLimit,
    /// At the full crouch; between it and standing by the stance.
    pub crouched: LeanLimit,
    /// Lying down: a small roll of the upper body.
    pub prone: LeanLimit,
    /// Seconds a lean takes to follow what is asked.
    pub ease_time: f32,
    /// How fast the smooth lean moves while its keys are held, in whole
    /// leans a second.
    pub smooth_rate: f32,
    /// Radius of the ball, the size of a head, that is cast to the side
    /// to find the room for a lean, and how far short of what it touches
    /// the lean stops, metres.
    pub head_radius: f32,
    pub margin: f32,
    /// The share of the lean's angle that the first-person view rolls.
    pub view_roll: f32,
}

impl LeanTuning {
    /// The limit at a stance (0 standing, 1 the full crouch) for a body
    /// that is `lying` (0 upright, 1 prone).
    pub fn limit(&self, stance: f32, lying: f32) -> LeanLimit {
        let mix = |from: f32, to: f32, share: f32| from + (to - from) * share.clamp(0.0, 1.0);
        let upright = LeanLimit {
            angle: mix(self.standing.angle, self.crouched.angle, stance),
            head_offset: mix(self.standing.head_offset, self.crouched.head_offset, stance),
        };
        LeanLimit {
            angle: mix(upright.angle, self.prone.angle, lying),
            head_offset: mix(upright.head_offset, self.prone.head_offset, lying),
        }
    }
}

impl Movement {
    /// Reads the data file. It is part of the game: a missing or broken
    /// file stops the start with the reason.
    pub fn load() -> Self {
        let path = on_disk(MOVEMENT_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let movement: Self =
            ron::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        movement.check();
        movement
    }

    fn check(&self) {
        assert!(
            self.capsule_radius > 0.0 && self.step_height > 0.0,
            "{MOVEMENT_FILE}: capsule_radius and step_height must be above zero"
        );
        let speeds = &self.speeds;
        assert!(
            0.0 < speeds.walk && speeds.walk <= speeds.jog && speeds.jog <= speeds.sprint,
            "{MOVEMENT_FILE}: speeds must rise from walk to jog to sprint"
        );
        assert!(
            self.air.light_landing < self.air.heavy_landing && self.air.recovery > 0.0,
            "{MOVEMENT_FILE}: a heavy landing is faster than a light one"
        );
        let sight = &self.sight.offset;
        assert!(
            [sight.standing, sight.half, sight.crouched]
                .iter()
                .all(|offset| offset.length() <= SIGHT_OFFSET_MOST),
            "{MOVEMENT_FILE}: sight: aiming moves the eye by no more than 30 mm"
        );
        let wading = &self.wading;
        assert!(
            wading.free >= 0.0
                && wading.tread > wading.free
                && wading.tread_speed > 0.0
                && wading.tread_acceleration > 0.0
                && wading.buoyancy > 0.0
                && wading.drag > 0.0
                && wading
                    .paces
                    .windows(2)
                    .all(|pair| pair[0].0 < pair[1].0 && pair[0].1 >= pair[1].1)
                && wading
                    .paces
                    .first()
                    .is_none_or(|first| first.0 > wading.free && first.1 <= 1.0),
            "{MOVEMENT_FILE}: wading slows with depth, up to where the body treads water"
        );
        let stance = &self.stance;
        assert!(
            stance.steps > 0 && stance.change_time > 0.0,
            "{MOVEMENT_FILE}: stance.steps and stance.change_time must be above zero"
        );
        assert!(
            stance.crouch_height > 0.0 && stance.crouch_height < 1.0,
            "{MOVEMENT_FILE}: stance.crouch_height is a share of the body's height"
        );
        assert!(
            stance.prone_radius > 0.0 && stance.prone_length > 2.0 * stance.prone_radius,
            "{MOVEMENT_FILE}: the prone collider must be longer than it is thick"
        );
        for time in [
            stance.stand_to_prone,
            stance.crouch_to_prone,
            stance.prone_to_crouch,
            stance.prone_to_stand,
        ] {
            assert!(
                time > 0.0,
                "{MOVEMENT_FILE}: the changes to and from prone take time"
            );
        }
        let lean = &self.lean;
        assert!(
            lean.ease_time > 0.0 && lean.smooth_rate > 0.0 && lean.head_radius > 0.0,
            "{MOVEMENT_FILE}: lean.ease_time, smooth_rate and head_radius must be above zero"
        );
        for limit in [lean.standing, lean.crouched, lean.prone] {
            assert!(
                (0.0..=60.0).contains(&limit.angle) && limit.head_offset > 0.0,
                "{MOVEMENT_FILE}: a lean is 0 to 60 degrees and moves the head"
            );
        }
        let breath = self.breath;
        if breath.rest_rate <= 0.0
            || breath.hard_rate < breath.rest_rate
            || breath.hard_speed <= 0.0
            || breath.quicken_time <= 0.0
            || breath.settle_time <= 0.0
        {
            panic!("{MOVEMENT_FILE}: breathing quickens with work, over a time above zero");
        }
        let look = self.look;
        if [look.up, look.down, look.prone_up, look.prone_down]
            .iter()
            .any(|limit| !(1.0..90.0).contains(limit))
            || !(0.0..=90.0).contains(&look.turn)
            || !(0.0..=look.turn).contains(&look.turn_start)
            || look.turn_rate <= 0.0
            || look.moving_turn_rate <= 0.0
        {
            panic!(
                "{MOVEMENT_FILE}: the view's limits are 1 to 90 degrees and the body turns before the upper body's limit"
            );
        }
        if let Err(error) = self.pose.check() {
            panic!("{MOVEMENT_FILE}: {error}");
        }
    }

    /// The upright capsule's height at a stance (0 standing, 1 the full
    /// crouch), never less than a ball of its radius.
    pub fn capsule_height(&self, measurements: &BodyMeasurements, stance: f32) -> f32 {
        let share = 1.0 + (self.stance.crouch_height - 1.0) * stance.clamp(0.0, 1.0);
        (measurements.capsule_height() * share).max(2.0 * self.capsule_radius)
    }

    /// The stance at which the upright capsule is `height` tall.
    pub fn stance_of(&self, measurements: &BodyMeasurements, height: f32) -> f32 {
        let full = measurements.capsule_height();
        ((full - height) / (full * (1.0 - self.stance.crouch_height))).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
impl Movement {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        let movement: Self = ron::from_str(include_str!("../../assets/data/movement.ron")).unwrap();
        movement.check();
        movement
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Handoff M3's table: full speed to 0.2 m, about 70% at 0.5 m and
    /// 40% at 1.0 m; and the current carries a wader by depth.
    #[test]
    fn water_slows_the_body_by_its_depth() {
        let wading = Movement::from_repository().wading;
        assert_eq!(wading.pace(0.0), 1.0);
        assert_eq!(wading.pace(0.2), 1.0);
        assert!((wading.pace(0.35) - 0.85).abs() < 1e-5);
        assert!((wading.pace(0.5) - 0.7).abs() < 1e-5);
        assert!((wading.pace(0.75) - 0.55).abs() < 1e-5);
        assert!((wading.pace(1.0) - 0.4).abs() < 1e-5);
        assert_eq!(wading.pace(1.3), 0.4);
        assert_eq!(
            (wading.no_sprint, wading.no_jump, wading.tread),
            (0.4, 0.7, 1.4)
        );
        assert_eq!(wading.carried(0.2), 0.0);
        assert!(wading.carried(0.6) < wading.carried(1.0));
        assert_eq!(wading.carried(1.4), 1.0);
        assert_eq!(wading.carried(3.0), 1.0);
    }

    /// Both bodies get the stage 01 radius and step, and capsules as tall
    /// as themselves.
    #[test]
    fn one_radius_for_every_body() {
        let movement = Movement::from_repository();
        assert_eq!(movement.capsule_radius, 0.35);
        assert_eq!(movement.step_height, 0.45);
        for body in [BodyMeasurements::TEST_MALE, BodyMeasurements::TEST_FEMALE] {
            assert_eq!(movement.capsule_height(&body, 0.0), body.height);
            // The stance and the capsule's height are two ways of saying
            // the same thing.
            for stance in [0.0, 0.25, 0.5, 1.0] {
                let height = movement.capsule_height(&body, stance);
                assert!(height > 2.0 * movement.capsule_radius);
                assert!((movement.stance_of(&body, height) - stance).abs() < 1e-5);
            }
        }
    }
}
