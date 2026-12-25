/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! From a character's [`AnimationDrive`] to the weight and time of every
//! clip, each frame.
//!
//! The pose is a mix of five groups that fade into each other: upright
//! (standing and crouched strides mixed by stance), prone, the clip of a
//! change between the two, the air, and sitting in a seat. Within upright, a turn on the
//! spot takes over from standing still, and a landing's knee bend is
//! added on top of everything (an additive clip, so the strides under it
//! carry on).

use bevy::prelude::*;

use super::{
    AnimationRig, Contact, Footfall, LocomotionGraph,
    blend::{self, Stride, ease},
    clips::{ClipId, ClipSet},
    rifle::RifleLayer,
};

/// How long one group takes to give way to another, seconds.
const GROUP_FADE_S: f32 = 0.14;
/// How long the pose takes to follow a change of velocity, seconds.
const VELOCITY_FADE_S: f32 = 0.08;
/// The jump clip opens on a crouch before the feet leave the ground; the
/// body is already in the air when it is played, so it starts here.
const JUMP_SKIP_S: f32 = 0.2;
/// How long the jump clip takes to give way to the air loop, seconds.
const JUMP_FADE_S: f32 = 0.25;
/// The share of the pose that must be striding for a foot to be heard.
const FOOTFALL_MOVING: f32 = 0.25;
/// How fast the landing's knee bend is played: a light landing is over
/// sooner than a heavy one.
const LAND_RATE_LIGHT: f32 = 1.9;
const LAND_RATE_HEAVY: f32 = 1.15;
/// The bend comes in over this long (the clip starts with the feet just
/// down and the knees already giving), seconds.
const LAND_FADE_IN_S: f32 = 0.07;
const LAND_FADE_OUT_S: f32 = 0.35;

/// What a character is doing, for its animation. Whoever moves the
/// character writes this; the animation reads nothing else.
#[derive(Component, Clone, Debug, Default)]
pub struct AnimationDrive {
    /// Velocity over the ground in the body's own space, m/s: x to its
    /// left, y forward.
    pub velocity: Vec2,
    /// 0 standing to 1 fully crouched.
    pub stance: f32,
    pub posture: DrivePosture,
    pub grounded: bool,
    /// Turning on the spot, while standing still.
    pub turning: Option<Turning>,
    /// Set when the feet leave the ground in a jump; taken by the driver.
    pub jumped: bool,
    /// Set when the feet come down; taken by the driver.
    pub landing: Option<Landing>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DrivePosture {
    /// On its feet, at any stance.
    #[default]
    Upright,
    /// Going down to prone, `progress` 0 to 1.
    ToProne {
        progress: f32,
        from_crouch: bool,
    },
    Prone,
    /// Getting up from prone, `progress` 0 to 1.
    FromProne {
        progress: f32,
        to_crouch: bool,
    },
    Airborne,
    /// Sitting in a seat (a vehicle's), whoever put the body there.
    Seated,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    pub left: bool,
    /// 0 to 1 through the turn.
    pub progress: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub heavy: bool,
    /// How much of a heavy landing's knee bend is laid over the pose, 0
    /// to 1.
    pub strength: f32,
}

/// What the driver did last frame, for the debug view.
#[derive(Component, Clone, Debug, Default)]
pub struct AnimationReport {
    /// Every clip with a weight, heaviest first.
    pub weights: Vec<(String, f32)>,
    /// Upright, prone, changing between them, in the air, seated.
    pub groups: [f32; 5],
    /// Where the stride is, 0 to 1; the left foot comes down at 0.
    pub stride: f32,
}

const UPRIGHT: usize = 0;
const PRONE: usize = 1;
const CHANGING: usize = 2;
const AIR: usize = 3;
const SEATED: usize = 4;
/// How long sitting down and standing up take to show, seconds: slower
/// than the other groups, as the body is carried to the seat meanwhile.
const SEAT_FADE_S: f32 = 0.3;

/// What the driver carries from frame to frame.
#[derive(Component, Clone, Debug)]
pub(super) struct DriverState {
    fresh: bool,
    groups: [f32; 5],
    velocity: Vec2,
    /// Phase of the upright stride.
    stride: f32,
    /// Phase of the crawl.
    crawl: f32,
    /// Seconds, for the clips that only pass time.
    clock: f32,
    /// Seconds into the jump clip.
    jump: Option<f32>,
    /// A landing and the seconds into it.
    landing: Option<(Landing, f32)>,
    /// The change clip last played, kept while it fades out.
    change: Option<(ClipId, f32)>,
}

impl Default for DriverState {
    fn default() -> Self {
        Self {
            fresh: true,
            groups: [1.0, 0.0, 0.0, 0.0, 0.0],
            velocity: Vec2::ZERO,
            stride: 0.0,
            crawl: 0.0,
            clock: 0.0,
            jump: None,
            landing: None,
            change: None,
        }
    }
}

/// The pose being put together: a weight and a time for every clip.
struct Pose<'a> {
    set: &'a ClipSet,
    weights: Vec<f32>,
    times: Vec<f32>,
}

