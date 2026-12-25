/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rifle takes measured on the game's male body, in code (handoff
//! 11c, step 7). The body is posed from the files the game plays, the
//! way the game lays them: the pelvis and legs from a locomotion clip,
//! the rest from a rifle take, the chest then turned to where the take
//! has it (`rifle::layer::chest_turn`), the rifle in the right hand
//! where the parts file has it ([`Handling::in_hand`]), the eye where the
//! take has it in the head. What is measured is then what the game
//! shows: how far the sight line is from the view, the eye from the rear
//! sight, the butt from the shoulder, each wrist from its grip.
//!
//! Run with `--nocapture` to read the numbers.

use std::f32::consts::PI;

use bevy::{math::Affine3A, prelude::*};

use super::held::{Handling, spec_of_takes};
use crate::{
    character::{
        animation::{
            ClipSet,
            rifle::{
                Grips, Layer, RifleMotion, TakeId,
                layer::{Share, chest_turn},
            },
        },
        skeleton::{Bone, SPINE_JOINTS, Side},
    },
    core::tiered_textures::on_disk,
    inventory::{
        Definitions,
        defs::{
            Rig,
            rig::{Clip, Keys},
        },
        fitting::Builds,
    },
};

/// The male body of the game.
const BODY: &str = "models/characters/char_male_01/body.near.glb";
/// The female body: the takes are not fitted to her, but must load.
const FEMALE_BODY: &str = "models/character/pilot_female/body.near.glb";

/// The nodes and clips of a binary glTF file; nothing where it is not on
/// disk (`git lfs pull`).
fn read_glb(asset: &str) -> Option<Rig> {
    let bytes = std::fs::read(on_disk(asset)).ok()?;
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    if bytes.len() < 20 || &bytes[..4] != b"glTF" {
        return None;
    }
    let json_end = 20 + word(12);
    let mut gltf: serde_json::Value = serde_json::from_slice(&bytes[20..json_end]).ok()?;
    // The one buffer is the file's own second chunk.
    if let Some(buffer) = gltf
        .get_mut("buffers")
        .and_then(|buffers| buffers.get_mut(0))
    {
        buffer["uri"] = "bin".into();
    }
    let bin = bytes.get(json_end + 8..).map(<[u8]>::to_vec);
    Rig::parse(&gltf.to_string(), |_| bin.clone())
}

/// True for the joints the upper-body takes are kept off: the pelvis and
/// the legs.
fn of_lower_body(name: &str) -> bool {
    Bone::all()
        .into_iter()
        .find(|bone| bone.name() == name)
        .is_some_and(|bone| {
            let mut at = bone;
            loop {
                match at {
                    Bone::Thigh(_) | Bone::Pelvis => return true,
                    Bone::Spine(_) => return false,
                    _ => match at.parent() {
                        Some(parent) => at = parent,
                        None => return false,
                    },
                }
            }
        })
}

/// The files the game plays and the body it plays them on.
struct Bench {
    body: Rig,
    locomotion: Rig,
    takes: Rig,
    motion: RifleMotion,
    grips: Grips,
    handling: Handling,
    set: ClipSet,
}

/// The body in a pose, and the rifle in its hands.
struct Posed {
    world: Vec<Affine3A>,
    /// The rifle in the body's space.
    rifle: Affine3A,
}

impl Bench {
    fn new() -> Option<Self> {
        let motion = RifleMotion::from_repository();
        Some(Self {
            body: read_glb(BODY)?,
            locomotion: read_glb("animations/character/locomotion.glb")?,
            takes: read_glb(&motion.file)?,
            grips: Grips::from_repository(),
            handling: Handling::from_repository(&motion)?,
            set: ClipSet::from_repository(),
            motion,
        })
    }

    /// Lays a clip on the joints of the body that `takes` picks.
    fn lay(
        &self,
        pose: &mut [Transform],
        rig: &Rig,
        clip: &Clip,
        seconds: f32,
        takes: impl Fn(&str) -> bool,
    ) {
        let mut posed = rig.rest();
        clip.apply(seconds, &mut posed);
        for track in &clip.tracks {
            let name = rig.nodes[track.node].name.as_str();
            let Some(joint) = self.body.node(name).filter(|_| takes(name)) else {
                continue;
            };
            match track.keys {
                Keys::Translation(_) => pose[joint].translation = posed[track.node].translation,
                Keys::Rotation(_) => pose[joint].rotation = posed[track.node].rotation,
                Keys::Scale(_) => pose[joint].scale = posed[track.node].scale,
            }
        }
    }

