/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rifle review of the character tab (handoff 11c): the nine rifle
//! takes and the ten finger poses, one at a time, on the inspected
//! character with the rifle in its hands.
//!
//! The controls: the take (off, or one of the nine; a handling take plays
//! over its hold), playing or stopped, a step of one frame either way
//! (held, the buttons repeat), the handling take again from its start,
//! whether it starts again at its end, how fast, a finger pose held on
//! the hands it is of, and the camera (out of the eyes, or free of the
//! body). Below them: where the take is, how much of the body the layer
//! has, what each hand is on at this moment, how far the left wrist is
//! from where the take's grip has it, and the events of the takes as
//! they are passed.
//!
//! The character goes on being moved by its owner meanwhile: stand, walk
//! or crouch, and the take is laid over it.
//!
//! The camera is the owner's: the control only says what is wanted
//! ([`RifleReview::wanted`]) and shows what the owner says it is.

use bevy::prelude::*;
use imgui::Ui;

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
/// How many events the tab lists, and for how long, seconds.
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

/// What a click on the review's controls asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    /// This take, or the review off.
    Take(Option<TakeId>),
    /// Playing, or stopped.
    Playing(bool),
    /// The take stopped and moved this many frames on.
    Step(i32),
    /// A handling take starts again at its end, or plays once.
    Looping(bool),
    /// One of [`SPEEDS`], by its place among them.
    Speed(usize),
    /// This finger pose, by its place among [`HandPoses::poses`], or none.
    Pose(Option<usize>),
    /// The camera here.
    Camera(ReviewCamera),
    /// The take again, from its start.
    Replay,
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
}

/// Does what was asked of the review.
pub fn apply(review: &mut RifleReview, drive: &mut RifleDrive, motion: &RifleMotion, asked: Asked) {
    match asked {
        Asked::Take(take) => {
            review.take = take;
            review.worst = 0.0;
            review.events.clear();
            // A handling take is played from its start.
            drive.play = review.take;
        }
        Asked::Playing(playing) => review.paused = !playing,
        Asked::Step(frames) => {
            review.paused = true;
            drive.step += frames as f32 / motion.rate;
        }
        Asked::Looping(looping) => {
            review.looping = looping;
            if review.looping {
                drive.play = review.take;
            }
        }
        Asked::Speed(speed) => review.speed = speed.min(SPEEDS.len() - 1),
        Asked::Pose(pose) => review.pose = pose,
        Asked::Camera(camera) => review.wanted = Some(camera),
        Asked::Replay => drive.play = review.take,
    }
}

/// What a take is called in the list: its name, and whether it is a hold
/// or a handling take played over one.
fn take_name(motion: &RifleMotion, take: Option<TakeId>) -> String {
    let Some(take) = take else {
        return "off".to_owned();
    };
    let take = motion.get(take);
    match &take.over {
        Some(hold) => format!("{} (over {hold})", take.name),
        None => format!("{} (hold)", take.name),
    }
}

/// What a finger pose is called in the list: its name and the hands it
/// is of.
fn pose_name(poses: &HandPoses, pose: Option<usize>) -> String {
    let Some(pose) = pose.and_then(|pose| poses.poses.get(pose)) else {
        return "off".to_owned();
    };
    let hands = match (pose.sets(Side::Left), pose.sets(Side::Right)) {
        (true, true) => "both hands",
        (true, false) => "left hand",
        _ => "right hand",
    };
    format!("{} ({hands})", pose.name)
}

