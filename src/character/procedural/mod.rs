/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Procedural layers over the clips (handoff 12): the lean, the spine and
//! head following where the character looks, and breathing. Parameters
//! in, joints out: whoever owns a character writes its [`UpperBody`], and
//! nothing here knows about input or the player.
//!
//! The layers run in [`AnimationStages::Procedural`], after the clips are
//! on the joints and the chest of a rifle take is held
//! (`animation::rifle`), and before the hands and feet are solved
//! (`character::ik`). They are laid over whatever is playing, a rifle
//! take included, and turn joints about themselves in the character's
//! own space, so each adds to what the one before it left.
//!
//! [`Posed`] tells what was done: where the eyes were as the clips left
//! them, how far the lean moved them and how far the look carried them,
//! which is how the first-person camera follows a lean in full and a
//! look only as far as its reach (`pose.aim.eye`), without taking the
//! clips' own motion.
//!
//! The first-person eye is the authority (handoff 12a): after the lean
//! and the look, the body is posed under it ([`steady`]), so that the
//! posed head is where the view is from and not the other way about.
//!
//! How each layer is shared out over the joints is in
//! `assets/data/movement.ron` (`pose`), read by whoever owns the player
//! and given here as [`PoseTuning`].
//!
//! [`AnimationStages::Procedural`]: super::animation::AnimationStages::Procedural

pub mod aim;
pub mod breathing;
pub mod lean;
pub mod steady;

use bevy::prelude::*;
use serde::Deserialize;

pub use aim::{AimPose, EyeReach};
pub use breathing::{Breath, BreathPose};
pub use lean::LeanPose;

use super::{
    animation::{AnimationRig, rifle::RifleLayer},
    ik::{FootTuning, shoulder::ShoulderTarget},
    skeleton::{BodyJoints, Bone, CharacterSkeleton, Joints, Side},
};

/// How the layers are shared out over the joints.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseTuning {
    pub lean: LeanPose,
    pub aim: AimPose,
    pub breathing: BreathPose,
    pub feet: FootTuning,
}

impl PoseTuning {
    pub fn check(&self) -> Result<(), String> {
        self.lean.check()?;
        self.aim.check()?;
        self.breathing.check()?;
        self.feet.check()
    }
}

/// Which layers are laid on a character; all of them unless a debug view
/// switches one off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layers {
    pub lean: bool,
    pub aim: bool,
    pub breathing: bool,
    /// The solvers of `character::ik`: the feet on the ground and the
    /// hands on their targets.
    pub feet: bool,
    pub hands: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            lean: true,
            aim: true,
            breathing: true,
            feet: true,
            hands: true,
        }
    }
}

/// What a character's upper body is to do, by its owner.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
#[require(Posed)]
pub struct UpperBody {
    /// The roll of the lean, radians: above zero to the character's
    /// right.
    pub lean: f32,
    /// How far that lean is to carry the eyes to the side, metres.
    pub lean_reach: f32,
    /// How much of the hips' part of a lean is made, 0 to 1: all of it
    /// on its feet, none lying down.
    pub hips: f32,
    /// Where it looks, from the way the body faces: radians up, and
    /// radians to its left.
    pub pitch: f32,
    pub yaw: f32,
    /// How it holds itself: how far down to the full crouch and how far
    /// down to prone, each 0 to 1. A look is shared out by it.
    pub crouch: f32,
    pub lying: f32,
    /// Where its eyes are to be with the view level and no lean, in its
    /// own space: the body is posed under them. None leaves the head
    /// where the clips have it.
    pub eye: Option<Vec3>,
    /// Its breathing: breaths a minute, and how deep, 0 to 1.
    pub breath_rate: f32,
    pub breath_depth: f32,
    pub layers: Layers,
}

