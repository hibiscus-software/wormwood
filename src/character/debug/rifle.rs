/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rifle review of the character panel (handoff 11c): the nine rifle
//! takes and the ten finger poses, one at a time, on the inspected
//! character with the rifle in its hands.
//!
//! The rows: the take (off, or one of the nine; a handling take plays
//! over its hold), playing or stopped, a step of one frame either way,
//! whether a handling take starts again at its end, how fast, a finger
//! pose held on the hands it is of, and the camera (out of the eyes, or
//! free of the body). Enter plays the handling take again from its
//! start. Below them: where the take is, how much of the body the layer
//! has, what each hand is on at this moment, how far the left wrist is
//! from where the take's grip has it, and the events of the takes as
//! they are passed.
//!
//! The character goes on being moved by its owner meanwhile: stand, walk
//! or crouch, and the take is laid over it.
//!
//! The camera is the owner's: the row only says what is wanted
//! ([`RifleReview::wanted`]) and shows what the owner says it is.

use std::fmt::Write;

use bevy::prelude::*;

use super::Inspected;
use crate::character::{
    animation::rifle::{
        Grips, HandPoses, RifleDrive, RifleEvent, RifleLayer, RifleMotion, RifleSystems, TakeId,
        WantsRifle,
    },
    skeleton::{Bone, CharacterSkeleton, Side},
};

/// The speeds the takes can be played at.
const SPEEDS: [f32; 5] = [0.1, 0.25, 0.5, 1.0, 2.0];
const FULL_SPEED: usize = 3;
/// How many events the panel lists, and for how long, seconds.
const EVENTS_SHOWN: usize = 6;
const EVENT_SHOWN_S: f32 = 4.0;

/// Where the review looks from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReviewCamera {
    /// Out of the character's eyes.
    #[default]
    FirstPerson,
    /// Free of the body.
    Free,
}

/// A row of the review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RifleRow {
    Take,
    Playing,
    Step,
    Loop,
    Speed,
    Pose,
    Camera,
}

/// An event of a take, as it was passed.
#[derive(Clone, Debug, PartialEq)]
pub struct Passed {
    pub take: String,
    pub name: String,
    /// Seconds since.
    pub ago: f32,
}

/// What the review is showing.
#[derive(Resource, Clone, Debug)]
pub struct RifleReview {
    /// The take; none, and the review is off.
    pub take: Option<TakeId>,
    pub paused: bool,
    /// A handling take starts again at its end.
    pub looping: bool,
    /// Which of [`SPEEDS`].
    speed: usize,
    /// The finger pose held on the hands, by its place among
    /// [`HandPoses::poses`].
    pub pose: Option<usize>,
    /// Where the owner of the camera says it is.
    pub camera: ReviewCamera,
    /// Where the review asks for it to be; taken by the camera's owner.
    pub wanted: Option<ReviewCamera>,
    /// The last events, newest first.
    pub events: Vec<Passed>,
    /// How far the left wrist is from where the take has it on the
    /// rifle, metres, and the most it has been since the take was
    /// picked.
    pub drift: Option<f32>,
    pub worst: f32,
    /// The review had the character's rifle layer last frame.
    was_on: bool,
}

impl Default for RifleReview {
    fn default() -> Self {
        Self {
            take: None,
            paused: false,
            looping: true,
            speed: FULL_SPEED,
            pose: None,
            camera: ReviewCamera::default(),
            wanted: None,
            events: Vec::new(),
            drift: None,
            worst: 0.0,
            was_on: false,
        }
    }
}

impl RifleReview {
    pub fn speed(&self) -> f32 {
        SPEEDS[self.speed]
    }

    /// The review has something on the character: the measurements of
    /// the body make room for it in the panel.
    pub fn on(&self) -> bool {
        self.take.is_some() || self.pose.is_some()
    }
}

/// One of `count` choices after an optional one, `step` on: none, the
/// first, ..., the last, none.
fn around(now: Option<usize>, count: usize, step: i32) -> Option<usize> {
    let at = now.map_or(0, |now| now as i32 + 1);
    match (at + step).rem_euclid(count as i32 + 1) {
        0 => None,
        next => Some(next as usize - 1),
    }
}