/// The review's controls. `driven` is whether the character has a rifle
/// layer to put a take on; without one they are greyed out.
pub(super) fn controls(
    ui: &Ui,
    review: &RifleReview,
    motion: &RifleMotion,
    poses: &HandPoses,
    driven: bool,
) -> Option<Asked> {
    let mut asked = None;
    let _id = ui.push_id("rifle");
    if !driven {
        ui.text_disabled("this character has no rifle layer");
    }
    ui.disabled(!driven, || {
        if let Some(_combo) = ui.begin_combo("take", take_name(motion, review.take)) {
            let choices = std::iter::once(None).chain((0..motion.takes.len()).map(Some));
            for choice in choices.map(|choice| choice.map(TakeId)) {
                let picked = ui
                    .selectable_config(take_name(motion, choice))
                    .selected(review.take == choice)
                    .build();
                if picked {
                    asked = Some(Asked::Take(choice));
                }
            }
        }
        let mut playing = !review.paused;
        if ui.checkbox("playing", &mut playing) {
            asked = Some(Asked::Playing(playing));
        }
        {
            // Held, the two step buttons go on stepping.
            let _repeat = ui.push_button_repeat(true);
            ui.same_line();
            if ui.button("a frame back") {
                asked = Some(Asked::Step(-1));
            }
            ui.same_line();
            if ui.button("a frame on") {
                asked = Some(Asked::Step(1));
            }
        }
        ui.same_line();
        if ui.button("play it again") {
            asked = Some(Asked::Replay);
        }
        let mut looping = review.looping;
        if ui.checkbox("a handling take starts again at its end", &mut looping) {
            asked = Some(Asked::Looping(looping));
        }
        ui.text("speed");
        for (at, speed) in SPEEDS.iter().enumerate() {
            ui.same_line();
            if ui.radio_button_bool(format!("{speed} x"), review.speed == at) {
                asked = Some(Asked::Speed(at));
            }
        }
        if let Some(_combo) = ui.begin_combo("finger pose", pose_name(poses, review.pose)) {
            let choices = std::iter::once(None).chain((0..poses.poses.len()).map(Some));
            for choice in choices {
                let picked = ui
                    .selectable_config(pose_name(poses, choice))
                    .selected(review.pose == choice)
                    .build();
                if picked {
                    asked = Some(Asked::Pose(choice));
                }
            }
        }
        ui.text("camera");
        for (name, camera) in [
            ("out of the eyes", ReviewCamera::FirstPerson),
            ("free of the body", ReviewCamera::Free),
        ] {
            ui.same_line();
            if ui.radio_button_bool(name, review.camera == camera) {
                asked = Some(Asked::Camera(camera));
            }
        }
    });
    asked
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

/// Where the take is and what the hands are on: a label and what to say
/// of it, for each line.
pub fn describe(
    review: &RifleReview,
    layer: &RifleLayer,
    motion: &RifleMotion,
    grips: &Grips,
) -> Vec<(&'static str, String)> {
    let Some(share) = layer
        .shares
        .iter()
        .max_by(|a, b| a.weight.total_cmp(&b.weight))
    else {
        return Vec::new();
    };
    let take = motion.get(share.take);
    let (frame, _, _) = motion.frames_at(share.take, share.time);
    let mut lines = vec![
        (
            "rifle",
            format!(
                "{} {:.3} of {:.2} s, frame {frame} of {}",
                take.name,
                share.time,
                take.duration,
                take.frames - 1
            ),
        ),
        (
            "layer",
            format!(
                "upper {:.2}, whole {:.2}, sights {:.2}",
                layer.upper, layer.full, layer.sighted
            ),
        ),
    ];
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
        lines.push((
            label,
            format!(
                "{}; {}",
                on(grips, share.take, side, share.time),
                fingers.join(", ")
            ),
        ));
    }
    if let Some(drift) = review.drift {
        lines.push((
            "left wrist off",
            format!(
                "{:.1} mm (most {:.1} mm)",
                drift * 1000.0,
                review.worst * 1000.0
            ),
        ));
    }
    lines
}