/// What the layers did to a character this frame.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Posed {
    /// The point between the eyes as the clips left it, in the
    /// character's own space; nothing until the character is posed.
    pub animated_eye: Option<Vec3>,
    /// How far the lean moved that point.
    pub lean_shift: Vec3,
    /// How far the look carried the eye after that: the point between
    /// the eyes, or by the share of the view that is down a rifle's
    /// sights the eye the take has behind them. The first-person camera
    /// takes no more of it than its reach.
    pub aim_shift: Vec3,
    /// Where the eye of a take that is down the sights is, leaned and
    /// with the view level, in the character's own space; nothing while
    /// no such take is playing.
    pub sight: Option<Vec3>,
    /// The ankles, left and right, as the clips left them: where the
    /// feet are to stay whatever the layers do to the hips.
    pub animated_feet: Option<[Vec3; 2]>,
    /// How far the eyes are moved to settle them where their owner has
    /// them (`steady`), as it has eased: the pose is moved by this, as
    /// far as a body can be.
    pub settled: Vec3,
    /// How far breathing and the sway moved the point between the
    /// eyes: the head's own motion, of which the view takes a share.
    pub eye_sway: Vec3,
    /// Where it is in its breath, carried from frame to frame.
    pub breath: Breath,
}

impl Posed {
    /// The first-person eye of the character, in its own space: its
    /// `steady` place, by the share `sighted` of the view where a take
    /// down the sights has it, with the lean in full and no more of the
    /// look than `reach`. `hips`: how far up the ground under the feet
    /// has the hips, found after the pose was laid
    /// (`ik::Footing::ground`); the eye of a take goes with them, the
    /// steady eye does not.
    pub fn first_person_eye(
        &self,
        steady: Vec3,
        reach: &EyeReach,
        sighted: f32,
        hips: f32,
    ) -> Vec3 {
        let mut point = steady + self.lean_shift;
        if let Some(sight) = self.sight {
            point = point.lerp(sight + Vec3::Y * hips, sighted.clamp(0.0, 1.0));
        }
        point + reach.cap(self.aim_shift)
    }
}

/// The point between the eyes of a pose, in the character's own space.
pub fn eyes(joints: &impl Joints) -> Option<Vec3> {
    let left = joints.position(Bone::Eye(Side::Left))?;
    let right = joints.position(Bone::Eye(Side::Right))?;
    Some((left + right) * 0.5)
}

/// What the takes a character is in hold of its upper body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hold {
    /// How much of the head and arms is held to the chest, 0 to 1: a
    /// rifle and its sights. There the neck does nothing of its own.
    pub held: f32,
    /// The eye of the takes that are down the sights, in the head
    /// joint's space, and the share of the view that is theirs.
    pub sight: Option<(Vec3, f32)>,
    /// The shoulder a rifle's butt is in (handoff 12c).
    pub shoulder: Option<Shouldered>,
}

/// A rifle held to the right shoulder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shouldered {
    /// The pocket of the shoulder, in the collar bone's space.
    pub pocket: Vec3,
    /// How much of the pose has the butt in it, 0 to 1.
    pub weight: f32,
    /// Where the butt is from the eye the view goes by, in the view's
    /// own frame with its roll taken out, and that roll: what whoever
    /// places the rifle from the view saw the frame before.
    pub butt: (Vec3, Quat),
}

impl From<f32> for Hold {
    fn from(held: f32) -> Self {
        Self {
            held,
            ..Self::default()
        }
    }
}

impl From<Option<&RifleLayer>> for Hold {
    fn from(rifle: Option<&RifleLayer>) -> Self {
        let Some(rifle) = rifle else {
            return Self::default();
        };
        Self {
            held: (rifle.upper + rifle.full).clamp(0.0, 1.0),
            sight: (rifle.sighted > 0.0).then(|| (rifle.eye, rifle.sighted.min(1.0))),
            shoulder: None,
        }
    }
}

/// The eye of a take down the sights, as the head is posed, in the
/// character's own space.
fn sight_eye(joints: &impl Joints, hold: &Hold) -> Option<Vec3> {
    let (eye, _) = hold.sight?;
    Some(joints.placed(Bone::Head)?.transform_point3(eye))
}