    fn joint(&self, bone: Bone) -> usize {
        self.body.node(&bone.name()).unwrap()
    }

    /// The body as the game poses it: `legs` of the locomotion at
    /// `stride` seconds under `take` at `seconds`, with the chest held
    /// or not.
    fn pose(&self, legs: &str, stride: f32, take: TakeId, seconds: f32, held: bool) -> Posed {
        let info = self.motion.get(take);
        let mut pose = self.body.rest();
        let walk = self.locomotion.clip(legs).unwrap();
        self.lay(&mut pose, &self.locomotion, walk, stride, |_| true);
        let clip = self.takes.clip(&info.name).unwrap();
        let upper = info.layer == Layer::Upper;
        self.lay(&mut pose, &self.takes, clip, seconds, |name| {
            !upper || !of_lower_body(name)
        });
        if upper && held {
            let wanted = self.motion.chest(take, seconds);
            let chest = self.joint(Bone::Spine(SPINE_JOINTS));
            let facing = |pose: &[Transform]| {
                self.body.world(pose)[chest]
                    .to_scale_rotation_translation()
                    .1
            };
            for n in 1..=SPINE_JOINTS {
                let joint = self.joint(Bone::Spine(n));
                let turn = chest_turn(facing(&pose), wanted, 1.0 / f32::from(SPINE_JOINTS - n + 1));
                let parent = self.body.nodes[joint].parent.unwrap();
                let frame = self.body.world(&pose)[parent]
                    .to_scale_rotation_translation()
                    .1;
                pose[joint].rotation =
                    (frame.inverse() * turn * frame * pose[joint].rotation).normalize();
            }
        }
        let world = self.body.world(&pose);
        let share = [Share {
            take,
            weight: 1.0,
            time: seconds,
        }];
        let in_hand = self.handling.in_hand(&self.motion, &share);
        let rifle = world[self.joint(Bone::Hand(Side::Right))] * in_hand.compute_affine();
        Posed { world, rifle }
    }

    /// The view down the sights of a pose: where the eye is and how the
    /// camera is turned, in the body's space. The body faces +Z and a
    /// camera looks down its own -Z.
    fn view(&self, posed: &Posed, take: TakeId, seconds: f32) -> (Vec3, Quat) {
        let (eye, sway) = self.motion.view(take, seconds).unwrap();
        let head = posed.world[self.joint(Bone::Head)];
        (head.transform_point3(eye), Quat::from_rotation_y(PI) * sway)
    }

    /// How far each wrist is from where the take's grip has it on the
    /// rifle: metres and degrees, the left then the right.
    fn wrists(&self, posed: &Posed, take: TakeId, seconds: f32) -> [(f32, f32); 2] {
        Side::BOTH.map(|side| {
            let wanted = posed.rifle
                * self
                    .grips
                    .wrist(&self.motion, take, side, seconds)
                    .compute_affine();
            let wrist = posed.world[self.joint(Bone::Hand(side))];
            let (_, wanted_turn, wanted_at) = wanted.to_scale_rotation_translation();
            let (_, turn, at) = wrist.to_scale_rotation_translation();
            (
                at.distance(wanted_at),
                turn.angle_between(wanted_turn).to_degrees(),
            )
        })
    }
}

/// How far the sight line is from the way the camera looks, and how far
/// the rifle is rolled about it from the camera's upright, degrees; and
/// how far the eye is off the line and behind `optic`, metres.
fn sighting(posed: &Posed, optic: Vec3, eye: Vec3, camera: Quat) -> (f32, f32, f32, f32) {
    let (_, turned, _) = posed.rifle.to_scale_rotation_translation();
    let line = turned * Vec3::NEG_Z;
    let ahead = camera * Vec3::NEG_Z;
    let off = line.angle_between(ahead).to_degrees();
    // The rifle's upright seen in the camera's own frame.
    let up = camera.inverse() * (turned * Vec3::Y);
    let roll = up.x.atan2(up.y).to_degrees();
    let from = eye - posed.rifle.transform_point3(optic);
    let behind = -from.dot(line);
    let aside = (from + line * behind).length();
    (off, roll, aside, behind)
}

#[derive(Default, Debug)]
struct Worst {
    off: f32,
    roll: f32,
    aside: f32,
    relief: (f32, f32),
    left: (f32, f32),
    right: (f32, f32),
    eye: (Vec3, Vec3),
}

