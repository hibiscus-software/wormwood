/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The first-person eye over the whole range of the view's pitch
//! (handoff 12a), measured on both bodies read from their files and posed
//! as the game poses them: standing, at three crouch heights and prone,
//! with empty hands and with a rifle. Run with `--nocapture` for the
//! figures.

use bevy::prelude::*;

use super::eye::steady_eye;
use crate::{
    character::{
        animation::{
            of_lower_body,
            rifle::{Layer, RifleMotion, layer::chest_turn},
        },
        bench::{self, Body, Clips, Pose},
        ik::feet::{self, Footing, Ground},
        procedural::{Breath, Hold, PoseTuning, UpperBody, aim, pose as lay_layers},
        skeleton::{Bone, Joints, SPINE_JOINTS},
    },
    inventory::defs::Rig,
    player::{Movement, Posture},
};

/// How a body of the test holds itself: on its feet, so far down to the
/// full crouch, or lying.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::player) enum Stood {
    Upright(f32),
    Prone,
}

impl Stood {
    pub fn crouch(self) -> f32 {
        match self {
            Self::Upright(crouch) => crouch,
            Self::Prone => 0.0,
        }
    }

    pub fn lying(self) -> f32 {
        match self {
            Self::Upright(_) => 0.0,
            Self::Prone => 1.0,
        }
    }

    pub fn posture(self) -> Posture {
        match self {
            Self::Upright(_) => Posture::Upright,
            Self::Prone => Posture::Prone,
        }
    }
}

/// A body standing still as the game poses it: the legs of the
/// locomotion, blended down to the crouch, and over them a rifle take
/// with the chest held where the take has it.
pub(in crate::player) fn stood<'a>(
    clips: &Clips,
    body: &'a Body,
    stance: Stood,
    take: Option<(&RifleMotion, &Rig, &str)>,
) -> Pose<'a> {
    let name = |clip| clips.set.name(clip).to_owned();
    let mut pose = match stance {
        Stood::Prone => clips.pose(body, &name(clips.set.prone_idle), 0.5),
        Stood::Upright(crouch) => {
            let mut pose = clips.pose(body, &name(clips.set.idle), 0.5);
            if crouch > 0.0 {
                let low = clips.pose(body, &name(clips.set.crouch_idle), 0.5);
                for (joint, low) in pose.joints.iter_mut().zip(&low.joints) {
                    joint.translation = joint.translation.lerp(low.translation, crouch);
                    joint.rotation = joint.rotation.slerp(low.rotation, crouch);
                }
            }
            pose
        }
    };
    if let Some((motion, takes, take)) = take {
        let id = motion.find(take).unwrap();
        let info = motion.get(id);
        let clip = takes.clip(&info.name).unwrap();
        let upper = info.layer == Layer::Upper;
        clips.lay_from(&mut pose, takes, clip, 0.0, |bone| {
            !upper || !of_lower_body(bone)
        });
        if upper {
            let wanted = motion.chest(id, 0.0);
            for n in 1..=SPINE_JOINTS {
                let chest = pose.rotation(Bone::Spine(SPINE_JOINTS)).unwrap();
                let turn = chest_turn(chest, wanted, 1.0 / f32::from(SPINE_JOINTS - n + 1));
                pose.turn(Bone::Spine(n), turn).unwrap();
            }
        }
    }
    pose
}

/// What a look did to a pose: where the camera is, and how far the posed
/// head's eyes are from it.
struct Seen {
    camera: Vec3,
    apart: f32,
}

/// The stances of the test and the rifle takes each is held in.
const CASES: [(&str, Stood, &[&str]); 5] = [
    ("standing", Stood::Upright(0.0), &["Ready", "Sight"]),
    (
        "a third crouched",
        Stood::Upright(1.0 / 3.0),
        &["Ready", "Sight"],
    ),
    (
        "two thirds crouched",
        Stood::Upright(2.0 / 3.0),
        &["Ready", "CrouchSight"],
    ),
    ("crouched", Stood::Upright(1.0), &["Ready", "CrouchSight"]),
    ("prone", Stood::Prone, &["ProneSight"]),
];