/// The eye the first-person view goes by: the point between the eyes,
/// or by the share of the view that is down the sights the eye of the
/// take.
fn view_eye(joints: &impl Joints, hold: &Hold) -> Option<Vec3> {
    let eyes = eyes(joints)?;
    Some(match (sight_eye(joints, hold), hold.sight) {
        (Some(sight), Some((_, share))) => eyes.lerp(sight, share),
        _ => eyes,
    })
}

/// Lays the layers on a pose and tells what they did, with the eyes
/// settled at once: a pose on its own, as the tests measure, not one
/// frame after another.
#[cfg(test)]
pub fn pose(
    joints: &mut impl Joints,
    tuning: &PoseTuning,
    upper: &UpperBody,
    hold: impl Into<Hold>,
    breath: Breath,
) -> Option<Posed> {
    pose_after(joints, tuning, upper, hold.into(), breath, None)
}

/// Lays the layers on a pose and tells what they did. `after`: how far
/// the eyes were settled the frame before, and the seconds since.
pub fn pose_after(
    joints: &mut impl Joints,
    tuning: &PoseTuning,
    upper: &UpperBody,
    hold: Hold,
    breath: Breath,
    after: Option<(Vec3, f32)>,
) -> Option<Posed> {
    let held = hold.held;
    let before = eyes(joints)?;
    // How far the clips have the eyes from where their owner has them,
    // by as much of the view as is not down the sights, where the eye is
    // the take's.
    let upright = upper.hips.clamp(0.0, 1.0);
    let own = 1.0 - hold.sight.map_or(0.0, |(_, share)| share.clamp(0.0, 1.0));
    let off = upper.eye.map_or(Vec3::ZERO, |eye| (eye - before) * own) * upright;
    let settled = tuning.aim.steady.settled(
        after.map_or(Vec3::ZERO, |(settled, _)| settled),
        off,
        after.map(|(_, dt)| dt),
    );
    let feet = [Side::Left, Side::Right].map(|side| joints.position(Bone::Foot(side)));
    if upper.layers.lean {
        lean::lean(
            joints,
            &tuning.lean,
            upper.lean,
            upper.lean_reach,
            (upper.hips, upper.crouch),
            1.0 - held,
        )?;
    }
    let leaned = eyes(joints)?;
    let level = view_eye(joints, &hold)?;
    let sight = sight_eye(joints, &hold);
    // After the lean, which is about the way the body faces: a look is
    // where it is whatever the lean.
    if upper.layers.aim {
        aim::aim(
            joints,
            &tuning.aim,
            (upper.pitch, upper.yaw),
            held,
            upper.hips,
            (upper.crouch, upper.lying),
        )?;
    }
    let aim_shift = view_eye(joints, &hold)? - level;
    // The body under the eye: settled where its owner has it, and what
    // the look carried it beyond its reach taken back.
    steady::steady(
        joints,
        &tuning.aim.steady,
        &hold,
        settled + tuning.aim.eye.cap(aim_shift) - aim_shift,
        upright,
    )?;
    // And the chest after a rifle that is in the shoulder.
    if let (true, Some(shoulder), [Some(left), Some(right)]) =
        (upper.layers.aim, hold.shoulder, feet)
    {
        // The eye the view goes by, as `Posed::first_person_eye` has
        // it; with no owner to say, where the body's eyes are.
        let view = match upper.eye {
            Some(eye) => eye + (leaned - before) + tuning.aim.eye.cap(aim_shift),
            None => eyes(joints)?,
        };
        let (from_eye, roll) = shoulder.butt;
        let butt = view + aim::look(upper.pitch, upper.yaw) * roll * from_eye;
        aim::shoulder(
            joints,
            (shoulder.pocket, butt),
            (view, upper.yaw),
            [left, right],
            (shoulder.weight * upright, held),
        )?;
    }
    // Out from under a view that looks down: only a body that is
    // looked out of has an eye given it.
    if upper.layers.aim && upper.eye.is_some() {
        aim::clear_view(joints, (upper.pitch, upper.yaw), upright)?;
    }
    let aimed = eyes(joints)?;
    // Not over a rifle take: the takes breathe themselves.
    if upper.layers.breathing {
        breathing::breathe(
            joints,
            &tuning.breathing,
            breath,
            upper.breath_depth,
            1.0 - held,
        )?;
    }
    Some(Posed {
        animated_eye: Some(before),
        lean_shift: leaned - before,
        aim_shift,
        sight,
        settled,
        eye_sway: eyes(joints)? - aimed,
        breath,
        animated_feet: feet[0].zip(feet[1]).map(|(left, right)| [left, right]),
    })
}