/// Measures a take at each of its frames (between two, the joints turn
/// and the grips' wrists go straight, which is not the take's doing),
/// on legs that go through `legs` meanwhile.
fn measure(bench: &Bench, legs: &str, take: &str, held: bool) -> Worst {
    let id = bench.motion.find(take).unwrap();
    let info = bench.motion.get(id);
    let stride = bench.locomotion.clip(legs).unwrap().duration;
    let mut worst = Worst {
        relief: (f32::MAX, f32::MIN),
        eye: (Vec3::MAX, Vec3::MIN),
        ..default()
    };
    for frame in 0..info.frames {
        let at = (frame as f32 / bench.motion.rate).min(info.duration);
        // The legs go round a little more than three times while the
        // take goes through once: no moment of one meets the same
        // moment of the other twice.
        let share = frame as f32 / info.frames as f32;
        let posed = bench.pose(legs, (share * 3.37).fract() * stride, id, at, held);
        if info.view.is_some() {
            let (eye, camera) = bench.view(&posed, id, at);
            let (off, roll, aside, behind) = sighting(&posed, bench.motion.optic, eye, camera);
            worst.off = worst.off.max(off);
            worst.roll = worst.roll.max(roll.abs());
            worst.aside = worst.aside.max(aside);
            worst.relief = (worst.relief.0.min(behind), worst.relief.1.max(behind));
            worst.eye = (worst.eye.0.min(eye), worst.eye.1.max(eye));
        }
        let [left, right] = bench.wrists(&posed, id, at);
        worst.left = (worst.left.0.max(left.0), worst.left.1.max(left.1));
        worst.right = (worst.right.0.max(right.0), worst.right.1.max(right.1));
    }
    worst
}

/// The name of the walk straight ahead.
fn walk(bench: &Bench) -> String {
    bench.set.name(bench.set.walk[0]).to_owned()
}

/// In `Sight`, standing still, the sight line is the camera's line and
/// the rifle is upright in the view: the acceptance of handoff 11c, with
/// its 0.2 degrees. Walking forward it stays so, because the chest is
/// held; without the hold it would not.
#[test]
fn the_sights_are_on_the_view() {
    let Some(bench) = Bench::new() else {
        eprintln!("skipped: the character or its clips are not on disk (git lfs pull)");
        return;
    };
    let idle = bench.set.name(bench.set.idle).to_owned();
    let crouch = bench.set.name(bench.set.crouch_idle).to_owned();
    let crouch_walk = bench.set.name(bench.set.crouch_walk[0]).to_owned();
    for (take, legs, moving) in [
        ("Sight", idle.clone(), false),
        ("Sight", walk(&bench), true),
        ("SightShot", idle.clone(), false),
        ("CrouchSight", crouch, false),
        ("CrouchSight", crouch_walk, true),
    ] {
        let seen = measure(&bench, &legs, take, true);
        println!(
            "{take} over {legs}: sight line {:.3} deg off the view, rolled {:.3} deg, eye {:.2} mm \
             off the line and {:.1} to {:.1} mm behind the optic point; the eye moves over \
             {:.1} x {:.1} x {:.1} mm",
            seen.off,
            seen.roll,
            seen.aside * 1000.0,
            seen.relief.0 * 1000.0,
            seen.relief.1 * 1000.0,
            (seen.eye.1.x - seen.eye.0.x) * 1000.0,
            (seen.eye.1.y - seen.eye.0.y) * 1000.0,
            (seen.eye.1.z - seen.eye.0.z) * 1000.0,
        );
        // The recoil of a shot takes the sights off the view for a
        // moment, as it should; a hold does not.
        if take != "SightShot" {
            assert!(seen.off < 0.2, "{take} over {legs}: {} degrees", seen.off);
            assert!(seen.roll < 0.2, "{take} over {legs}: rolled {}", seen.roll);
        }
        assert!(seen.aside < 0.001, "{take} over {legs}: {} m", seen.aside);
        assert!(
            seen.relief.0 > 0.05 && seen.relief.1 < 0.15,
            "{take} over {legs}: {:?}",
            seen.relief
        );
        // The hips' roll and sway do not reach the chest: walking, the
        // eye rides up and down with the hips and little else.
        if moving {
            let free = measure(&bench, &legs, take, false);
            println!(
                "  without the chest hold: {:.2} deg off the view, rolled {:.2} deg",
                free.off, free.roll
            );
            assert!(
                free.off > seen.off * 5.0,
                "the hold does nothing: {}",
                free.off
            );
        }
    }
}