/// The readouts under the controls: the lines of [`describe`], and the
/// events of the takes as they were passed, newest first.
pub(super) fn readouts(
    ui: &Ui,
    review: &RifleReview,
    layer: &RifleLayer,
    motion: &RifleMotion,
    grips: &Grips,
) {
    let lines = describe(review, layer, motion, grips);
    if lines.is_empty() {
        return;
    }
    super::readout(ui, "rifle lines", &lines);
    if review.events.is_empty() {
        return;
    }
    ui.text_disabled("events passed");
    let events: Vec<(&str, String)> = review
        .events
        .iter()
        .map(|passed| {
            (
                passed.take.as_str(),
                format!("{}, {:.1} s ago", passed.name, passed.ago),
            )
        })
        .collect();
    super::readout(ui, "rifle events", &events);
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

/// Keeps the events of the inspected character's takes for the tab.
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
        .add_systems(Update, drive.after(super::draw).before(RifleSystems))
        .add_systems(Update, listen.after(RifleSystems))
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
    fn the_controls_reach_every_take_and_pose() {
        let motion = RifleMotion::from_repository();
        let poses = HandPoses::from_repository();
        let mut review = RifleReview::default();
        let mut drive = RifleDrive::default();
        assert_eq!(take_name(&motion, review.take), "off");

        // The nine takes in the pilot's order.
        let mut seen = Vec::new();
        for at in 0..motion.takes.len() {
            apply(
                &mut review,
                &mut drive,
                &motion,
                Asked::Take(Some(TakeId(at))),
            );
            seen.push(take_name(&motion, review.take));
            // Each is asked to be played as it is picked.
            assert_eq!(drive.play, review.take);
        }
        assert_eq!(seen.len(), 9);
        assert!(seen[0].starts_with("Ready (hold)"), "{}", seen[0]);
        assert!(seen[5].starts_with("MagOut (over Ready"), "{}", seen[5]);
        assert_eq!(review.take, motion.find("SafeOff"));
        // And off again, with nothing left to play.
        review.worst = 0.3;
        apply(&mut review, &mut drive, &motion, Asked::Take(None));
        assert_eq!(review.take, None);
        assert_eq!(drive.play, None);
        assert_eq!(review.worst, 0.0);

        // The ten finger poses, and off.
        let mut seen = vec![pose_name(&poses, None)];
        for at in 0..poses.poses.len() {
            apply(&mut review, &mut drive, &motion, Asked::Pose(Some(at)));
            seen.push(pose_name(&poses, review.pose));
        }
        assert_eq!(seen[0], "off");
        seen.dedup();
        assert_eq!(seen.len(), 11);
        assert!(
            seen.iter().any(|pose| pose == "HP_Handguard (left hand)"),
            "{seen:?}"
        );

        // A step stops the take and moves it a frame.
        apply(&mut review, &mut drive, &motion, Asked::Playing(true));
        assert!(!review.paused);
        drive.step = 0.0;
        apply(&mut review, &mut drive, &motion, Asked::Step(-1));
        assert!(review.paused);
        assert!((drive.step + 1.0 / 30.0).abs() < 1e-6);

        // Playing again from the start, and a take that loops, ask for
        // the take.
        apply(
            &mut review,
            &mut drive,
            &motion,
            Asked::Take(Some(TakeId(5))),
        );
        drive.play = None;
        apply(&mut review, &mut drive, &motion, Asked::Replay);
        assert_eq!(drive.play, Some(TakeId(5)));
        drive.play = None;
        apply(&mut review, &mut drive, &motion, Asked::Looping(false));
        assert_eq!(drive.play, None);
        apply(&mut review, &mut drive, &motion, Asked::Looping(true));
        assert_eq!(drive.play, Some(TakeId(5)));

        // The speed stops at its ends.
        apply(&mut review, &mut drive, &motion, Asked::Speed(99));
        assert_eq!(review.speed(), 2.0);
        apply(&mut review, &mut drive, &motion, Asked::Speed(0));
        assert_eq!(review.speed(), 0.1);

        // The camera control only asks.
        apply(
            &mut review,
            &mut drive,
            &motion,
            Asked::Camera(ReviewCamera::Free),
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