type Posing<'a> = (
    Entity,
    &'a CharacterSkeleton,
    &'a UpperBody,
    &'a mut Posed,
    Option<&'a RifleLayer>,
    Option<&'a ShoulderTarget>,
);

pub(in crate::character) fn lay(
    time: Res<Time>,
    tuning: Option<Res<PoseTuning>>,
    mut rigs: Query<Posing, With<AnimationRig>>,
    parents: Query<&ChildOf>,
    mut transforms: Query<&'static mut Transform>,
) {
    // The tuning is its owner's to give.
    let Some(tuning) = tuning else {
        return;
    };
    for (body, skeleton, upper, mut posed, rifle, target) in &mut rigs {
        let Some(mut joints) = BodyJoints::new(body, skeleton, &parents, &mut transforms) else {
            continue;
        };
        let mut breath = posed.breath;
        breath.advance(&tuning.breathing, upper.breath_rate, time.delta_secs());
        let after = Some((posed.settled, time.delta_secs()));
        let mut hold = Hold::from(rifle);
        // A rifle placed from the view: the body goes behind it.
        hold.shoulder = target
            .filter(|target| target.weight > 0.0)
            .and_then(|target| {
                Some(Shouldered {
                    pocket: target.pocket,
                    weight: target.weight,
                    butt: target.from_view?,
                })
            });
        let Some(done) = pose_after(&mut joints, &tuning, upper, hold, breath, after) else {
            continue;
        };
        if *posed != done {
            *posed = done;
        }
    }
}