impl Pose<'_> {
    fn add(&mut self, clip: ClipId, weight: f32, time: f32) {
        if weight <= 0.0 {
            return;
        }
        let info = self.set.info(clip);
        self.weights[clip.0] += weight;
        self.times[clip.0] = if info.looping {
            time.rem_euclid(info.duration)
        } else {
            time.clamp(0.0, info.duration)
        };
    }

    /// Adds a stride: its still clip runs on the clock, the rest on the
    /// phase.
    fn add_stride(&mut self, stride: &Stride, still: ClipId, weight: f32, phase: f32, clock: f32) {
        for share in &stride.shares {
            let time = if share.clip == still {
                clock
            } else {
                phase * self.set.info(share.clip).duration
            };
            self.add(share.clip, share.weight * weight, time);
        }
    }
}

/// True when a phase that went from `before` to `after` (wrapping at 1)
/// passed `mark`.
fn passed(before: f32, after: f32, mark: f32) -> bool {
    if after >= before {
        before < mark && mark <= after
    } else {
        mark > before || mark <= after
    }
}

/// The feet that came down as a stride's phase went from `before` to
/// `after`, by the marks of its heaviest clip: true for a left foot.
fn steps(set: &ClipSet, stride: &Stride, before: f32, after: f32) -> Vec<bool> {
    let Some(share) = stride
        .shares
        .iter()
        .max_by(|a, b| a.weight.total_cmp(&b.weight))
    else {
        return Vec::new();
    };
    let marks = &set.info(share.clip).footfalls;
    let fell = |marks: &[f32]| marks.iter().any(|&mark| passed(before, after, mark));
    let mut feet = Vec::new();
    if fell(&marks.left) {
        feet.push(true);
    }
    if fell(&marks.right) {
        feet.push(false);
    }
    feet
}

/// The hands and knees that came down as a crawl's phase went from
/// `before` to `after`, by the marks of its heaviest clip: what it was,
/// and true for a left one.
fn crawl_steps(set: &ClipSet, crawl: &Stride, before: f32, after: f32) -> Vec<(Contact, bool)> {
    let Some(share) = crawl
        .shares
        .iter()
        .max_by(|a, b| a.weight.total_cmp(&b.weight))
    else {
        return Vec::new();
    };
    let marks = &set.info(share.clip).crawl;
    [
        (Contact::Hand, true, &marks.left_hand),
        (Contact::Hand, false, &marks.right_hand),
        (Contact::Knee, true, &marks.left_knee),
        (Contact::Knee, false, &marks.right_knee),
    ]
    .into_iter()
    .filter(|(_, _, marks)| marks.iter().any(|&mark| passed(before, after, mark)))
    .map(|(kind, left, _)| (kind, left))
    .collect()
}

type Driven<'a> = (
    Entity,
    &'a AnimationRig,
    &'a mut AnimationDrive,
    &'a mut DriverState,
    &'a mut AnimationReport,
    Option<&'a RifleLayer>,
);