/// Both wrists are where the takes' grips have them on the rifle, in
/// every take, standing and walking: the left hand does not drift off
/// the rifle as the hips move, because both arms hang from the chest
/// and the rifle is in the right hand.
#[test]
fn the_hands_are_on_their_grips() {
    let Some(bench) = Bench::new() else {
        return;
    };
    let idle = bench.set.name(bench.set.idle).to_owned();
    let walk = walk(&bench);
    let mut most_walking: f32 = 0.0;
    for take in &bench.motion.takes {
        for legs in [&idle, &walk] {
            let seen = measure(&bench, legs, &take.name, true);
            println!(
                "{} over {legs}: left wrist {:.2} mm, {:.2} deg; right wrist {:.2} mm, {:.2} deg",
                take.name,
                seen.left.0 * 1000.0,
                seen.left.1,
                seen.right.0 * 1000.0,
                seen.right.1
            );
            // The retarget left the wrists within 2 mm of the pilot's.
            assert!(seen.left.0 < 0.0025, "{}: left {}", take.name, seen.left.0);
            assert!(
                seen.right.0 < 0.0025,
                "{}: right {}",
                take.name,
                seen.right.0
            );
            assert!(
                seen.left.1 < 1.0 && seen.right.1 < 1.0,
                "{}: {seen:?}",
                take.name
            );
            if legs == &walk && take.layer == Layer::Upper {
                most_walking = most_walking.max(seen.left.0);
            }
        }
    }
    println!(
        "largest left-hand drift while walking: {:.2} mm",
        most_walking * 1000.0
    );
}