#[cfg(test)]
impl PoseTuning {
    /// The `pose` of `movement.ron` as it is in the repository.
    pub fn from_repository() -> Self {
        #[derive(Deserialize)]
        struct File {
            pose: PoseTuning,
        }
        let options = ron::Options::default();
        let file: File = options
            .from_str(include_str!("../../../assets/data/movement.ron"))
            .unwrap();
        file.pose.check().unwrap();
        file.pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::bench;

    /// A full lean, standing and at the full crouch, on both bodies:
    /// the eyes go to that side by what `movement.ron` says the lean
    /// looks for room for, the hips making up what the roll does not, the chest has the whole roll and the
    /// head less, and with the layer off nothing moves. Run with
    /// `--nocapture` for the figures.
    #[test]
    fn a_lean_carries_the_head_to_the_side() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let tuning = PoseTuning::from_repository();
        let limits = crate::player::Movement::from_repository().lean;
        for (name, body) in &bodies {
            for (clip, limit, crouch) in [
                ("idle", limits.standing, 0.0),
                ("crouch_idle", limits.crouched, 1.0),
            ] {
                for side in [-1.0, 1.0] {
                    let mut posed = clips.pose(body, clip, 0.5);
                    let chest = posed.rotation(Bone::Spine(5)).unwrap();
                    let head = posed.rotation(Bone::Head).unwrap();
                    let upper = UpperBody {
                        lean: side * limit.angle.to_radians(),
                        lean_reach: limit.head_offset,
                        hips: 1.0,
                        crouch,
                        ..default()
                    };
                    let done = pose(&mut posed, &tuning, &upper, 0.0, Breath::default()).unwrap();
                    println!(
                        "{name} {clip} lean {side:+}: eyes {:.3} m to the side, {:.3} m down, \
                         {:.3} m forward (movement.ron: {:.3})",
                        -done.lean_shift.x * side,
                        -done.lean_shift.y,
                        done.lean_shift.z,
                        limit.head_offset
                    );
                    // To the character's right (-X) for a lean above
                    // zero, by what the room is looked for.
                    let out = -done.lean_shift.x * side;
                    assert!(
                        (out - limit.head_offset).abs() < 0.005,
                        "{name} {clip}: the head goes {out} m, not {}",
                        limit.head_offset
                    );
                    // It dips a little and hardly moves forward.
                    assert!(done.lean_shift.y < 0.0 && done.lean_shift.y > -0.08);
                    assert!(done.lean_shift.z.abs() < 0.03);
                    let rolled = |from: Quat, to: Quat| from.angle_between(to).to_degrees();
                    let chest_roll = rolled(chest, posed.rotation(Bone::Spine(5)).unwrap());
                    let head_roll = rolled(head, posed.rotation(Bone::Head).unwrap());
                    assert!(head_roll < chest_roll - 1.0, "{head_roll}");
                    // The hips made up the rest, inside their reach.
                    let was = clips.pose(body, clip, 0.5).position(Bone::Pelvis);
                    let with = -(posed.position(Bone::Pelvis).unwrap().x - was.unwrap().x) * side;
                    println!(
                        "    chest rolled {chest_roll:.1} deg, hips {with:+.3} m with the lean"
                    );
                    assert!(
                        with > -tuning.lean.hips_back + 1e-4 && with < tuning.lean.hips_out - 1e-4,
                        "{name} {clip}: the hips are at the end of their reach, {with}"
                    );
                    if crouch == 0.0 {
                        // Standing, one rule for both bodies: the hips
                        // go against the lean by a share of the head's
                        // reach for each metre of leg, and the roll is
                        // what it takes, near the one given.
                        let counter =
                            tuning.lean.counter * body.measurements.leg_length * limit.head_offset;
                        assert!(
                            (with + counter).abs() < 0.003,
                            "{name}: the hips go {with} m, not {counter} m against the lean"
                        );
                        assert!(
                            (chest_roll / limit.angle - 1.0).abs() < 0.3,
                            "{name}: {chest_roll}"
                        );
                    } else {
                        // In a crouch the roll is as given and the hips
                        // go with the lean.
                        assert!((chest_roll - limit.angle).abs() < 0.05, "{chest_roll}");
                        assert!(with > 0.0, "{name} {clip}: {with}");
                    }
                    // The feet stay planted where the clips have them:
                    // both legs reach.
                    let mut footing = crate::character::ik::Footing::default();
                    crate::character::ik::feet::place(
                        &mut posed,
                        &tuning.feet,
                        body.measurements.ankle_height,
                        done.animated_feet.unwrap(),
                        [Some(crate::character::ik::feet::Ground {
                            height: 0.0,
                            normal: Vec3::Y,
                        }); 2],
                        &mut footing,
                        1.0,
                        10.0,
                    )
                    .unwrap();
                    for foot in footing.feet {
                        assert!(
                            foot.short < 0.002,
                            "{name} {clip}: a foot is {} m off its place",
                            foot.short
                        );
                    }
                }
            }
            // Held to a rifle's sights, the head rolls with the chest.
            let mut posed = clips.pose(body, "idle", 0.0);
            let head = posed.rotation(Bone::Head).unwrap();
            let chest = posed.rotation(Bone::Spine(5)).unwrap();
            let upper = UpperBody {
                lean: 0.3,
                lean_reach: 0.2,
                hips: 1.0,
                ..default()
            };
            pose(&mut posed, &tuning, &upper, 1.0, Breath::default()).unwrap();
            let rolled = head.angle_between(posed.rotation(Bone::Head).unwrap());
            let with = chest.angle_between(posed.rotation(Bone::Spine(5)).unwrap());
            assert!((rolled - with).abs() < 1e-3, "{rolled} and {with}");
            assert!((rolled / 0.3 - 1.0).abs() < 0.3 + 1e-3, "{rolled}");
            // Off, it does nothing.
            let mut posed = clips.pose(body, "idle", 0.0);
            let off = UpperBody {
                layers: Layers {
                    lean: false,
                    ..default()
                },
                ..upper
            };
            let done = pose(&mut posed, &tuning, &off, 0.0, Breath::default()).unwrap();
            assert_eq!(done.lean_shift, Vec3::ZERO);
        }
    }

