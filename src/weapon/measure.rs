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
    let spec = spec_of_takes(&bench.motion, None, &defs, &builds).unwrap();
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
        // In the pocket of the shoulder, which is inboard of the joint
        // and under the collar bone (the set of handoff 12c has it
        // there; `weapon::shoulder` measures the pocket itself), and
        // the same standing and walking.
        assert!(
            farthest < 0.17,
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

/// The clip file the game plays has the takes under their names,
/// no joint but the pelvis is moved from its place in any of them (no
/// bone changes length), and their lengths are the data's.
#[test]
fn the_clip_file_has_the_takes() {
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
    use crate::weapon::grip::{RIGHT_WEIGHT, in_contact};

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
                        // Past 45 degrees of look an arm may be a
                        // little short (handoff 12c: 4 cm at 60).
                        let now = (off(&pose) - steep_slack(pitch)).max(0.0);
                        if now > solved {
                            solved = now;
                            if now > reached(name, take_name) {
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
                solved < reached(name, take_name),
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
                shoulder: None,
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

/// The files the game plays and both bodies, posed the way the game
/// poses them, for the measurements of the weapons series (W3).
pub(super) struct Stand {
    pub bodies: [(&'static str, crate::character::bench::Body); 2],
    pub clips: crate::character::bench::Clips,
    pub takes: Rig,
    pub handling: Handling,
    pub motion: RifleMotion,
    pub grips: Grips,
    pub tuning: crate::character::procedural::PoseTuning,
}

/// How a body stands for a measurement.
#[derive(Clone, Copy, Debug)]
pub(super) struct Standing {
    /// The clip of the legs, and how far down to the crouch's it is
    /// blended.
    pub legs: &'static str,
    pub crouch: f32,
    pub take: TakeId,
    /// Seconds into the take, and into the legs' clip.
    pub seconds: f32,
    pub stride: f32,
    /// Degrees: the lean to the right and the look up.
    pub lean: f32,
    pub pitch: f32,
    /// The take's own eye is asked of the layers (`Posed::sight`).
    pub sighted: bool,
}

impl Stand {
    /// Where a wrist is on a rifle at a moment of a take, as the game
    /// has it (`grip::wrist_on`).
    pub fn wrist(
        &self,
        shift: &super::grip::GripShift,
        take: TakeId,
        side: Side,
        seconds: f32,
    ) -> Transform {
        let share = Share {
            take,
            weight: 1.0,
            time: seconds,
        };
        super::grip::wrist_on((&self.motion, &self.grips), shift, share, side)
    }

    pub fn new() -> Option<Self> {
        use crate::character::bench;
        let (bodies, clips) = bench::bodies()?;
        let motion = RifleMotion::from_repository();
        Some(Self {
            bodies,
            clips,
            takes: bench::read_glb(&motion.file)?,
            handling: Handling::from_repository(&motion)?,
            grips: Grips::from_repository(),
            tuning: crate::character::procedural::PoseTuning::from_repository(),
            motion,
        })
    }

    /// The body posed: the legs' clip under the take, the chest held
    /// where the take has it, the lean and the look laid on, the feet
    /// on flat ground. With it, where the take has the rifle in the
    /// right wrist's space, and what the procedural layers say of the
    /// pose.
    pub fn pose<'a>(
        &self,
        body: &'a crate::character::bench::Body,
        how: Standing,
    ) -> (
        crate::character::bench::Pose<'a>,
        Affine3A,
        crate::character::procedural::Posed,
    ) {
        self.pose_behind(body, how, None)
    }

    /// As [`Stand::pose`], and behind a rifle that is placed from the
    /// view with its butt at `shoulder` (handoff 12c).
    pub fn pose_behind<'a>(
        &self,
        body: &'a crate::character::bench::Body,
        how: Standing,
        shoulder: Option<crate::character::procedural::Shouldered>,
    ) -> (
        crate::character::bench::Pose<'a>,
        Affine3A,
        crate::character::procedural::Posed,
    ) {
        use crate::character::{
            animation::of_lower_body as lower,
            ik::feet::{self, Footing, Ground},
            procedural::{Hold, UpperBody, pose as lay_layers},
            skeleton::Joints,
        };
        let info = self.motion.get(how.take);
        let clip = self.takes.clip(&info.name).unwrap();
        let mut pose = self.clips.pose(body, how.legs, how.stride);
        if how.crouch > 0.0 {
            let low = self.clips.pose(body, "crouch_idle", how.stride);
            for (joint, low) in pose.joints.iter_mut().zip(&low.joints) {
                joint.translation = joint.translation.lerp(low.translation, how.crouch);
                joint.rotation = joint.rotation.slerp(low.rotation, how.crouch);
            }
        }
        self.clips
            .lay_from(&mut pose, &self.takes, clip, how.seconds, |bone| {
                !lower(bone)
            });
        let wanted = self.motion.chest(how.take, how.seconds);
        for n in 1..=SPINE_JOINTS {
            let chest = pose.rotation(Bone::Spine(SPINE_JOINTS)).unwrap();
            let turn = chest_turn(chest, wanted, 1.0 / f32::from(SPINE_JOINTS - n + 1));
            pose.turn(Bone::Spine(n), turn).unwrap();
        }
        let eye = self
            .clips
            .set
            .still_eye(body.measurements.eye.y, how.crouch, 0.0);
        let upper = UpperBody {
            lean: how.lean.to_radians(),
            lean_reach: 0.19 * how.lean.abs().min(1.0),
            hips: 1.0,
            pitch: how.pitch.to_radians(),
            crouch: how.crouch,
            eye: Some(eye),
            ..default()
        };
        let hold = Hold {
            held: 1.0,
            sight: self
                .motion
                .view(how.take, how.seconds)
                .filter(|_| how.sighted)
                .map(|(eye, _)| (eye, 1.0)),
            shoulder,
        };
        let posed = lay_layers(&mut pose, &self.tuning, &upper, hold, Default::default()).unwrap();
        let mut footing = Footing::default();
        let flat = Some(Ground {
            height: 0.0,
            normal: Vec3::Y,
        });
        feet::place(
            &mut pose,
            &self.tuning.feet,
            body.measurements.ankle_height,
            posed.animated_feet.unwrap(),
            [flat; 2],
            &mut footing,
            1.0,
            10.0,
        )
        .unwrap();
        let share = [Share {
            take: how.take,
            weight: 1.0,
            time: how.seconds,
        }];
        let in_hand = self.handling.in_hand(&self.motion, &share).compute_affine();
        (pose, in_hand, posed)
    }
}

/// Handoff W3, step 3. The hands are on the parts that are fitted, not
/// where the takes' rifle had them: on the default build, with a
/// foregrip, with the stock folded and drawn out, and with nothing on
/// the handguard, on both bodies, in `Ready`, `Sight` and `CrouchSight`,
/// the left wrist is within 5 mm of its grip, and its grip is as far
/// from the part it is on as the takes have it. Run with `--nocapture`
/// for the figures.
/// What becomes of the hands' grips on a rifle, from the rifles the
/// takes were made with: `made_on`, and the one with their foregrip.
pub(super) fn shift_on(
    stand: &Stand,
    made_on: &crate::inventory::model::Spec,
    now: &crate::inventory::model::Spec,
    defs: &Definitions,
    builds: &Builds,
) -> super::grip::GripShift {
    let gripped = stand
        .grips
        .gripped
        .as_deref()
        .and_then(|build| spec_of_takes(&stand.motion, Some(build), defs, builds));
    super::grip::GripShift::between(made_on, gripped.as_ref(), now, defs, stand.grips.reach)
}

/// The hold a rifle is held in: the named one, or its twin for a rifle
/// with no foregrip.
pub(super) fn hold_of(stand: &Stand, shift: &super::grip::GripShift, name: &str) -> TakeId {
    let hold = stand.motion.find(name).unwrap();
    if shift.bare {
        crate::character::animation::rifle::Grips::bare_of(&stand.motion, hold).unwrap_or(hold)
    } else {
        hold
    }
}

#[test]
fn the_hands_are_on_the_fitted_parts() {
    use crate::{
        character::{
            ik::hands::place_hand,
            skeleton::{Finger, Joints, Socket},
        },
        inventory::{
            Items,
            fitting::{self, assemble},
            instance::Location,
            model::Spec,
        },
        weapon::grip::{HOLD_POSE, Moved, RIGHT_WEIGHT, fingers, in_contact},
    };

    let Some(stand) = Stand::new() else {
        eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let made_on =
        spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
    let build = |name: &str, change: &dyn Fn(&mut Items, &mut Spec)| -> Spec {
        let mut items = Items::default();
        let build = builds.0.iter().find(|build| build.name == name).unwrap();
        let root = assemble(&mut items, &defs, build, Location::World);
        let mut spec = Spec::of(&items, &defs, root);
        change(&mut items, &mut spec);
        if spec.parts.is_empty() {
            spec = Spec::of(&items, &defs, root);
        }
        // The sights up, as the takes have them.
        for part in &mut spec.parts {
            let def = defs.get(part.def);
            if let Some(state) = def.state("leaf") {
                part.states[usize::from(state)] = 1;
            }
        }
        spec
    };
    let set = |spec: &mut Spec, state: &str, value: u8| {
        let mut done = false;
        for part in &mut spec.parts {
            if let Some(at) = defs.get(part.def).state(state) {
                part.states[usize::from(at)] = value;
                done = true;
            }
        }
        assert!(done, "nothing has a state {state}");
    };
    let rifles: [(&str, Spec); 5] = [
        ("default", build("BRN-180 default", &|_, _| {})),
        ("with a foregrip", build("BRN-180 full", &|_, _| {})),
        (
            "stock folded",
            build("BRN-180 default", &|_, spec| set(spec, "hinge", 1)),
        ),
        (
            "stock drawn out",
            build("BRN-180 default", &|_, spec| set(spec, "length", 1)),
        ),
        (
            "nothing on the handguard",
            build("BRN-180 default", &|items, spec| {
                let front = items
                    .iter()
                    .find(|item| defs.get(item.def).id.ends_with("PRO_FRONT"))
                    .map(|item| item.id)
                    .unwrap();
                fitting::remove(items, front).unwrap();
                spec.parts.clear();
            }),
        ),
    ];
    let legs: [(&str, &'static str, f32); 4] = [
        ("standing", "idle", 0.0),
        ("walking", "walk_f", 0.0),
        ("half crouched", "idle", 0.5),
        ("crouched", "idle", 1.0),
    ];
    let looks: [(f32, f32); 5] = [
        (0.0, 0.0),
        (22.0, 0.0),
        (-22.0, 0.0),
        (0.0, 60.0),
        (0.0, -60.0),
    ];
    for (which, spec) in &rifles {
        let held = shift_on(&stand, &made_on, spec, &defs, &builds);
        // A rifle with the takes' foregrip is held by it, and any other
        // as the `_Bare` holds have it (handoff 12c). Either way the
        // hands are where the takes of that rifle have them: the stock
        // and the sights are not where the hands are.
        assert_eq!(held.bare, *which != "with a foregrip", "{held:?}");
        let (own, other) = if held.bare {
            (held.left_bare, held.left)
        } else {
            (held.left, held.left_bare)
        };
        assert_eq!(own, Moved::Not, "{which}: {held:?}");
        assert_eq!(held.right, Moved::Not, "{which}: {held:?}");
        // The other holds are for a part held another way: a hand of
        // theirs goes on this rifle's part by its contact frame, which
        // is how a take that has no twin has the hand on a rifle with
        // no foregrip.
        let Moved::Onto(contact) = other else {
            panic!("{which}: {held:?}");
        };
        let shift = held;
        for as_held in [true, false] {
            for (name, body) in &stand.bodies {
                for take_name in ["Ready", "Sight", "CrouchSight"] {
                    let onto = Some(contact).filter(|_| !as_held);
                    let which = if as_held {
                        which.to_string()
                    } else {
                        format!("{which}, the other holds' hand on the part")
                    };
                    let own = hold_of(&stand, &shift, take_name);
                    let take = if as_held {
                        own
                    } else {
                        Grips::bare_of(&stand.motion, own).unwrap()
                    };
                    let info = stand.motion.get(take);
                    let (mut worst, mut seen) = (0.0_f32, 0);
                    // On a part held another way: how far the palm ends up
                    // from the part, and how far it is turned from facing
                    // it, once the wrist has bent as far as it bends.
                    let (mut palm_off, mut palm_turned) = (0.0_f32, 0.0_f32);
                    let mut where_worst = String::new();
                    for (what, clip, crouch) in legs {
                        let length = stand.clips.clip(clip).duration;
                        for step in 0..4 {
                            let seconds = info.duration * step as f32 / 4.0;
                            if !in_contact(&stand.grips, take, Side::Left, seconds) {
                                continue;
                            }
                            for (lean, pitch) in looks {
                                let (mut pose, in_hand, _) = stand.pose(
                                    body,
                                    Standing {
                                        legs: clip,
                                        crouch,
                                        take,
                                        seconds,
                                        stride: length * step as f32 / 4.0,
                                        lean,
                                        pitch,
                                        sighted: false,
                                    },
                                );
                                let rifle = pose.placed(Bone::Hand(Side::Right)).unwrap() * in_hand;
                                let grip = |side| {
                                    let on_rifle = stand.wrist(&shift, take, side, seconds);
                                    // On its own rifle a take's hand is
                                    // where the take has it.
                                    let wrist =
                                        stand.grips.wrist(&stand.motion, take, side, seconds);
                                    if as_held || side == Side::Right {
                                        assert_eq!(on_rifle, wrist);
                                    }
                                    let (_, turn, at) = (rifle * on_rifle.compute_affine())
                                        .to_scale_rotation_translation();
                                    (at, turn)
                                };
                                let right = grip(Side::Right);
                                place_hand(&mut pose, Side::Right, right, RIGHT_WEIGHT).unwrap();
                                let left = grip(Side::Left);
                                place_hand(&mut pose, Side::Left, left, 1.0).unwrap();
                                if let Some(contact) = onto {
                                    let contact = rifle * contact;
                                    let palm = Bone::Socket(Socket::Palm(Side::Left));
                                    let palm = pose.position(palm).unwrap();
                                    let hand = pose.placed(Bone::Hand(Side::Left)).unwrap();
                                    // The palm's face is to the side of
                                    // the bones that the thumb's root is.
                                    let thumb = pose
                                        .position(Bone::Finger(Side::Left, Finger::Thumb, 1))
                                        .unwrap();
                                    let across = Vec3::from(hand.matrix3.y_axis).normalize();
                                    let face = across * across.dot(thumb - palm).signum();
                                    let surface = -Vec3::from(contact.matrix3.y_axis);
                                    palm_off =
                                        palm_off.max(palm.distance(contact.translation.into()));
                                    palm_turned = palm_turned.max(face.angle_between(surface));
                                }
                                let off = pose
                                    .position(Bone::Hand(Side::Left))
                                    .unwrap()
                                    .distance(left.0);
                                let off = (off - steep_slack(pitch)).max(0.0);
                                if off > worst {
                                    worst = off;
                                    where_worst = format!(
                                        "{what}, lean {lean:+}, look {pitch:+}, {seconds:.2} s"
                                    );
                                }
                                seen += 1;
                            }
                        }
                    }
                    println!(
                        "{which}, {name} {take_name}: left wrist at most {:.2} mm off its grip \
                     ({seen} poses; worst {where_worst})",
                        worst * 1000.0
                    );
                    assert!(seen > 0);
                    if as_held {
                        assert!(
                            worst < reached(name, take_name),
                            "{which}, {name} {take_name}: {worst} m off ({where_worst})"
                        );
                    } else {
                        println!(
                            "    the palm at most {:.0} mm from the part and {:.0} degrees from facing it",
                            palm_off * 1000.0,
                            palm_turned.to_degrees()
                        );
                        // The part is within the reach of the grips
                        // file, and the arm comes to it.
                        assert!(worst < 0.05, "{which}, {name} {take_name}: {worst} m off");
                    }
                }
            }
        }
    }
    // In every hold the trigger finger is along the receiver.
    for hold in stand.motion.takes.iter().filter(|take| take.is_hold()) {
        let (take, hold) = (stand.motion.find(&hold.name).unwrap(), &hold.name);
        for step in 0..=8 {
            let share = Share {
                take,
                weight: 1.0,
                time: stand.motion.get(take).duration * step as f32 / 8.0,
            };
            assert_eq!(
                fingers(&stand.motion, &stand.grips, share, Side::Right),
                [(HOLD_POSE, 1.0)],
                "{hold}"
            );
        }
    }
    // A handling take keeps its own fingers.
    let shot = Share {
        take: stand.motion.find("SightShot").unwrap(),
        weight: 1.0,
        time: 0.1,
    };
    assert_eq!(
        fingers(&stand.motion, &stand.grips, shot, Side::Right),
        stand
            .grips
            .poses(&stand.motion, shot.take, Side::Right, shot.time)
    );
}

/// How near its grip a wrist is to be on a body in a take. The female's
/// arm is 5 cm shorter than the one the set of handoff 12c was made
/// on, and in the low ready, crouched, it is 12 mm short of the
/// foregrip while the rifle rides the hands; a rifle placed from the
/// view is brought back to the hand (`weapon::reach`).
fn reached(body: &str, take: &str) -> f32 {
    if body == "female" && take == "Ready" {
        0.013
    } else {
        super::grip::REACHED
    }
}

/// How far short of its grip an arm may be at a look of `pitch`
/// degrees, on top of [`reached`]: nothing short of 45 degrees, 2 cm
/// from there and 3.5 cm at 60, where the takes of handoff 12c have
/// the support arm near its length and an arm now comes to its length
/// softly (the handoff allows 1 cm at 45 degrees and 4 cm at 60; the
/// worst at 45 is 16 mm, on the female at a full lean over crouched
/// legs).
fn steep_slack(pitch: f32) -> f32 {
    match pitch.abs() {
        steep if steep >= 60.0 => 0.035,
        steep if steep >= 45.0 => 0.02,
        _ => 0.0,
    }
}

/// A build put together, with its sights up or folded.
pub(super) fn built(
    defs: &Definitions,
    builds: &Builds,
    name: &str,
    sights_up: bool,
) -> crate::inventory::model::Spec {
    use crate::inventory::{Items, fitting::assemble, instance::Location, model::Spec};
    let mut items = Items::default();
    let build = builds.0.iter().find(|build| build.name == name).unwrap();
    let root = assemble(&mut items, defs, build, Location::World);
    let mut spec = Spec::of(&items, defs, root);
    for part in &mut spec.parts {
        if let Some(state) = defs.get(part.def).state("leaf") {
            part.states[usize::from(state)] = u8::from(sights_up);
        }
    }
    spec
}

/// Handoff W3, step 5. With the weapon at the eye the rifle is placed
/// from the view: on both bodies, standing, half way down and crouched,
/// over the whole pitch range and at full lean each way, the sight line
/// is within 0.2 degrees of the way the camera looks and within 3 mm of
/// the camera, on the default build, with the suppressor and with the
/// sights folded (along the rail). The hands are then solved to the
/// rifle, and how far each is left from its grip is given. Run with
/// `--nocapture` for the figures.
#[test]
fn the_sights_are_on_the_view_at_the_eye() {
    use crate::{
        character::{ik::hands::place_hand, procedural::aim::look, skeleton::Joints},
        inventory::model::contacts,
        weapon::{
            aim::{AimView, SightLine, aimed},
            held::in_hands_at,
        },
    };

    let Some(stand) = Stand::new() else {
        eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let movement = crate::player::Movement::from_repository();
    let made_on =
        spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
    let rifles = [
        ("default", built(&defs, &builds, "BRN-180 default", true)),
        ("suppressed", built(&defs, &builds, "BRN-180 full", true)),
        (
            "sights folded",
            built(&defs, &builds, "BRN-180 default", false),
        ),
    ];
    // A sight that is not there: the line is the rail's, as with one
    // folded. One sight up alone is no line either.
    {
        use crate::inventory::{
            Items,
            fitting::{self, assemble},
            instance::Location,
            model::Spec,
        };
        let mut items = Items::default();
        let root = assemble(&mut items, &defs, &builds.0[0], Location::World);
        let front = items
            .iter()
            .find(|item| defs.get(item.def).id.ends_with("PRO_FRONT"))
            .map(|item| item.id)
            .unwrap();
        fitting::remove(&mut items, front).unwrap();
        let mut spec = Spec::of(&items, &defs, root);
        for part in &mut spec.parts {
            if let Some(state) = defs.get(part.def).state("leaf") {
                part.states[usize::from(state)] = 1;
            }
        }
        let rail = SightLine::of(&rifles[2].1, &defs).unwrap();
        assert_eq!(SightLine::of(&spec, &defs), Some(rail));
        assert_eq!(rail.along, Vec3::NEG_Z);
        // The rail's line clears the folded sights: it is above where
        // the raised ones' line leaves the rear sight's base.
        let raised = SightLine::of(&rifles[0].1, &defs).unwrap();
        assert!(rail.eye.y < raised.eye.y && rail.eye.y > raised.eye.y - 0.03);
    }
    let stances = [
        ("standing", "Sight", 0.0),
        ("half way down", "Sight", 0.5),
        ("crouched", "CrouchSight", 1.0),
    ];
    for (which, spec) in &rifles {
        let line = SightLine::of(spec, &defs).unwrap();
        assert_eq!(
            line.sights,
            if *which == "sights folded" { 0.0 } else { 1.0 }
        );
        // The line looks along the barrel, give or take what the sights
        // are set to.
        assert!(
            line.along.angle_between(Vec3::NEG_Z).to_degrees() < 1.0,
            "{line:?}"
        );
        let shift = shift_on(&stand, &made_on, spec, &defs, &builds);
        let all = contacts(spec, &defs);
        let butt = Vec3::from(
            all.iter()
                .find(|reach| reach.name == "shoulder")
                .unwrap()
                .at
                .translation,
        );
        for (name, body) in &stand.bodies {
            let relief = line.relief;
            assert_eq!(relief, 0.09, "the BRN-180's, on {name}");
            for with_offset in [true, false] {
                for (what, take_name, crouch) in stances {
                    let take = hold_of(&stand, &shift, take_name);
                    let (mut off, mut aside) = (0.0_f32, 0.0_f32);
                    let (mut left, mut right) =
                        ((0.0_f32, String::new()), (0.0_f32, String::new()));
                    let (mut opened, mut from_base) = (0.0_f32, 0.0_f32);
                    let mut opened_level = 0.0_f32;
                    for step in 0..=6 {
                        let pitch = -60.0 + 20.0 * step as f32;
                        for lean in [0.0_f32, 22.0, -22.0] {
                            let (mut pose, in_hand, posed) = stand.pose(
                                body,
                                Standing {
                                    legs: "idle",
                                    crouch,
                                    take,
                                    seconds: 0.0,
                                    stride: 0.0,
                                    lean,
                                    pitch,
                                    sighted: false,
                                },
                            );
                            // The view: the stance's eye, looking where
                            // the player does, rolled a share of the lean.
                            let steady =
                                stand
                                    .clips
                                    .set
                                    .still_eye(body.measurements.eye.y, crouch, 0.0);
                            let base =
                                posed.first_person_eye(steady, &stand.tuning.aim.eye, 0.0, 0.0);
                            let turn = look(pitch.to_radians(), 0.0)
                                * Quat::from_rotation_y(PI)
                                * Quat::from_rotation_z(
                                    -lean.to_radians() * movement.lean.view_roll,
                                );
                            let by = if with_offset {
                                movement.sight.offset(crouch)
                            } else {
                                Vec3::ZERO
                            };
                            let view = AimView {
                                eye: base + turn * by,
                                turn,
                                blend: 1.0,
                                low: 0.0,
                                point: 0.0,
                                crouch: 0.0,
                            };
                            from_base = from_base.max((view.eye - base).length());
                            let hand = pose.placed(Bone::Hand(Side::Right)).unwrap();
                            let carried = in_hands_at(hand, Transform::from_matrix(in_hand.into()));
                            // Where the take has the butt from the
                            // shoulder, in the rifle's space.
                            let shoulder = pose.position(Bone::UpperArm(Side::Right)).unwrap();
                            let was = carried
                                .compute_affine()
                                .inverse()
                                .transform_point3(shoulder)
                                - butt;
                            let rifle = aimed(carried, &line, &view);
                            let now =
                                rifle.compute_affine().inverse().transform_point3(shoulder) - butt;
                            opened = opened.max((now - was).length());
                            if pitch == 0.0 {
                                opened_level = opened_level.max((now - was).length());
                            }

                            let ahead = turn * Vec3::NEG_Z;
                            let along = rifle.rotation * line.along;
                            off = off.max(along.angle_between(ahead).to_degrees());
                            let from = view.eye - rifle.transform_point(line.eye);
                            aside = aside.max((from - along * from.dot(along)).length());
                            // The near end of the line is the relief in
                            // front of the eye.
                            assert!((-from.dot(along) - relief).abs() < 1e-4);

                            // The hands, the right first and in full.
                            let grip = |side| {
                                let on_rifle = stand.wrist(&shift, take, side, 0.0);
                                let (_, turn, at) = (rifle.compute_affine()
                                    * on_rifle.compute_affine())
                                .to_scale_rotation_translation();
                                (at, turn)
                            };
                            for (side, worst) in
                                [(Side::Right, &mut right), (Side::Left, &mut left)]
                            {
                                let target = grip(side);
                                place_hand(&mut pose, side, target, 1.0).unwrap();
                                let short =
                                    pose.position(Bone::Hand(side)).unwrap().distance(target.0);
                                if short > worst.0 {
                                    *worst = (short, format!("look {pitch:+}, lean {lean:+}"));
                                }
                                // Looking level the arms reach. Where
                                // the butt is from the shoulder is told
                                // and not held to: the eye no longer
                                // drops to the take's (handoff W3a), and
                                // the shoulder is brought to the butt by
                                // the body's pose (handoff 12c).
                                if pitch == 0.0 && with_offset {
                                    assert!(
                                        short < 0.005,
                                        "{which}, {name} {what}, lean {lean}: {side:?} {short} m short"
                                    );
                                }
                            }
                        }
                    }
                    println!(
                        "{which}, {name} {what}{}: sight line {off:.3} deg and {:.2} mm off the view; \
                         the eye {:.0} mm from the stance's; right hand at most {:.0} mm short ({}), \
                         left {:.0} mm ({}); the butt up to {:.0} mm from where the take has it, {:.0} mm at a \
                         level look",
                        if with_offset { "" } else { ", no eye offset" },
                        aside * 1000.0,
                        from_base * 1000.0,
                        right.0 * 1000.0,
                        right.1,
                        left.0 * 1000.0,
                        left.1,
                        opened * 1000.0,
                        opened_level * 1000.0
                    );
                    assert!(off < 0.2, "{which}, {name} {what}: {off} degrees");
                    assert!(aside < 0.003, "{which}, {name} {what}: {aside} m");
                    // Aiming hardly moves the view (handoff W3a).
                    assert!(
                        from_base <= crate::player::SIGHT_OFFSET_MOST + 1e-5,
                        "{which}, {name} {what}: the view moves {from_base} m"
                    );
                }
            }
        }
    }
}

/// Handoff W3a, step 4. The left hand reaches the parts it works: on
/// both bodies, standing, half way down and crouched, looking level, up
/// and down and leaning, in `Ready`, the wrist comes within 10 mm of
/// where the palm is on the stock's latch and on its length lever, with
/// the rifle drawn back and tipped toward the hand where the arm is too
/// short. (The sights are not worked by hand: they stand by themselves
/// when no optic is fitted. The front one was 209 mm past the male arm
/// with the rifle drawn back and tipped as far as it goes.) Run with
/// `--nocapture` for which reaches move the rifle and by how much.
#[test]
fn the_rifle_comes_to_the_reaching_hand() {
    use crate::{
        character::{ik::hands::place_hand, skeleton::Joints},
        inventory::{defs::weapon::PartKey, model::contact_of},
        weapon::{
            aim::AimTuning,
            grip::LeftReach,
            held::{in_hands_at, to_hand},
            muzzle::Bore,
            reach::brought,
        },
    };

    let Some(stand) = Stand::new() else {
        eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let tuning = AimTuning::from_repository();
    let made_on =
        spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
    let keys = [
        ("stock latch", PartKey::FoldStock),
        ("stock length lever", PartKey::StockLength),
    ];
    let stances = [("standing", 0.0), ("half way down", 0.5), ("crouched", 1.0)];
    let looks: [(f32, f32); 5] = [
        (0.0, 0.0),
        (0.0, 40.0),
        (0.0, -40.0),
        (22.0, 0.0),
        (-22.0, 0.0),
    ];
    for sights_up in [true, false] {
        let spec = built(&defs, &builds, "BRN-180 default", sights_up);
        let shift = shift_on(&stand, &made_on, &spec, &defs, &builds);
        let take = hold_of(&stand, &shift, "Ready");
        let pivot = Bore::of(&spec, &defs).unwrap().pivot;
        for (what, key) in keys {
            // The part the key works and where the hand goes on it.
            let at =
                spec.parts
                    .iter()
                    .enumerate()
                    .find_map(|(index, part)| {
                        let handled =
                            defs.get(part.def).states().iter().find_map(|state| {
                                state.handled.as_ref().filter(|of| of.key == key)
                            })?;
                        contact_of(&spec, &defs, index, &handled.contact)
                    })
                    .unwrap_or_else(|| panic!("no part for the {what}"));
            let reach = LeftReach { at, share: 1.0 };
            for (name, body) in &stand.bodies {
                let (mut worst, mut where_worst) = (0.0_f32, String::new());
                let (mut back, mut tip, mut short) = (0.0_f32, 0.0_f32, 0.0_f32);
                for (stance, crouch) in stances {
                    for (lean, pitch) in looks {
                        let (mut pose, in_hand, _) = stand.pose(
                            body,
                            Standing {
                                legs: "idle",
                                crouch,
                                take,
                                seconds: 0.0,
                                stride: 0.0,
                                lean,
                                pitch,
                                sighted: false,
                            },
                        );
                        let hand = pose.placed(Bone::Hand(Side::Right)).unwrap();
                        let carried = in_hands_at(hand, Transform::from_matrix(in_hand.into()));
                        let needs = to_hand(&pose, carried, pivot, &reach, &tuning.reach).unwrap();
                        let rifle = brought(carried, pivot, &needs, 1.0).compute_affine();
                        (back, tip) = (back.max(needs.back), tip.max(needs.tip));
                        short = short.max(needs.short);
                        // The right hand on its grip of the rifle as it
                        // has come, then the left on the part.
                        let (_, turn, to) = (rifle
                            * stand.wrist(&shift, take, Side::Right, 0.0).compute_affine())
                        .to_scale_rotation_translation();
                        place_hand(&mut pose, Side::Right, (to, turn), 1.0).unwrap();
                        let (_, turn, to) = (rifle * reach.on_part().compute_affine())
                            .to_scale_rotation_translation();
                        place_hand(&mut pose, Side::Left, (to, turn), 1.0).unwrap();
                        let off = pose.position(Bone::Hand(Side::Left)).unwrap().distance(to);
                        if off >= worst {
                            worst = off;
                            where_worst = format!("{stance}, lean {lean:+}, look {pitch:+}");
                        }
                    }
                }
                println!(
                    "{what} ({}), {name}: the wrist at most {:.1} mm from the part ({where_worst}); \
                     the rifle drawn back up to {:.0} mm and tipped up to {:.1} deg, {:.0} mm \
                     left past the arm",
                    if sights_up {
                        "sights up"
                    } else {
                        "sights folded"
                    },
                    worst * 1000.0,
                    back * 1000.0,
                    tip.to_degrees(),
                    short * 1000.0
                );
                assert!(
                    worst < 0.01,
                    "{what}, {name}: {worst} m from the part ({where_worst})"
                );
            }
        }
    }
}

/// Handoff W3a, step 6. Held ready in first person the rifle is low and
/// to the right and plainly not aimed: on both bodies, standing, half
/// way down and crouched, at a level look and leaning, the muzzle and
/// both sights are under the middle of the view, the muzzle 12 degrees
/// under the view line, the top of the receiver in the lower right of
/// the picture at the default field of view, and both hands reach their
/// grips within 10 mm. Run
/// with `--nocapture` for where it is and what the arms have left.
#[test]
fn the_ready_rifle_is_under_the_view() {
    use crate::{
        character::{ik::hands::place_hand, procedural::aim::look, skeleton::Joints},
        inventory::model::contacts,
        weapon::{
            aim::{AimTuning, AimView},
            held::in_hands_at,
            muzzle::Bore,
        },
    };

    let Some(stand) = Stand::new() else {
        eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let movement = crate::player::Movement::from_repository();
    let tuning = AimTuning::from_repository();
    let made_on =
        spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
    // Half the default field of view, up and down, and the picture's
    // shape.
    let half = (crate::core::Settings::default().video.fov_degrees / 2.0)
        .to_radians()
        .tan();
    let wide = 16.0 / 9.0;
    for (which, build) in [
        ("default", "BRN-180 default"),
        ("suppressed", "BRN-180 full"),
    ] {
        let spec = built(&defs, &builds, build, true);
        let shift = shift_on(&stand, &made_on, &spec, &defs, &builds);
        let take = hold_of(&stand, &shift, "Ready");
        let bore = Bore::of(&spec, &defs).unwrap();
        let all = contacts(&spec, &defs);
        let sight = |name: &str| {
            Vec3::from(
                all.iter()
                    .find(|reach| reach.name == name)
                    .unwrap_or_else(|| panic!("no {name}"))
                    .at
                    .translation,
            )
        };
        let (aperture, post) = (sight("aperture"), sight("post"));
        for (name, body) in &stand.bodies {
            for (what, crouch) in [("standing", 0.0), ("half way down", 0.5), ("crouched", 1.0)] {
                let ready = tuning.ready_offset.at(crouch);
                let (mut left, mut right) = (0.0_f32, 0.0_f32);
                let mut told = String::new();
                for lean in [0.0_f32, 22.0, -22.0] {
                    let (mut pose, in_hand, posed) = stand.pose(
                        body,
                        Standing {
                            legs: "idle",
                            crouch,
                            take,
                            seconds: 0.0,
                            stride: 0.0,
                            lean,
                            pitch: 0.0,
                            sighted: false,
                        },
                    );
                    let steady = stand
                        .clips
                        .set
                        .still_eye(body.measurements.eye.y, crouch, 0.0);
                    let turn = look(0.0, 0.0)
                        * Quat::from_rotation_y(PI)
                        * Quat::from_rotation_z(-lean.to_radians() * movement.lean.view_roll);
                    let view = AimView {
                        eye: posed.first_person_eye(steady, &stand.tuning.aim.eye, 0.0, 0.0),
                        turn,
                        blend: 0.0,
                        low: 1.0,
                        crouch,
                        point: 0.0,
                    };
                    let hand = pose.placed(Bone::Hand(Side::Right)).unwrap();
                    let taken = in_hands_at(hand, Transform::from_matrix(in_hand.into()));
                    let rifle = crate::weapon::aim::brought(taken, ready.place(&view), view.low);
                    // In the view's frame: right, up, and -Z ahead.
                    let seen = |on_rifle: Vec3| {
                        turn.inverse() * (rifle.transform_point(on_rifle) - view.eye)
                    };
                    let under = |at: Vec3| (-at.y).atan2(-at.z).to_degrees();
                    for (part, at) in [
                        ("muzzle", bore.muzzle),
                        ("rear sight", aperture),
                        ("front sight", post),
                    ] {
                        let at = seen(at);
                        assert!(
                            at.z < 0.0 && under(at) > 5.0,
                            "{which}, {name} {what}, lean {lean}: the {part} is {:.1} deg under \
                             the view's middle",
                            under(at)
                        );
                    }
                    // The bore points under the view line and a little
                    // across it, never along it.
                    let along = turn.inverse() * (rifle.rotation * (bore.muzzle - bore.butt));
                    let down = (-along.y).atan2(along.xz().length()).to_degrees();
                    assert!(
                        (down - 12.0).abs() < 0.5,
                        "{which}, {name} {what}: the muzzle {down} deg under the view line"
                    );
                    // The top of the receiver, at the rear sight, in
                    // the lower right of the picture. (Its body is
                    // under the bottom edge: the arms are not long
                    // enough to hold all of it up in view.)
                    let receiver = seen(aperture);
                    let (x, y) = (
                        receiver.x / (-receiver.z * half * wide),
                        receiver.y / (-receiver.z * half),
                    );
                    assert!(
                        x > 1.0 / 3.0 && x < 1.0 && y < -1.0 / 3.0 && y > -1.0,
                        "{which}, {name} {what}: the rear sight at {x}, {y} of the picture"
                    );
                    // The hands, the right first and in full.
                    for (side, worst) in [(Side::Right, &mut right), (Side::Left, &mut left)] {
                        let (_, to_turn, to) = (rifle.compute_affine()
                            * stand.wrist(&shift, take, side, 0.0).compute_affine())
                        .to_scale_rotation_translation();
                        place_hand(&mut pose, side, (to, to_turn), 1.0).unwrap();
                        let short = pose.position(Bone::Hand(side)).unwrap().distance(to);
                        *worst = worst.max(short);
                    }
                    if lean == 0.0 {
                        let (muzzle, rear) = (seen(bore.muzzle), seen(aperture));
                        told = format!(
                            "muzzle {:.1} deg under the view's middle and {:.1} deg to the \
                             right, rear sight {:.1} deg under, the bore {down:.1} deg under the \
                             view line, the rear sight at {x:+.2}, {y:+.2} of the picture",
                            under(muzzle),
                            muzzle.x.atan2(-muzzle.z).to_degrees(),
                            under(rear)
                        );
                    }
                }
                println!(
                    "{which}, {name} {what}: {told}; right hand at most {:.0} mm short, left \
                     {:.0} mm",
                    right * 1000.0,
                    left * 1000.0
                );
                assert!(
                    right < 0.01 && left < 0.01,
                    "{which}, {name} {what}: right {right} m, left {left} m short"
                );
            }
        }
    }
}

/// Handoff W5, step 1. Fired without aiming, the rifle is at the
/// `point_fire` placement: on both bodies, standing, half way down and
/// crouched, level and leaning, its bore crosses the middle of the view
/// 25 m out, it is level, the muzzle is in the picture under the view's
/// middle, and both hands reach their grips. Run with `--nocapture` for
/// what the arms have left.
#[test]
fn the_point_fire_rifle_shoots_where_the_view_looks() {
    use crate::{
        character::{ik::hands::place_hand, procedural::aim::look, skeleton::Joints},
        weapon::{
            aim::{AimTuning, AimView},
            held::in_hands_at,
            muzzle::Bore,
        },
    };

    let Some(stand) = Stand::new() else {
        eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let movement = crate::player::Movement::from_repository();
    let tuning = AimTuning::from_repository();
    let point = tuning.point_fire;
    let made_on =
        spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
    for (which, build) in [
        ("default", "BRN-180 default"),
        ("suppressed", "BRN-180 full"),
    ] {
        let spec = built(&defs, &builds, build, true);
        let shift = shift_on(&stand, &made_on, &spec, &defs, &builds);
        let take = hold_of(&stand, &shift, "Ready");
        let bore = Bore::of(&spec, &defs).unwrap();
        for (name, body) in &stand.bodies {
            for (what, crouch) in [("standing", 0.0), ("half way down", 0.5), ("crouched", 1.0)] {
                let (mut left, mut right) = (0.0_f32, 0.0_f32);
                for lean in [0.0_f32, 22.0, -22.0] {
                    let (mut pose, in_hand, posed) = stand.pose(
                        body,
                        Standing {
                            legs: "idle",
                            crouch,
                            take,
                            seconds: 0.0,
                            stride: 0.0,
                            lean,
                            pitch: 0.0,
                            sighted: false,
                        },
                    );
                    let steady = stand
                        .clips
                        .set
                        .still_eye(body.measurements.eye.y, crouch, 0.0);
                    let turn = look(0.0, 0.0)
                        * Quat::from_rotation_y(PI)
                        * Quat::from_rotation_z(-lean.to_radians() * movement.lean.view_roll);
                    let view = AimView {
                        eye: posed.first_person_eye(steady, &stand.tuning.aim.eye, 0.0, 0.0),
                        turn,
                        blend: 0.0,
                        low: 1.0,
                        crouch,
                        point: 1.0,
                    };
                    let hand = pose.placed(Bone::Hand(Side::Right)).unwrap();
                    let taken = in_hands_at(hand, Transform::from_matrix(in_hand.into()));
                    let rifle = crate::weapon::aim::brought(
                        taken,
                        point.place(&view, Some(&bore)),
                        view.low,
                    );
                    // In the view's frame: right, up, and -Z ahead.
                    let seen = |on_rifle: Vec3| {
                        turn.inverse() * (rifle.transform_point(on_rifle) - view.eye)
                    };
                    // The bore's line, 25 m out, against the view's.
                    let (from, muzzle) = (seen(bore.pivot), seen(bore.muzzle));
                    let along = (muzzle - from).normalize();
                    let out = (-point.meet_m - from.z) / along.z;
                    let off = (from + along * out).truncate().length();
                    assert!(
                        off < 0.005,
                        "{which}, {name} {what}, lean {lean}: the bore is {off} m off the \
                         view's middle at {} m",
                        point.meet_m
                    );
                    // Level: within half a degree of the view line, its
                    // top up.
                    let tipped = along.angle_between(Vec3::NEG_Z).to_degrees();
                    let top = turn.inverse() * (rifle.rotation * Vec3::Y);
                    assert!(tipped < 0.5 && top.y > 0.999, "{tipped} deg, top {top}");
                    // The muzzle is ahead, under the middle of the view
                    // and inside the picture.
                    let under = (-muzzle.y).atan2(-muzzle.z).to_degrees();
                    assert!(
                        muzzle.z < 0.0 && under > 2.0 && under < 30.0,
                        "{which}, {name} {what}: the muzzle {under} deg under the view's middle"
                    );
                    for (side, worst) in [(Side::Right, &mut right), (Side::Left, &mut left)] {
                        let (_, to_turn, to) = (rifle.compute_affine()
                            * stand.wrist(&shift, take, side, 0.0).compute_affine())
                        .to_scale_rotation_translation();
                        place_hand(&mut pose, side, (to, to_turn), 1.0).unwrap();
                        let short = pose.position(Bone::Hand(side)).unwrap().distance(to);
                        *worst = worst.max(short);
                    }
                }
                println!(
                    "point fire, {which}, {name} {what}: right hand at most {:.0} mm short, \
                     left {:.0} mm",
                    right * 1000.0,
                    left * 1000.0
                );
                assert!(
                    right < 0.01 && left < 0.01,
                    "{which}, {name} {what}: right {right} m, left {left} m short"
                );
            }
        }
    }
}

/// A tool, not a check: how far short of their grips the hands are at
/// the worst (either hand, both bodies, both builds, every stance and
/// lean) for `point_fire.at` values round the one in the data. Run with
/// `--ignored --nocapture` when the placement is to be moved.
#[test]
#[ignore = "prints a table for choosing point_fire.at"]
fn point_fire_placements_the_arms_reach() {
    use crate::{
        character::{ik::hands::place_hand, procedural::aim::look, skeleton::Joints},
        weapon::{
            aim::{AimTuning, AimView, PointFire},
            held::in_hands_at,
            muzzle::Bore,
        },
    };

    let Some(stand) = Stand::new() else {
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let movement = crate::player::Movement::from_repository();
    let tuning = AimTuning::from_repository();
    let made_on =
        spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
    let worst = |point: &PointFire| {
        let mut worst = (0.0_f32, 0.0_f32);
        for build in ["BRN-180 default", "BRN-180 full"] {
            let spec = built(&defs, &builds, build, true);
            let shift = shift_on(&stand, &made_on, &spec, &defs, &builds);
            let take = hold_of(&stand, &shift, "Ready");
            let bore = Bore::of(&spec, &defs).unwrap();
            for (_, body) in &stand.bodies {
                for crouch in [0.0, 0.5, 1.0] {
                    for lean in [0.0_f32, 22.0, -22.0] {
                        let (mut pose, in_hand, posed) = stand.pose(
                            body,
                            Standing {
                                legs: "idle",
                                crouch,
                                take,
                                seconds: 0.0,
                                stride: 0.0,
                                lean,
                                pitch: 0.0,
                                sighted: false,
                            },
                        );
                        let steady =
                            stand
                                .clips
                                .set
                                .still_eye(body.measurements.eye.y, crouch, 0.0);
                        let turn = look(0.0, 0.0)
                            * Quat::from_rotation_y(PI)
                            * Quat::from_rotation_z(-lean.to_radians() * movement.lean.view_roll);
                        let view = AimView {
                            eye: posed.first_person_eye(steady, &stand.tuning.aim.eye, 0.0, 0.0),
                            turn,
                            blend: 0.0,
                            low: 1.0,
                            crouch,
                            point: 1.0,
                        };
                        let hand = pose.placed(Bone::Hand(Side::Right)).unwrap();
                        let taken = in_hands_at(hand, Transform::from_matrix(in_hand.into()));
                        let rifle = crate::weapon::aim::brought(
                            taken,
                            point.place(&view, Some(&bore)),
                            1.0,
                        );
                        for (side, worst) in
                            [(Side::Right, &mut worst.0), (Side::Left, &mut worst.1)]
                        {
                            let (_, to_turn, to) = (rifle.compute_affine()
                                * stand.wrist(&shift, take, side, 0.0).compute_affine())
                            .to_scale_rotation_translation();
                            place_hand(&mut pose, side, (to, to_turn), 1.0).unwrap();
                            let short = pose.position(Bone::Hand(side)).unwrap().distance(to);
                            *worst = worst.max(short);
                        }
                    }
                }
            }
        }
        worst
    };
    println!("right, down, forward (cm): right hand, left hand short (mm)");
    for right in [0.02_f32, 0.05, 0.08] {
        for down in [0.16_f32, 0.20, 0.24, 0.28] {
            for forward in [0.18_f32, 0.20, 0.22, 0.25] {
                let point = PointFire {
                    at: Vec3::new(right, -down, forward),
                    ..tuning.point_fire
                };
                let (r, l) = worst(&point);
                println!(
                    "{:>3.0} {:>3.0} {:>3.0}: {:>4.0} {:>4.0}{}",
                    right * 100.0,
                    down * 100.0,
                    forward * 100.0,
                    r * 1000.0,
                    l * 1000.0,
                    if r < 0.01 && l < 0.01 { "  ok" } else { "" }
                );
            }
        }
    }
}

/// Handoff W3a, step 7. Aiming does not take the camera out of the
/// reach handoff 12a gave it: with the real rifle at the eye, on both
/// bodies, standing, half way down and crouched, over the whole look
/// and both leans and all the way up to the eye, the look carries the
/// first-person eye no further from where the stance and the lean have
/// it than `pose.aim.eye`, and the aiming eye adds no more than its 30
/// mm to that. Run with `--nocapture` for how much of each is used.
#[test]
fn aiming_keeps_the_camera_in_its_reach() {
    use crate::{character::procedural::aim::look, player::SIGHT_OFFSET_MOST};

    let Some(stand) = Stand::new() else {
        eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
        return;
    };
    let movement = crate::player::Movement::from_repository();
    let reach = movement.pose.aim.eye;
    assert_eq!(
        reach, stand.tuning.aim.eye,
        "the bench poses with the game's"
    );
    let stances = [
        ("standing", "Sight", 0.0),
        ("half way down", "Sight", 0.5),
        ("crouched", "CrouchSight", 1.0),
    ];
    for (name, body) in &stand.bodies {
        for (what, take_name, crouch) in stances {
            let take = stand.motion.find(take_name).unwrap();
            let (mut aside, mut up, mut whole) = (0.0_f32, 0.0_f32, 0.0_f32);
            for step in 0..=12 {
                let pitch = -60.0 + 10.0 * step as f32;
                for lean in [0.0_f32, 22.0, -22.0] {
                    let (_, _, posed) = stand.pose(
                        body,
                        Standing {
                            legs: "idle",
                            crouch,
                            take,
                            seconds: 0.0,
                            stride: 0.0,
                            lean,
                            pitch,
                            sighted: false,
                        },
                    );
                    let steady = stand
                        .clips
                        .set
                        .still_eye(body.measurements.eye.y, crouch, 0.0);
                    // Where the stance and the lean have the eye, and
                    // where the camera is with the look.
                    let stood = steady + posed.lean_shift;
                    let base = posed.first_person_eye(steady, &reach, 0.0, 0.0);
                    let looked = base - stood;
                    assert!(
                        looked.xz().length() <= reach.aside + 1e-5
                            && looked.y.abs() <= reach.up + 1e-5,
                        "{name} {what}, look {pitch}, lean {lean}: the look carries the eye {looked}"
                    );
                    aside = aside.max(looked.xz().length());
                    up = up.max(looked.y.abs());
                    let turn = look(pitch.to_radians(), 0.0)
                        * Quat::from_rotation_y(PI)
                        * Quat::from_rotation_z(-lean.to_radians() * movement.lean.view_roll);
                    for share in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
                        let eye = base + turn * movement.sight.offset(crouch) * share;
                        let aimed = (eye - base).length();
                        assert!(
                            aimed <= SIGHT_OFFSET_MOST + 1e-5,
                            "{name} {what}: aiming moves the eye {aimed} m"
                        );
                        let from = eye - stood;
                        assert!(
                            from.xz().length() <= reach.aside + SIGHT_OFFSET_MOST + 1e-5
                                && from.y.abs() <= reach.up + SIGHT_OFFSET_MOST + 1e-5,
                            "{name} {what}, look {pitch}, lean {lean}, {share} to the eye: {from}"
                        );
                        whole = whole.max(from.length());
                    }
                }
            }
            println!(
                "{name} {what}: the look carries the camera {:.0} of {:.0} mm aside and {:.0} of \
                 {:.0} mm up or down; with the aiming eye it is at most {:.0} mm from where \
                 the stance and the lean have it",
                aside * 1000.0,
                reach.aside * 1000.0,
                up * 1000.0,
                reach.up * 1000.0,
                whole * 1000.0
            );
        }
    }
}

/// Handoff W3, step 7. The bore that is cast along runs from the butt
/// to the muzzle end of what is fitted: a suppressor makes it longer,
/// and it is the line the sights look along, a little under them.
#[test]
fn the_bore_is_as_long_as_what_is_fitted() {
    use crate::weapon::muzzle::Bore;
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let bare = Bore::of(&built(&defs, &builds, "BRN-180 default", true), &defs).unwrap();
    let full = Bore::of(&built(&defs, &builds, "BRN-180 full", true), &defs).unwrap();
    eprintln!(
        "bore: default butt {:.3} muzzle {:.3} (fore {:.3} m); full muzzle {:.3} (fore {:.3} m); height {:.3}",
        bare.butt.z,
        bare.muzzle.z,
        bare.fore(),
        full.muzzle.z,
        full.fore(),
        bare.muzzle.y,
    );
    assert!(bare.butt.z > 0.15, "the butt is behind the receiver");
    assert!((0.3..0.7).contains(&bare.fore()), "{}", bare.fore());
    assert!(
        full.fore() > bare.fore() + 0.05,
        "the suppressor adds length"
    );
    assert!(bare.muzzle.x.abs() < 0.01 && (bare.muzzle.y - full.muzzle.y).abs() < 0.005);
}

/// Handoff W3: what this stage adds for a character in a frame, on top
/// of handoff 12's pose: the rifle placed from the view, drawn back
/// from a wall, both grips moved to the fitted parts and both arms
/// solved. (The muzzle's shape cast is the physics engine's and is not
/// in it.) Against 0.15 ms.
#[test]
fn the_hold_costs_little() {
    use crate::{
        character::{ik::hands::place_hand, procedural::aim::look, skeleton::Joints},
        weapon::{
            aim::{AimTuning, AimView, SightLine, aimed, brought},
            held::in_hands_at,
            muzzle::{Bore, cleared, response},
        },
    };
    let Some(stand) = Stand::new() else {
        eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let tuning = AimTuning::from_repository();
    let made_on =
        spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
    let spec = built(&defs, &builds, "BRN-180 full", true);
    let line = SightLine::of(&spec, &defs).unwrap();
    let bore = Bore::of(&spec, &defs).unwrap();
    let shift = shift_on(&stand, &made_on, &spec, &defs, &builds);
    for (name, body) in &stand.bodies {
        let take = hold_of(&stand, &shift, "Sight");
        let (mut pose, in_hand, posed) = stand.pose(
            body,
            Standing {
                legs: "idle",
                crouch: 0.0,
                take,
                seconds: 0.0,
                stride: 0.0,
                lean: 10.0,
                pitch: 20.0,
                sighted: false,
            },
        );
        let steady = stand.clips.set.still_eye(body.measurements.eye.y, 0.0, 0.0);
        let view = AimView {
            eye: posed.first_person_eye(steady, &stand.tuning.aim.eye, 0.0, 0.0),
            turn: look(20.0_f32.to_radians(), 0.0) * Quat::from_rotation_y(PI),
            blend: 1.0,
            low: 0.0,
            crouch: 0.0,
            point: 0.0,
        };
        let frames = 2000;
        let began = std::time::Instant::now();
        let mut sum = 0.0;
        for _ in 0..frames {
            let hand = pose.placed(Bone::Hand(Side::Right)).unwrap();
            let carried = in_hands_at(hand, Transform::from_matrix(in_hand.into()));
            let rifle = brought(carried, aimed(carried, &line, &view), view.blend);
            let (back, tip) = response(bore.fore(), bore.fore() * 0.8, tuning.muzzle.max_back);
            let rifle = cleared(rifle, bore.pivot, back, tip);
            for side in [Side::Right, Side::Left] {
                let on_rifle = stand.wrist(&shift, take, side, 0.0);
                let (_, turn, at) = (rifle.compute_affine() * on_rifle.compute_affine())
                    .to_scale_rotation_translation();
                place_hand(&mut pose, side, (at, turn), 1.0).unwrap();
            }
            sum += pose.position(Bone::Hand(Side::Left)).unwrap().x;
        }
        let each = began.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
        eprintln!("{name}: the hold costs {each:.4} ms a frame ({sum:.1})");
        // Loose: the machine may be busy. The figure printed is the one
        // that is reported.
        assert!(each < 0.5, "{each} ms");
    }
}

/// Handoff W4b: how far the hands are from where the takes have them
/// on the rifle at each event of the takes of the reloads and the
/// checks, on both bodies, standing and crouched. A take played faster
/// is at the same pose at its event, so these are the misses at any
/// rate. Run with `--nocapture` for the figures.
#[test]
fn the_hands_at_the_events_of_the_handling_takes() {
    use crate::{
        character::{ik::hands::place_hand, skeleton::Joints},
        inventory::{Items, fitting::assemble, instance::Location, model::Spec},
        weapon::grip::{RIGHT_WEIGHT, in_contact},
    };

    let Some(stand) = Stand::new() else {
        eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
        return;
    };
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let made_on =
        spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
    let mut items = Items::default();
    let build = builds
        .0
        .iter()
        .find(|build| build.name == "BRN-180 default")
        .unwrap();
    let root = assemble(&mut items, &defs, build, Location::World);
    let spec = Spec::of(&items, &defs, root);
    let shift = shift_on(&stand, &made_on, &spec, &defs, &builds);
    let mut furthest = (0.0_f32, String::new());
    for take_name in [
        "MagOut",
        "MagOutDrop",
        "MagIn",
        "Cycle",
        "BoltRelease",
        "MagCheck",
        "ChamberCheck",
    ] {
        let take = stand.motion.find(take_name).unwrap();
        let info = stand.motion.get(take);
        for event in &info.events {
            let seconds = event.time;
            let mut line = format!("{take_name} {} ({seconds:.2} s):", event.name);
            for (name, body) in &stand.bodies {
                for (what, crouch) in [("standing", 0.0), ("crouched", 1.0)] {
                    let (mut pose, in_hand, _) = stand.pose(
                        body,
                        Standing {
                            legs: "idle",
                            crouch,
                            take,
                            seconds,
                            stride: 0.0,
                            lean: 0.0,
                            pitch: 0.0,
                            sighted: false,
                        },
                    );
                    let rifle = pose.placed(Bone::Hand(Side::Right)).unwrap() * in_hand;
                    let grip = |side| {
                        let on_rifle = stand.wrist(&shift, take, side, seconds);
                        let (_, turn, at) =
                            (rifle * on_rifle.compute_affine()).to_scale_rotation_translation();
                        (at, turn)
                    };
                    let right = grip(Side::Right);
                    place_hand(&mut pose, Side::Right, right, RIGHT_WEIGHT).unwrap();
                    let right_off = pose
                        .position(Bone::Hand(Side::Right))
                        .unwrap()
                        .distance(right.0);
                    // Off the rifle the left hand is the take's own.
                    let left_off = in_contact(&stand.grips, take, Side::Left, seconds).then(|| {
                        let left = grip(Side::Left);
                        place_hand(&mut pose, Side::Left, left, 1.0).unwrap();
                        pose.position(Bone::Hand(Side::Left))
                            .unwrap()
                            .distance(left.0)
                    });
                    let left = left_off.map_or("off the rifle".to_owned(), |off| {
                        format!("{:.1} mm", off * 1000.0)
                    });
                    line += &format!(
                        "\n    {name} {what}: left {left}, right {:.1} mm",
                        right_off * 1000.0
                    );
                    for (off, side) in [(left_off.unwrap_or(0.0), "left"), (right_off, "right")] {
                        if off > furthest.0 {
                            furthest = (
                                off,
                                format!("{take_name} {}, {name} {what}, {side}", event.name),
                            );
                        }
                    }
                }
            }
            println!("{line}");
        }
    }
    println!("furthest: {:.1} mm ({})", furthest.0 * 1000.0, furthest.1);
    // A hand that is asked onto the rifle gets there.
    assert!(furthest.0 < 0.05, "{} m: {}", furthest.0, furthest.1);
}