/// The butt of the stock is in the shoulder and the eye is behind the
/// rear sight, in `Sight`, standing and walking.
#[test]
fn the_stock_is_in_the_shoulder() {
    let Some(bench) = Bench::new() else {
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let spec = spec_of_takes(&bench.motion, &defs, &builds).unwrap();
    let places = spec.places(&defs);
    // The box of a part in the rifle's space.
    let part = |id: &str| {
        let index = spec
            .parts
            .iter()
            .position(|part| defs.get(part.def).id == id)
            .unwrap();
        let rig = defs.rig_of(defs.get(spec.parts[index].def))?;
        let placed = &places[index];
        Some(
            rig.bounds(placed.pose.as_ref()?, &placed.hidden)?
                .moved(&placed.at),
        )
    };
    let (Some(pad), Some(rear)) = (
        part("MOD_BUTTPAD_MAGPUL_CTR"),
        part("MOD_SIGHT_MAGPUL_MBUS_PRO_LR_REAR"),
    ) else {
        eprintln!("skipped: the weapon models are not on disk (git lfs pull)");
        return;
    };
    // The muzzle is along -Z: the pad's rear face is its far +Z end.
    let butt = Vec3::new(pad.centre().x, pad.centre().y, pad.max.z);
    // The rear sight's leaf stands up from the rail: its aperture is in
    // its upper part.
    let aperture = Vec3::new(rear.centre().x, bench.motion.optic.y, rear.centre().z);
    let id = bench.motion.find("Sight").unwrap();
    let idle = bench.set.name(bench.set.idle).to_owned();
    for legs in [idle, walk(&bench)] {
        let stride = bench.locomotion.clip(&legs).unwrap().duration;
        let (mut nearest, mut farthest) = (f32::MAX, f32::MIN);
        let (mut near_eye, mut far_eye) = (f32::MAX, f32::MIN);
        let mut inside: f32 = f32::MIN;
        for frame in 0..60 {
            let share = frame as f32 / 60.0;
            let posed = bench.pose(
                &legs,
                (share * 3.37).fract() * stride,
                id,
                share * 4.0,
                true,
            );
            let shoulder = posed.world[bench.joint(Bone::UpperArm(Side::Right))].translation;
            let butt = posed.rifle.transform_point3(butt);
            let apart = butt.distance(Vec3::from(shoulder));
            (nearest, farthest) = (nearest.min(apart), farthest.max(apart));
            // How far the butt is behind the front of the shoulder joint
            // (the body faces +Z).
            inside = inside.max(shoulder.z - butt.z);
            let (eye, _) = bench.view(&posed, id, share * 4.0);
            let to_sight = eye.distance(posed.rifle.transform_point3(aperture));
            (near_eye, far_eye) = (near_eye.min(to_sight), far_eye.max(to_sight));
        }
        println!(
            "Sight over {legs}: butt pad {:.1} to {:.1} mm from the right shoulder joint (at most \
             {:.1} mm behind it); right eye {:.1} to {:.1} mm from the rear sight",
            nearest * 1000.0,
            farthest * 1000.0,
            inside * 1000.0,
            near_eye * 1000.0,
            far_eye * 1000.0
        );
        // In the pocket of the shoulder: within a hand's breadth of the
        // joint, and the same standing and walking.
        assert!(
            farthest < 0.12,
            "the butt is {farthest} m from the shoulder"
        );
        assert!(
            farthest - nearest < 0.01,
            "the butt moves {nearest} to {farthest}"
        );
        // A flip-up sight is looked through from a few centimetres to a
        // hand's breadth.
        assert!(near_eye > 0.03 && far_eye < 0.16, "{near_eye} to {far_eye}");
        assert!(far_eye - near_eye < 0.005);
    }
}

/// The clip file the game plays has the nine takes under their names,
/// no joint but the pelvis is moved from its place in any of them (no
/// bone changes length), and their lengths are the data's.
#[test]
fn the_clip_file_has_the_nine_takes() {
    let Some(bench) = Bench::new() else {
        return;
    };
    let names: Vec<&str> = bench
        .takes
        .clips
        .iter()
        .map(|clip| clip.name.as_str())
        .collect();
    let wanted: Vec<&str> = bench
        .motion
        .takes
        .iter()
        .map(|take| take.name.as_str())
        .collect();
    assert_eq!(names, wanted);
    // The female body shares the rig: the takes load on her as well.
    let female = read_glb(FEMALE_BODY);
    if female.is_none() {
        eprintln!("not checked on the female body: her file is not on disk");
    }
    for (clip, take) in bench.takes.clips.iter().zip(&bench.motion.takes) {
        assert!(
            (clip.duration - take.duration).abs() < 1e-4,
            "{}",
            take.name
        );
        for track in &clip.tracks {
            let name = &bench.takes.nodes[track.node].name;
            assert!(
                bench.body.node(name).is_some(),
                "{}: no joint {name}",
                take.name
            );
            assert!(
                female.as_ref().is_none_or(|body| body.node(name).is_some()),
                "{}: the female body has no joint {name}",
                take.name
            );
            assert_eq!(track.times.len(), take.frames, "{} {name}", take.name);
            match track.keys {
                Keys::Rotation(_) => {}
                Keys::Translation(_) => assert_eq!(name, "pelvis", "{}", take.name),
                Keys::Scale(_) => panic!("{}: {name} is scaled", take.name),
            }
        }
        // Every joint of the upper body is keyed: the take leaves none
        // of it to the locomotion.
        let keyed = |name: &str| {
            clip.tracks
                .iter()
                .any(|track| bench.takes.nodes[track.node].name == name)
        };
        for bone in Bone::all().into_iter().filter(|bone| !bone.is_socket()) {
            assert!(
                keyed(&bone.name()),
                "{}: {} is not keyed",
                take.name,
                bone.name()
            );
        }
    }
}

/// The events in the data are the pilot's own (`grips.json`), where the
/// pilot is on this machine.
#[test]
fn the_events_are_those_of_the_pilots_grips() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/player_motion/pilot3/grips.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("skipped: the pilot is not built here (tools/player_motion/rebuild.py)");
        return;
    };
    let pilot: serde_json::Value = serde_json::from_str(&text).unwrap();
    let motion = RifleMotion::from_repository();
    for take in &motion.takes {
        let theirs = pilot["clips"][&take.name]["events"].as_array().unwrap();
        assert_eq!(theirs.len(), take.events.len(), "{}", take.name);
        for (event, their) in take.events.iter().zip(theirs) {
            let (name, time) = match their {
                serde_json::Value::Array(pair) => (pair[0].as_str(), pair[1].as_f64()),
                other => (
                    other["name"].as_str(),
                    other["time_s"].as_f64().or(other["time"].as_f64()),
                ),
            };
            assert_eq!(Some(event.name.as_str()), name, "{}", take.name);
            let time = time.unwrap() as f32;
            assert!(
                (event.time - time).abs() < 1e-4,
                "{} {}",
                take.name,
                event.name
            );
        }
    }
}