    /// Breathing moves the chest and the shoulders and leaves the head
    /// as it was, the eyes within a few millimetres; over a rifle take
    /// it does nothing; and a breath comes round to where it began.
    #[test]
    fn breathing_moves_the_chest_and_not_the_head() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let tuning = PoseTuning::from_repository();
        let upper = UpperBody {
            hips: 1.0,
            breath_rate: 14.0,
            breath_depth: 1.0,
            ..default()
        };
        for (name, body) in &bodies {
            let was = clips.pose(body, "idle", 0.0);
            let mut breath = Breath::default();
            let (mut chest, mut shoulder, mut eye, mut head) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
            for _ in 0..600 {
                breath.advance(&tuning.breathing, upper.breath_rate, 1.0 / 60.0);
                let mut posed = was.clone();
                let done = pose(&mut posed, &tuning, &upper, 0.0, breath).unwrap();
                let turned = |bone| {
                    posed
                        .rotation(bone)
                        .unwrap()
                        .angle_between(was.rotation(bone).unwrap())
                        .to_degrees()
                };
                chest = chest.max(turned(Bone::Spine(5)));
                head = head.max(turned(Bone::Head));
                let lifted = posed.position(Bone::UpperArm(Side::Left)).unwrap().y
                    - was.position(Bone::UpperArm(Side::Left)).unwrap().y;
                shoulder = shoulder.max(lifted);
                eye = eye.max(done.eye_sway.length());
                assert_eq!(done.lean_shift + done.aim_shift, Vec3::ZERO, "{name}");

                let mut held = was.clone();
                let done = pose(&mut held, &tuning, &upper, 1.0, breath).unwrap();
                assert_eq!(done.eye_sway, Vec3::ZERO, "{name}");
                assert_eq!(held.rotation(Bone::Spine(5)), was.rotation(Bone::Spine(5)));
            }
            println!(
                "{name} breathing: chest {chest:.2} deg, shoulder {:.1} mm up, head {head:.3} \
                 deg, eyes {:.1} mm",
                shoulder * 1000.0,
                eye * 1000.0
            );
            assert!(chest > 1.0 && chest < 3.0, "{name}: {chest}");
            assert!(shoulder > 0.001 && shoulder < 0.02, "{name}: {shoulder}");
            assert!(head < 0.1, "{name}: the head turns {head} degrees");
            assert!(eye < 0.008, "{name}: the eyes move {eye} m");
        }
        // Fourteen breaths a minute: one in 60/14 seconds.
        let mut breath = Breath::default();
        breath.advance(&tuning.breathing, 14.0, 60.0 / 14.0);
        assert!(
            breath.breath < 1e-4 || breath.breath > 1.0 - 1e-4,
            "{}",
            breath.breath
        );
    }

    /// A look, up and down and to the side, with and without a lean, on
    /// both bodies standing, crouched and walking: the head turns by
    /// exactly the look, the spine bends a share of it and no joint more
    /// than a back can, and held to a rifle the chest makes the whole
    /// look, so what a take lined up along the way the body faces points
    /// where the character looks, to well inside half a degree.
    #[test]
    fn the_upper_body_looks_where_the_character_does() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let tuning = PoseTuning::from_repository();
        let turned = |from: Quat, to: Quat| to * from.inverse();
        for (name, body) in &bodies {
            for clip in ["idle", "crouch_idle", "walk_f"] {
                for (pitch, yaw, lean) in [
                    (60.0_f32, 0.0_f32, 0.0_f32),
                    (-60.0, 0.0, 0.0),
                    (85.0, 0.0, 0.0),
                    (-85.0, 0.0, 22.0),
                    (30.0, 50.0, 0.0),
                    (-40.0, -70.0, -22.0),
                    (60.0, 0.0, 22.0),
                    (-60.0, 0.0, -22.0),
                ] {
                    let upper = UpperBody {
                        lean: lean.to_radians(),
                        lean_reach: 0.19 * lean.signum() * lean.abs().min(1.0),
                        hips: 1.0,
                        pitch: pitch.to_radians(),
                        yaw: yaw.to_radians(),
                        ..default()
                    };
                    let whole = aim::look(upper.pitch, upper.yaw);
                    let was = clips.pose(body, clip, 0.3);

                    // Free: the head looks exactly there, whatever the
                    // lean (the neck takes some of the roll back).
                    let mut free = was.clone();
                    let done = pose(&mut free, &tuning, &upper, 0.0, Breath::default()).unwrap();
                    let head = turned(
                        was.rotation(Bone::Head).unwrap(),
                        free.rotation(Bone::Head).unwrap(),
                    );
                    let ahead = head * Vec3::Z;
                    let off = ahead.angle_between(whole * Vec3::Z).to_degrees();
                    assert!(off < 0.05, "{name} {clip}: the head is {off} degrees off");
                    // The chest has made its share and no more.
                    let chest = turned(
                        was.rotation(Bone::Spine(5)).unwrap(),
                        free.rotation(Bone::Spine(5)).unwrap(),
                    );
                    let bent = (chest * Vec3::Z).angle_between(Vec3::Z).to_degrees();
                    assert!(bent < 0.35 * pitch.abs().max(yaw.abs()) + 0.01, "{bent}");
                    // Looking down carries the eyes forward and down.
                    if lean == 0.0 && yaw == 0.0 {
                        let shift = done.aim_shift;
                        println!(
                            "{name} {clip} look {pitch:+}: eyes {:+.3} m up, {:+.3} m forward",
                            shift.y, shift.z
                        );
                        // Most of a look is made at the head, about
                        // which the eyes go up looking up and down
                        // looking down, and not far.
                        assert!(shift.y * pitch.signum() > 0.01, "{name} {clip}: {shift}");
                        assert!(shift.length() < 0.2, "{name} {clip}: {shift}");
                    }

                    // Held to a rifle: the head makes the whole look
                    // after the lean's roll, the chest its share and the
                    // neck the rest. (The arms make the rest too; where
                    // that leaves a rifle is measured on the rifle's own
                    // takes in `weapon::measure`, not on arms that hang.)
                    let mut held = was.clone();
                    let done = pose(&mut held, &tuning, &upper, 1.0, Breath::default()).unwrap();
                    if lean == 0.0 && yaw == 0.0 {
                        let shift = done.aim_shift;
                        println!(
                            "    held to a rifle: eyes {:+.3} m up, {:+.3} m forward",
                            shift.y, shift.z
                        );
                    }
                    for bone in [Bone::Head] {
                        let made =
                            turned(was.rotation(bone).unwrap(), held.rotation(bone).unwrap());
                        let line = made * Vec3::Z;
                        let off = line.angle_between(whole * Vec3::Z).to_degrees();
                        assert!(off < 0.05, "{name} {clip} {bone:?}: {off} degrees off");
                        let rolled = made.angle_between(whole * Quat::from_rotation_z(upper.lean));
                        // Standing, the lean rolls as far as the head's
                        // reach asks, near the angle given.
                        assert!(
                            rolled.to_degrees() < 0.2 + 0.3 * lean.abs(),
                            "{name} {clip} {bone:?} look {pitch} {yaw} lean {lean}: {}",
                            rolled.to_degrees()
                        );
                    }
                    // No joint of the back makes more than a third of
                    // the largest look there is.
                    for n in 1..=5 {
                        let mut under = was.rotation(Bone::Spine(n)).unwrap();
                        let mut over = held.rotation(Bone::Spine(n)).unwrap();
                        if n > 1 {
                            under = was.rotation(Bone::Spine(n - 1)).unwrap().inverse() * under;
                            over = held.rotation(Bone::Spine(n - 1)).unwrap().inverse() * over;
                        }
                        let own = under.angle_between(over).to_degrees();
                        assert!(own < 32.0, "{name} {clip}: spine {n} bends {own}");
                    }
                }
            }
        }
    }
}