pub(super) fn drive(
    time: Res<Time>,
    set: Res<ClipSet>,
    graph: Option<Res<LocomotionGraph>>,
    mut rigs: Query<Driven>,
    mut players: Query<&mut AnimationPlayer>,
    mut footfalls: MessageWriter<Footfall>,
) {
    let Some(graph) = graph else {
        return;
    };
    let dt = time.delta_secs();
    for (entity, rig, mut drive, mut state, mut report, rifle) in &mut rigs {
        let Ok(mut player) = players.get_mut(rig.player) else {
            continue;
        };
        let state = &mut *state;
        let scale = rig.leg_scale;

        // Which group the posture asks for; the others fade out.
        let wanted = match drive.posture {
            DrivePosture::Upright => UPRIGHT,
            DrivePosture::Prone => PRONE,
            DrivePosture::ToProne { .. } | DrivePosture::FromProne { .. } => CHANGING,
            DrivePosture::Airborne => AIR,
            DrivePosture::Seated => SEATED,
        };
        let fresh = state.fresh;
        let follow = |fade: f32| {
            if fresh { 1.0 } else { 1.0 - (-dt / fade).exp() }
        };
        let step = follow(if wanted == SEATED || state.groups[SEATED] > 0.01 {
            SEAT_FADE_S
        } else {
            GROUP_FADE_S
        });
        for (group, weight) in state.groups.iter_mut().enumerate() {
            let target = if group == wanted { 1.0 } else { 0.0 };
            *weight += (target - *weight) * step;
        }
        let total: f32 = state.groups.iter().sum();
        state.groups.iter_mut().for_each(|weight| *weight /= total);
        state.velocity += (drive.velocity - state.velocity) * follow(VELOCITY_FADE_S);
        state.fresh = false;
        state.clock += dt;
        let velocity = state.velocity;
        let stance = drive.stance.clamp(0.0, 1.0);

        let mut pose = Pose {
            set: &set,
            weights: vec![0.0; set.clips.len()],
            times: vec![0.0; set.clips.len()],
        };

        // Upright: standing and crouched strides share one phase.
        let standing = blend::standing(&set, velocity, scale);
        let crouched = blend::single(&set, set.crouch_idle, &set.crouch_walk, velocity, scale);
        let cadence = standing.cadence + (crouched.cadence - standing.cadence) * stance;
        let before = state.stride;
        state.stride = (state.stride + cadence * dt).fract();
        // The feet are heard where the clip the stride is mostly made of
        // puts them down.
        let striding = if stance < 0.5 { &standing } else { &crouched };
        if drive.grounded && state.groups[UPRIGHT] > 0.5 && striding.moving > FOOTFALL_MOVING {
            for left in steps(&set, striding, before, state.stride) {
                footfalls.write(Footfall {
                    character: entity,
                    left,
                    kind: Contact::Foot,
                });
            }
        }

        // A landing's knee bend is laid over whatever the upright pose is,
        // as much of it as the fall was hard; a turn on the spot takes
        // over the standing part of the pose.
        if let Some(landing) = drive.landing.take() {
            state.landing = Some((landing, 0.0));
        }
        let upright = state.groups[UPRIGHT];
        if let Some((landing, at)) = state.landing {
            let rate = if landing.heavy {
                LAND_RATE_HEAVY
            } else {
                LAND_RATE_LIGHT
            };
            let length = set.info(set.land_bend).duration / rate;
            if at >= length {
                state.landing = None;
            } else {
                let shown = landing.strength.clamp(0.0, 1.0)
                    * ease(at / LAND_FADE_IN_S)
                    * ease((length - at) / LAND_FADE_OUT_S);
                pose.add(set.land_bend, upright * shown, at * rate);
                state.landing = Some((landing, at + dt));
            }
        }
        let mut stood = upright * (1.0 - stance);
        if let Some(turning) = drive.turning {
            let clip = if turning.left {
                set.turn_left
            } else {
                set.turn_right
            };
            let progress = turning.progress.clamp(0.0, 1.0);
            let shown = (progress * std::f32::consts::PI).sin().max(0.0) * (1.0 - standing.moving);
            pose.add(clip, stood * shown, progress * set.info(clip).duration);
            stood *= 1.0 - shown;
        }
        pose.add_stride(&standing, set.idle, stood, state.stride, state.clock);
        pose.add_stride(
            &crouched,
            set.crouch_idle,
            upright * stance,
            state.stride,
            state.clock,
        );

        // Prone.
        let crawling = blend::single(&set, set.prone_idle, &set.crawl, velocity, scale);
        let before = state.crawl;
        state.crawl = (state.crawl + crawling.cadence * dt).fract();
        // A crawl is heard where its hands and knees come down.
        if drive.grounded && state.groups[PRONE] > 0.5 && crawling.moving > FOOTFALL_MOVING {
            for (kind, left) in crawl_steps(&set, &crawling, before, state.crawl) {
                footfalls.write(Footfall {
                    character: entity,
                    left,
                    kind,
                });
            }
        }
        pose.add_stride(
            &crawling,
            set.prone_idle,
            state.groups[PRONE],
            state.crawl,
            state.clock,
        );

        // Between upright and prone: whoever drives says how far along.
        match drive.posture {
            DrivePosture::ToProne {
                progress,
                from_crouch,
            } => {
                let clip = if from_crouch {
                    set.crouch_to_prone
                } else {
                    set.stand_to_prone
                };
                state.change = Some((clip, progress * set.info(clip).duration));
            }
            DrivePosture::FromProne {
                progress,
                to_crouch,
            } => {
                let clip = if to_crouch {
                    set.prone_to_crouch
                } else {
                    set.prone_to_stand
                };
                state.change = Some((clip, progress * set.info(clip).duration));
            }
            _ => {}
        }
        match state.change {
            Some((clip, at)) => pose.add(clip, state.groups[CHANGING], at),
            // Nothing to show for it: give its share to standing.
            None => pose.add(set.idle, state.groups[CHANGING], state.clock),
        }

        // The air: the jump clip gives way to the falling loop.
        if drive.jumped {
            drive.jumped = false;
            state.jump = Some(JUMP_SKIP_S);
        }
        if drive.posture != DrivePosture::Airborne {
            state.jump = None;
        }
        let mut falling = state.groups[AIR];
        if let Some(at) = state.jump {
            let length = set.info(set.jump_start).duration;
            let shown = 1.0 - ease((at - (length - JUMP_FADE_S)) / JUMP_FADE_S);
            pose.add(set.jump_start, falling * shown, at);
            falling *= 1.0 - shown;
            state.jump = (at + dt < length).then_some(at + dt);
        }
        pose.add(set.air, falling, state.clock);

        // In a seat.
        pose.add(set.sit_idle, state.groups[SEATED], state.clock);

        // Where a rifle take has the body, the poses give way to it: they
        // keep the joints the take leaves alone (`rifle::layer`). What
        // is laid over the pose is laid over the take as well.
        let left = rifle.map_or(1.0, RifleLayer::locomotion);
        for (clip, &node) in graph.nodes.iter().enumerate() {
            let Some(playing) = player.animation_mut(node) else {
                continue;
            };
            let weight = if ClipId(clip) == set.land_bend {
                pose.weights[clip]
            } else {
                pose.weights[clip] * left
            };
            if playing.weight() != weight {
                playing.set_weight(weight);
            }
            if weight > 0.0 {
                playing.set_seek_time(pose.times[clip]);
            }
        }

        report.groups = state.groups;
        report.stride = state.stride;
        report.weights.clear();
        report.weights.extend(
            pose.weights
                .iter()
                .enumerate()
                .filter(|(_, weight)| **weight > 0.001)
                .map(|(clip, &weight)| (set.name(ClipId(clip)).to_owned(), weight)),
        );
        report.weights.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_passed_once_a_stride() {
        assert!(passed(0.4, 0.6, 0.5));
        assert!(!passed(0.6, 0.7, 0.5));
        assert!(!passed(0.5, 0.6, 0.5));
        // Round the end of the stride.
        assert!(passed(0.95, 0.02, 0.0));
        assert!(passed(0.95, 0.02, 0.97));
        assert!(!passed(0.95, 0.02, 0.5));
        // Standing still passes nothing.
        assert!(!passed(0.5, 0.5, 0.5));
        assert!(!passed(0.0, 0.0, 0.0));
    }

    /// A jog puts each foot down once a stride, left then right, however
    /// the frames fall.
    #[test]
    fn a_stride_is_two_steps() {
        let set = ClipSet::from_repository();
        let stride = blend::standing(&set, Vec2::new(0.0, 3.6), 1.0);
        for frames in [7, 30, 144] {
            let mut feet = Vec::new();
            for frame in 0..frames {
                let before = frame as f32 / frames as f32;
                let after = ((frame + 1) as f32 / frames as f32).fract();
                feet.extend(steps(&set, &stride, before, after));
            }
            feet.sort_unstable();
            assert_eq!(feet, [false, true], "{frames} frames a stride");
        }
        let still = blend::standing(&set, Vec2::ZERO, 1.0);
        assert!(still.moving < FOOTFALL_MOVING);
    }

    /// A crawl puts each hand down once a cycle and each knee once or
    /// twice, and nothing lying still.
    #[test]
    fn a_crawl_is_hands_and_knees() {
        let set = ClipSet::from_repository();
        let crawl = blend::single(&set, set.prone_idle, &set.crawl, Vec2::new(0.0, 0.7), 1.0);
        assert!(crawl.moving > FOOTFALL_MOVING);
        for frames in [9, 60, 200] {
            let mut down = Vec::new();
            for frame in 0..frames {
                let before = frame as f32 / frames as f32;
                let after = ((frame + 1) as f32 / frames as f32).fract();
                down.extend(crawl_steps(&set, &crawl, before, after));
            }
            let count = |kind: Contact, left: bool| {
                down.iter().filter(|step| **step == (kind, left)).count()
            };
            assert_eq!(count(Contact::Hand, true), 1, "{frames} frames");
            assert_eq!(count(Contact::Hand, false), 1, "{frames} frames");
            assert!((1..=2).contains(&count(Contact::Knee, true)));
            assert!((1..=2).contains(&count(Contact::Knee, false)));
            assert_eq!(count(Contact::Foot, true), 0);
        }
        let still = blend::single(&set, set.prone_idle, &set.crawl, Vec2::ZERO, 1.0);
        assert!(still.moving < FOOTFALL_MOVING);
    }
}