/// Handoff 12, "rifle grips". The body as the game poses it with a rifle
/// (legs of the locomotion, the take above, the chest held), then leaned
/// and looking up and down, its feet put on the ground, and its arms
/// bent to the rifle's grips: in `Ready`, `Sight` and `CrouchSight`,
/// standing, walking, turning and at every crouch height, on both
/// bodies, the left wrist is within 5 mm of its grip on the rifle
/// whenever the take has the hand on it. Run with `--nocapture` for the
/// figures, which are the handoff's report.
#[test]
fn the_left_hand_stays_on_the_rifle() {
    use crate::character::{
        animation::of_lower_body as lower,
        bench,
        ik::{
            feet::{self, Footing, Ground},
            hands::place_hand,
        },
        procedural::{PoseTuning, UpperBody, pose as lay_layers},
        skeleton::Joints,
    };
    use crate::weapon::grip::{REACHED, RIGHT_WEIGHT, in_contact};

    let Some((bodies, clips)) = bench::bodies() else {
        eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
        return;
    };
    let motion = RifleMotion::from_repository();
    let (Some(takes), Some(handling)) = (
        bench::read_glb(&motion.file),
        Handling::from_repository(&motion),
    ) else {
        eprintln!("skipped: the takes are not on disk (git lfs pull)");
        return;
    };
    let grips = Grips::from_repository();
    let tuning = PoseTuning::from_repository();
    let flat = Some(Ground {
        height: 0.0,
        normal: Vec3::Y,
    });
    // The legs: a clip, and how far down to the crouch's it is blended.
    let legs: [(&str, &str, f32); 9] = [
        ("standing", "idle", 0.0),
        ("walking", "walk_f", 0.0),
        ("walking to the side", "walk_l", 0.0),
        ("turning", "turn_l", 0.0),
        ("a third crouched", "idle", 1.0 / 3.0),
        ("two thirds crouched", "idle", 2.0 / 3.0),
        ("crouched", "idle", 1.0),
        ("crouch walking", "crouch_walk_f", 0.0),
        ("jogging", "jog_f", 0.0),
    ];
    let looks: [(f32, f32); 7] = [
        (0.0, 0.0),
        (22.0, 0.0),
        (-22.0, 0.0),
        (0.0, 60.0),
        (0.0, -60.0),
        (22.0, -60.0),
        (-22.0, 45.0),
    ];
    for (name, body) in &bodies {
        for take_name in ["Ready", "Sight", "CrouchSight"] {
            let take = motion.find(take_name).unwrap();
            let info = motion.get(take);
            let clip = takes.clip(&info.name).unwrap();
            let (mut loose, mut solved, mut short) = (0.0_f32, 0.0_f32, 0.0_f32);
            let mut unreached: Option<(String, f32, f32)> = None;
            let mut seen = 0;
            for (what, legs, crouch) in legs {
                let length = clips.clip(legs).duration;
                for step in 0..8 {
                    let seconds = info.duration * step as f32 / 8.0;
                    if !in_contact(&grips, take, Side::Left, seconds) {
                        continue;
                    }
                    let stride = length * step as f32 / 8.0;
                    let mut stood = clips.pose(body, legs, stride);
                    if crouch > 0.0 {
                        let low = clips.pose(body, "crouch_idle", stride);
                        for (joint, low) in stood.joints.iter_mut().zip(&low.joints) {
                            joint.translation = joint.translation.lerp(low.translation, crouch);
                            joint.rotation = joint.rotation.slerp(low.rotation, crouch);
                        }
                    }
                    clips.lay_from(&mut stood, &takes, clip, seconds, |bone| !lower(bone));
                    // The chest held where the take has it.
                    let wanted = motion.chest(take, seconds);
                    for n in 1..=SPINE_JOINTS {
                        let chest = stood.rotation(Bone::Spine(SPINE_JOINTS)).unwrap();
                        let turn = chest_turn(chest, wanted, 1.0 / f32::from(SPINE_JOINTS - n + 1));
                        stood.turn(Bone::Spine(n), turn).unwrap();
                    }
                    for (lean, pitch) in looks {
                        let mut pose = stood.clone();
                        // As the player's body is told to hold itself:
                        // its eyes where the stance has them.
                        let eye = clips.set.still_eye(body.measurements.eye.y, crouch, 0.0);
                        let upper = UpperBody {
                            lean: lean.to_radians(),
                            lean_reach: 0.19 * lean.abs().min(1.0),
                            hips: 1.0,
                            pitch: pitch.to_radians(),
                            crouch,
                            eye: Some(eye),
                            ..default()
                        };
                        let posed = lay_layers(&mut pose, &tuning, &upper, 1.0, Default::default())
                            .unwrap();
                        let mut footing = Footing::default();
                        feet::place(
                            &mut pose,
                            &tuning.feet,
                            body.measurements.ankle_height,
                            posed.animated_feet.unwrap(),
                            [flat; 2],
                            &mut footing,
                            1.0,
                            10.0,
                        )
                        .unwrap();

                        let share = [Share {
                            take,
                            weight: 1.0,
                            time: seconds,
                        }];
                        let in_hand = handling.in_hand(&motion, &share).compute_affine();
                        let rifle = |pose: &bench::Pose| {
                            pose.placed(Bone::Hand(Side::Right)).unwrap() * in_hand
                        };
                        let grip = |pose: &bench::Pose, side| {
                            let wrist = grips.wrist(&motion, take, side, seconds);
                            let (_, turn, at) = (rifle(pose) * wrist.compute_affine())
                                .to_scale_rotation_translation();
                            (at, turn)
                        };
                        let off = |pose: &bench::Pose| {
                            pose.position(Bone::Hand(Side::Left))
                                .unwrap()
                                .distance(grip(pose, Side::Left).0)
                        };
                        loose = loose.max(off(&pose));
                        // The right hand first, then the left on the
                        // rifle where the right has it.
                        let right = grip(&pose, Side::Right);
                        place_hand(&mut pose, Side::Right, right, RIGHT_WEIGHT).unwrap();
                        let left = grip(&pose, Side::Left);
                        let done = place_hand(&mut pose, Side::Left, left, 1.0).unwrap();
                        let now = off(&pose);
                        if now > solved {
                            solved = now;
                            if now > REACHED {
                                unreached = Some((
                                    format!("{what}, lean {lean:+}, look {pitch:+}"),
                                    seconds,
                                    now,
                                ));
                            }
                        }
                        short = short.max(done.short);
                        seen += 1;
                    }
                }
            }
            println!(
                "{name} {take_name}: left wrist off its grip by at most {:.1} mm as the takes \
                 leave it, {:.2} mm with the arm bent to it ({seen} poses){}",
                loose * 1000.0,
                solved * 1000.0,
                match &unreached {
                    Some((what, seconds, off)) => format!(
                        "; NOT REACHED {what} at {seconds:.2} s: {:.1} mm",
                        off * 1000.0
                    ),
                    None => String::new(),
                }
            );
            assert!(
                seen > 0,
                "{name} {take_name}: the left hand is never on the rifle"
            );
            assert!(
                solved < REACHED,
                "{name} {take_name}: the left wrist is {solved} m off, arm {short} m short"
            );
        }
    }
}