/// Handoff 12a, steps 1 and 2: over the whole range of the view's pitch,
/// in every stance, armed or not, on both bodies, the first-person camera
/// stays inside its caps and the posed head's eyes stay near it.
#[test]
fn the_eye_is_steady_over_the_whole_pitch_range() {
    let Some((bodies, clips)) = bench::bodies() else {
        eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
        return;
    };
    let motion = RifleMotion::from_repository();
    let Some(takes) = bench::read_glb(&motion.file) else {
        eprintln!("skipped: the takes are not on disk (git lfs pull)");
        return;
    };
    let movement = Movement::from_repository();
    let tuning = PoseTuning::from_repository();
    let flat = Some(Ground {
        height: 0.0,
        normal: Vec3::Y,
    });
    for (name, body) in &bodies {
        for (what, stance, held_in) in CASES {
            let armed = held_in.iter().map(|take| Some(*take));
            for take in std::iter::once(None).chain(armed) {
                let was = stood(
                    &clips,
                    body,
                    stance,
                    take.map(|take| (&motion, &takes, take)),
                );
                let steady = steady_eye(
                    &clips.set,
                    &body.measurements,
                    stance.crouch(),
                    stance.posture(),
                );
                // A take down the sights has the eye behind them.
                let sight = take
                    .and_then(|take| motion.view(motion.find(take)?, 0.0))
                    .map(|(eye, _)| (eye, 1.0));
                let hold = Hold {
                    held: if take.is_some() { 1.0 } else { 0.0 },
                    sight,
                    shoulder: None,
                };
                let sighted = if sight.is_some() { 1.0 } else { 0.0 };
                // The body as the player's is told to hold itself.
                let standing = UpperBody {
                    hips: 1.0 - stance.lying(),
                    crouch: stance.crouch(),
                    lying: stance.lying(),
                    eye: Some(steady),
                    ..default()
                };
                let (lowest, highest) = movement.look.pitch(stance.lying());
                let look = |pitch: f32| {
                    let mut pose = was.clone();
                    let upper = UpperBody { pitch, ..standing };
                    let done =
                        lay_layers(&mut pose, &tuning, &upper, hold, Breath::default()).unwrap();
                    let mut footing = Footing::default();
                    if stance != Stood::Prone {
                        feet::place(
                            &mut pose,
                            &tuning.feet,
                            body.measurements.ankle_height,
                            done.animated_feet.unwrap(),
                            [flat; 2],
                            &mut footing,
                            1.0,
                            10.0,
                        )
                        .unwrap();
                    }
                    let hips = footing.ground();
                    let camera = done.first_person_eye(steady, &tuning.aim.eye, sighted, hips);
                    let head = match sight {
                        Some((eye, _)) => pose.placed(Bone::Head).unwrap().transform_point3(eye),
                        None => pose.eyes(),
                    };
                    Seen {
                        camera,
                        apart: head.distance(camera),
                    }
                };
                let level = look(0.0).camera;
                let stance_upright = 1.0 - stance.lying();
                // To 60 degrees up and down, the handoff's acceptance, and
                // to the ends of the view.
                let mut worst = [(Vec3::ZERO, 0.0_f32); 2];
                for step in -18_i32..=18 {
                    let pitch = (step as f32 * 5.0).to_radians().clamp(lowest, highest);
                    let seen = look(pitch);
                    let ranges = if step.abs() <= 12 { 0..2 } else { 1..2 };
                    for range in ranges {
                        let (camera, apart) = &mut worst[range];
                        let moved = seen.camera - level;
                        camera.x = camera.x.max(moved.xz().length());
                        camera.y = camera.y.max(moved.y.abs());
                        // Under a look down the body is drawn back from
                        // under the view on purpose (handoff 12c, step
                        // 8), and the head, which the view does not
                        // draw, with it: that much is not counted.
                        let drawn = aim::cleared(pitch)
                            * stance_upright
                            * Vec2::new(aim::CLEAR_BACK, aim::CLEAR_DOWN).length();
                        *apart = apart.max((seen.apart - drawn).max(0.0));
                    }
                }
                let [(to_60, apart_60), (whole, apart)] = worst;
                // The posed head is within a hand's breadth of the camera
                // to 60 degrees up and down everywhere, and to the ends
                // of the view in a crouch and prone. Standing, a head
                // that looks straight down at its feet is 12 to 16 cm
                // lower than one that looks ahead, the camera takes 4 of
                // them and straight legs do not get longer: the rest is
                // in the body.
                let ends = if stance == Stood::Upright(0.0) {
                    0.15
                } else {
                    0.10
                };
                assert!(
                    apart_60 <= 0.10 && apart <= ends,
                    "{name} {what} {take:?}: the head is {apart_60} m from the camera to 60 \
                     degrees and {apart} m over the whole range"
                );
                let reach = tuning.aim.eye;
                assert!(
                    whole.x <= reach.aside + 1e-5 && whole.y <= reach.up + 1e-5,
                    "{name} {what} {take:?}: the camera goes {whole}"
                );
                println!(
                    "{name} {what} {}: camera {:.3} m over the ground and {:.3} m up or down to \
                     60 degrees ({:.3} and {:.3} over the whole range); head {:.3} m from it \
                     ({:.3})",
                    take.unwrap_or("unarmed"),
                    to_60.x,
                    to_60.y,
                    whole.x,
                    whole.y,
                    apart_60,
                    apart
                );
            }
        }
    }
}