/// Left or Right on a row of the review.
pub fn steer(
    review: &mut RifleReview,
    drive: &mut RifleDrive,
    motion: &RifleMotion,
    poses: &HandPoses,
    row: RifleRow,
    step: i32,
) {
    match row {
        RifleRow::Take => {
            let next = around(review.take.map(|take| take.0), motion.takes.len(), step);
            review.take = next.map(TakeId);
            review.worst = 0.0;
            review.events.clear();
            // A handling take is played from its start.
            drive.play = review.take;
        }
        RifleRow::Playing => review.paused = !review.paused,
        RifleRow::Step => {
            review.paused = true;
            drive.step += step as f32 / motion.rate;
        }
        RifleRow::Loop => {
            review.looping = !review.looping;
            if review.looping {
                drive.play = review.take;
            }
        }
        RifleRow::Speed => {
            review.speed = (review.speed as i32 + step).clamp(0, SPEEDS.len() as i32 - 1) as usize;
        }
        RifleRow::Pose => review.pose = around(review.pose, poses.poses.len(), step),
        RifleRow::Camera => {
            review.wanted = Some(match review.camera {
                ReviewCamera::FirstPerson => ReviewCamera::Free,
                ReviewCamera::Free => ReviewCamera::FirstPerson,
            });
        }
    }
}

/// Enter: the take again, from its start.
pub fn replay(review: &RifleReview, drive: &mut RifleDrive) {
    drive.play = review.take;
}

/// A row's label and what it shows.
pub fn row(
    review: &RifleReview,
    motion: &RifleMotion,
    poses: &HandPoses,
    row: RifleRow,
) -> (&'static str, String) {
    match row {
        RifleRow::Take => (
            "rifle take",
            match review.take {
                None => "off".to_owned(),
                Some(take) => {
                    let take = motion.get(take);
                    match &take.over {
                        Some(hold) => format!("{} (over {hold}, Enter plays it)", take.name),
                        None => format!("{} (hold)", take.name),
                    }
                }
            },
        ),
        RifleRow::Playing => (
            "rifle playing",
            if review.paused { "stopped" } else { "playing" }.to_owned(),
        ),
        RifleRow::Step => ("rifle step", "a frame back or on".to_owned()),
        RifleRow::Loop => (
            "rifle loop",
            if review.looping { "on" } else { "once" }.to_owned(),
        ),
        RifleRow::Speed => ("rifle speed", format!("{} x", review.speed())),
        RifleRow::Pose => (
            "finger pose",
            review
                .pose
                .and_then(|pose| poses.poses.get(pose))
                .map_or_else(
                    || "off".to_owned(),
                    |pose| {
                        let hands = match (pose.sets(Side::Left), pose.sets(Side::Right)) {
                            (true, true) => "both hands",
                            (true, false) => "left hand",
                            _ => "right hand",
                        };
                        format!("{} ({hands})", pose.name)
                    },
                ),
        ),
        RifleRow::Camera => (
            "review camera",
            match review.camera {
                ReviewCamera::FirstPerson => "first person",
                ReviewCamera::Free => "free",
            }
            .to_owned(),
        ),
    }
}

/// What a hand is on at a moment of a take.
fn on(grips: &Grips, take: TakeId, side: Side, seconds: f32) -> String {
    let hand = grips.takes[take.0].hand(side);
    let targets: Vec<&str> = hand
        .contacts
        .iter()
        .filter(|window| window.start <= seconds && seconds <= window.end)
        .map(|window| window.target.as_str())
        .collect();
    if targets.is_empty() {
        "nothing".to_owned()
    } else {
        targets.join(", ")
    }
}

/// The lines under the rows: where the take is and what happened in it.
pub fn describe(
    out: &mut String,
    review: &RifleReview,
    layer: &RifleLayer,
    motion: &RifleMotion,
    grips: &Grips,
) {
    let Some(share) = layer
        .shares
        .iter()
        .max_by(|a, b| a.weight.total_cmp(&b.weight))
    else {
        return;
    };
    let take = motion.get(share.take);
    let (frame, _, _) = motion.frames_at(share.take, share.time);
    let _ = writeln!(
        out,
        "\nrifle              {} {:.3} of {:.2} s, frame {frame} of {}",
        take.name,
        share.time,
        take.duration,
        take.frames - 1
    );
    let _ = writeln!(
        out,
        "layer              upper {:.2}, whole {:.2}, sights {:.2}",
        layer.upper, layer.full, layer.sighted
    );
    for side in Side::BOTH {
        let label = match side {
            Side::Left => "left hand on",
            Side::Right => "right hand on",
        };
        let fingers: Vec<String> = grips
            .poses(motion, share.take, side, share.time)
            .into_iter()
            .map(|(pose, weight)| format!("{pose} {weight:.2}"))
            .collect();
        let _ = writeln!(
            out,
            "{label:<18} {}; {}",
            on(grips, share.take, side, share.time),
            fingers.join(", ")
        );
    }
    if let Some(drift) = review.drift {
        let _ = writeln!(
            out,
            "left wrist off     {:.1} mm (most {:.1} mm)",
            drift * 1000.0,
            review.worst * 1000.0
        );
    }
    for passed in &review.events {
        let _ = writeln!(
            out,
            "  {:<12} {:<14} {:.1} s ago",
            passed.take, passed.name, passed.ago
        );
    }
}