/// Handoff 12a, step 3. The camera is no longer moved to keep a sighted
/// rifle on it: a look carries the eye no further than its reach, the
/// head turns at the neck and the arms at the shoulders, and the rifle
/// is where the take's hold leaves it. This reports how far that is off,
/// for the weapons series, which places a sighted rifle from the
/// camera: with the rifle in `Sight` standing and in `CrouchSight` at
/// the full crouch, at 60 degrees up and down and at the full lean each
/// way, on both bodies, the angle between the rifle's sight line and
/// the way the camera looks, and how far the camera is from that line.
/// Run with `--nocapture` for the figures.
#[test]
fn the_sight_line_after_a_look_and_a_lean() {
    use crate::character::{
        animation::of_lower_body as lower,
        bench,
        ik::{
            feet::{self, Footing, Ground},
            hands::place_hand,
        },
        procedural::{Hold, PoseTuning, UpperBody, aim::look, pose as lay_layers},
        skeleton::Joints,
    };
    use crate::weapon::grip::RIGHT_WEIGHT;

    let Some((bodies, clips)) = bench::bodies() else {
        eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
        return;
    };
    let motion = RifleMotion::from_repository();
    let (Some(takes), Some(handling)) = (
        bench::read_glb(&motion.file),
        Handling::from_repository(&motion),
    ) else {
        eprintln!("skipped: the takes are not on disk (git lfs pull)");
        return;
    };
    let grips = Grips::from_repository();
    let tuning = PoseTuning::from_repository();
    let leans = crate::player::Movement::from_repository().lean;
    let flat = Some(Ground {
        height: 0.0,
        normal: Vec3::Y,
    });
    let name = |clip| clips.set.name(clip).to_owned();
    let stances = [
        (
            "standing",
            name(clips.set.idle),
            "Sight",
            0.0,
            leans.standing,
        ),
        (
            "crouched",
            name(clips.set.crouch_idle),
            "CrouchSight",
            1.0,
            leans.crouched,
        ),
    ];
    for (who, body) in &bodies {
        for (what, legs, take_name, crouch, lean) in &stances {
            let take = motion.find(take_name).unwrap();
            let info = motion.get(take);
            let clip = takes.clip(&info.name).unwrap();
            // The body as the game poses it: the legs of the locomotion,
            // the take above, the chest held where the take has it.
            let mut stood = clips.pose(body, legs, 0.5);
            clips.lay_from(&mut stood, &takes, clip, 0.0, |bone| !lower(bone));
            let wanted = motion.chest(take, 0.0);
            for n in 1..=SPINE_JOINTS {
                let chest = stood.rotation(Bone::Spine(SPINE_JOINTS)).unwrap();
                let turn = chest_turn(chest, wanted, 1.0 / f32::from(SPINE_JOINTS - n + 1));
                stood.turn(Bone::Spine(n), turn).unwrap();
            }
            let (eye, sway) = motion.view(take, 0.0).unwrap();
            let hold = Hold {
                held: 1.0,
                sight: Some((eye, 1.0)),
            };
            let steady = clips.set.still_eye(body.measurements.eye.y, *crouch, 0.0);
            for pitch in [0.0_f32, 60.0, -60.0] {
                for side in [0.0_f32, 1.0, -1.0] {
                    let mut pose = stood.clone();
                    let upper = UpperBody {
                        lean: side * lean.angle.to_radians(),
                        lean_reach: side.abs() * lean.head_offset,
                        hips: 1.0,
                        pitch: pitch.to_radians(),
                        crouch: *crouch,
                        eye: Some(steady),
                        ..default()
                    };
                    let posed =
                        lay_layers(&mut pose, &tuning, &upper, hold, Default::default()).unwrap();
                    let mut footing = Footing::default();
                    feet::place(
                        &mut pose,
                        &tuning.feet,
                        body.measurements.ankle_height,
                        posed.animated_feet.unwrap(),
                        [flat; 2],
                        &mut footing,
                        1.0,
                        10.0,
                    )
                    .unwrap();
                    // The hands as the game solves them: the right, then
                    // the left on the rifle where the right has it.
                    let share = [Share {
                        take,
                        weight: 1.0,
                        time: 0.0,
                    }];
                    let in_hand = handling.in_hand(&motion, &share).compute_affine();
                    let rifle = |pose: &bench::Pose| {
                        pose.placed(Bone::Hand(Side::Right)).unwrap() * in_hand
                    };
                    let grip = |pose: &bench::Pose, side| {
                        let wrist = grips.wrist(&motion, take, side, 0.0);
                        let (_, turn, at) =
                            (rifle(pose) * wrist.compute_affine()).to_scale_rotation_translation();
                        (at, turn)
                    };
                    let right = grip(&pose, Side::Right);
                    let held = place_hand(&mut pose, Side::Right, right, RIGHT_WEIGHT).unwrap();
                    let left = grip(&pose, Side::Left);
                    let support = place_hand(&mut pose, Side::Left, left, 1.0).unwrap();

                    // The camera: where the game has the first-person
                    // eye, looking where the player does (the body faces
                    // +Z; the lean's roll of the view is about that
                    // line and does not move it), with the take's sway.
                    let camera =
                        posed.first_person_eye(steady, &tuning.aim.eye, 1.0, footing.ground());
                    let ahead = look(pitch.to_radians(), 0.0)
                        * (Quat::from_rotation_y(PI) * sway * Vec3::NEG_Z);
                    let rifle = rifle(&pose);
                    let (_, turned, _) = rifle.to_scale_rotation_translation();
                    let line = turned * Vec3::NEG_Z;
                    let off = line.angle_between(ahead).to_degrees();
                    let from = camera - rifle.transform_point3(motion.optic);
                    let aside = (from - line * from.dot(line)).length();
                    println!(
                        "{who} {what} {take_name}, look {pitch:+.0}, lean {:+.0}: sight line {off:.2} \
                         deg off the view, camera {:.1} mm from the sight line (the wrists' \
                         limits left the right hand {:.2} deg and the left {:.2} deg off their grips)",
                        side * lean.angle,
                        aside * 1000.0,
                        held.turned_short.to_degrees(),
                        support.turned_short.to_degrees()
                    );
                    assert!(off.is_finite() && aside.is_finite());
                    // Level and upright the layers have moved nothing: on
                    // the male, whom the takes were made on, the sights
                    // are on the view but for what the right hand's
                    // target of stage 12 does (weight 0.3: 0.4 degrees
                    // and 5 mm; without it, 0.00 degrees and 0.1 mm).
                    if *who == "male" && pitch == 0.0 && side == 0.0 {
                        assert!(off < 1.0, "{what}: {off} degrees");
                        assert!(aside < 0.01, "{what}: {aside} m");
                    }
                }
            }
        }
    }
}