/// Puts the review on the inspected character's rifle layer, and takes
/// it off again when the review is turned off.
fn drive(
    mut commands: Commands,
    mut review: ResMut<RifleReview>,
    mut inspected: Query<(Entity, &mut RifleDrive, Has<WantsRifle>), With<Inspected>>,
) {
    let Some((entity, mut drive, has_rifle)) = inspected.iter_mut().next() else {
        return;
    };
    let on = review.take.is_some();
    if !on && !review.was_on {
        // Not the review's: whoever owns the character has its rifle.
        return;
    }
    let rate = if review.paused { 0.0 } else { review.speed() };
    let mut wanted = RifleDrive {
        hold: drive.hold.filter(|_| on),
        // The review shows one hold at a time.
        mix: Vec::new(),
        // And from where its takes have the eye.
        take_view: 1.0,
        rate,
        repeat: review.looping,
        ..drive.clone()
    };
    // In no hold yet (the character was changed): the take brings it.
    if on && wanted.hold.is_none() && wanted.play.is_none() {
        wanted.play = review.take;
    }
    if *drive != wanted {
        *drive = wanted;
    }
    if on != has_rifle {
        if on {
            commands.entity(entity).insert(WantsRifle);
        } else {
            commands.entity(entity).remove::<WantsRifle>();
        }
    }
    if review.was_on != on {
        review.was_on = on;
    }
}

/// Keeps the events of the inspected character's takes for the panel.
fn listen(
    time: Res<Time<Real>>,
    mut review: ResMut<RifleReview>,
    mut events: MessageReader<RifleEvent>,
    inspected: Query<Entity, With<Inspected>>,
) {
    let fresh: Vec<Passed> = events
        .read()
        .filter(|event| inspected.contains(event.character))
        .map(|event| Passed {
            take: event.take.clone(),
            name: event.name.clone(),
            ago: 0.0,
        })
        .collect();
    if fresh.is_empty() && review.events.is_empty() {
        return;
    }
    let review = &mut *review;
    for passed in &mut review.events {
        passed.ago += time.delta_secs();
    }
    for passed in fresh {
        review.events.insert(0, passed);
    }
    review.events.truncate(EVENTS_SHOWN);
    review.events.retain(|passed| passed.ago < EVENT_SHOWN_S);
}

/// Holds the picked finger pose on the hands it is of, over whatever the
/// clips have the fingers doing.
fn hold_pose(
    review: Res<RifleReview>,
    poses: Res<HandPoses>,
    inspected: Query<&CharacterSkeleton, With<Inspected>>,
    mut joints: Query<&mut Transform>,
) {
    let Some(pose) = review.pose.and_then(|pose| poses.poses.get(pose)) else {
        return;
    };
    for skeleton in &inspected {
        for joint in &pose.joints {
            let Some(mut at) = skeleton
                .get(joint.bone)
                .and_then(|entity| joints.get_mut(entity).ok())
            else {
                continue;
            };
            if at.rotation != joint.rotation {
                at.rotation = joint.rotation;
            }
        }
    }
}

/// How far the left wrist is from where the take has it on the rifle.
/// The rifle is in the right hand, so this is the left wrist as seen
/// from the right, against the same in the take's grips.
pub fn wrist_drift(
    left_from_right: Vec3,
    grips: &Grips,
    motion: &RifleMotion,
    take: TakeId,
    seconds: f32,
) -> f32 {
    let right = grips.wrist(motion, take, Side::Right, seconds);
    let left = grips.wrist(motion, take, Side::Left, seconds);
    let wanted = right
        .compute_affine()
        .inverse()
        .transform_point3(left.translation);
    left_from_right.distance(wanted)
}

/// Measures the left wrist against the take, once the frame's pose is in
/// the world.
fn measure(
    mut review: ResMut<RifleReview>,
    (motion, grips): (Res<RifleMotion>, Res<Grips>),
    inspected: Query<(&CharacterSkeleton, &RifleLayer), With<Inspected>>,
    places: Query<&GlobalTransform>,
) {
    let measured = inspected.iter().next().and_then(|(skeleton, layer)| {
        // Between two takes the hands are between two grips.
        let share = layer.shares.iter().find(|share| share.weight > 0.999)?;
        let right = places.get(skeleton.get(Bone::Hand(Side::Right))?).ok()?;
        let left = places.get(skeleton.get(Bone::Hand(Side::Left))?).ok()?;
        let seen = right
            .affine()
            .inverse()
            .transform_point3(left.translation());
        Some(wrist_drift(seen, &grips, &motion, share.take, share.time))
    });
    if review.drift != measured {
        review.drift = measured;
    }
    if let Some(drift) = measured.filter(|drift| *drift > review.worst) {
        review.worst = drift;
    }
}

pub(super) fn build(app: &mut App) {
    use crate::character::animation::AnimationStages;

    app.init_resource::<RifleReview>()
        .add_systems(Update, drive.after(super::steer).before(RifleSystems))
        .add_systems(Update, listen.after(RifleSystems).before(super::show_panel))
        .add_systems(PostUpdate, hold_pose.in_set(AnimationStages::Ik))
        .add_systems(
            PostUpdate,
            measure.after(bevy::transform::TransformSystems::Propagate),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_go_round_every_take_and_pose() {
        let motion = RifleMotion::from_repository();
        let poses = HandPoses::from_repository();
        let mut review = RifleReview::default();
        let mut drive = RifleDrive::default();
        assert!(!review.on());

        // Right from off: the nine takes in the pilot's order, and off.
        let mut seen = Vec::new();
        for _ in 0..10 {
            steer(&mut review, &mut drive, &motion, &poses, RifleRow::Take, 1);
            seen.push(row(&review, &motion, &poses, RifleRow::Take).1);
            // Each is asked to be played as it is picked.
            assert_eq!(drive.play, review.take);
        }
        assert!(seen[0].starts_with("Ready (hold)"), "{}", seen[0]);
        assert!(seen[5].starts_with("MagOut (over Ready"), "{}", seen[5]);
        assert_eq!(seen[9], "off");
        assert_eq!(seen.iter().filter(|take| *take != "off").count(), 9);
        // Left from off is the last of them.
        steer(&mut review, &mut drive, &motion, &poses, RifleRow::Take, -1);
        assert_eq!(review.take, motion.find("SafeOff"));
        assert!(review.on());

        // The ten finger poses, and off.
        let mut seen = Vec::new();
        for _ in 0..11 {
            steer(&mut review, &mut drive, &motion, &poses, RifleRow::Pose, 1);
            seen.push(row(&review, &motion, &poses, RifleRow::Pose).1);
        }
        assert_eq!(seen[10], "off");
        seen.dedup();
        assert_eq!(seen.len(), 11);
        assert!(
            seen.iter().any(|pose| pose == "HP_Handguard (left hand)"),
            "{seen:?}"
        );

        // A step stops the take and moves it a frame.
        review.paused = false;
        drive.step = 0.0;
        steer(&mut review, &mut drive, &motion, &poses, RifleRow::Step, -1);
        assert!(review.paused);
        assert!((drive.step + 1.0 / 30.0).abs() < 1e-6);

        // The speed stops at its ends.
        for _ in 0..9 {
            steer(&mut review, &mut drive, &motion, &poses, RifleRow::Speed, 1);
        }
        assert_eq!(review.speed(), 2.0);
        for _ in 0..9 {
            steer(
                &mut review,
                &mut drive,
                &motion,
                &poses,
                RifleRow::Speed,
                -1,
            );
        }
        assert_eq!(review.speed(), 0.1);

        // The camera row only asks.
        steer(
            &mut review,
            &mut drive,
            &motion,
            &poses,
            RifleRow::Camera,
            1,
        );
        assert_eq!(review.wanted, Some(ReviewCamera::Free));
        assert_eq!(review.camera, ReviewCamera::FirstPerson);
    }

    /// A left wrist where the take's grip has it is not off it; one a
    /// centimetre away is a centimetre off.
    #[test]
    fn the_left_wrist_is_measured_from_the_right() {
        let motion = RifleMotion::from_repository();
        let grips = Grips::from_repository();
        for (id, take) in motion.takes.iter().enumerate() {
            let take_id = TakeId(id);
            let at = take.duration * 0.4;
            let right = grips.wrist(&motion, take_id, Side::Right, at);
            let left = grips.wrist(&motion, take_id, Side::Left, at);
            let seen = right
                .compute_affine()
                .inverse()
                .transform_point3(left.translation);
            assert!(wrist_drift(seen, &grips, &motion, take_id, at) < 1e-6);
            let off = wrist_drift(seen + Vec3::X * 0.01, &grips, &motion, take_id, at);
            assert!((off - 0.01).abs() < 1e-6);
        }
    }
}
