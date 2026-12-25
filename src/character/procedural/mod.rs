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
//! them and how far the layers moved them, which is how the first-person
//! camera follows a lean without taking the clips' own motion.
//!
//! How each layer is shared out over the joints is in
//! `assets/data/movement.ron` (`pose`), read by whoever owns the player
//! and given here as [`PoseTuning`].
//!
//! [`AnimationStages::Procedural`]: super::animation::AnimationStages::Procedural

#![expect(
    dead_code,
    reason = "the camera reads what was done from handoff 12's camera step on"
)]

pub mod lean;

use bevy::prelude::*;
use serde::Deserialize;

pub use lean::LeanPose;

use super::{
    animation::{AnimationRig, rifle::RifleLayer},
    skeleton::{BodyJoints, Bone, CharacterSkeleton, Joints, Side},
};

/// How the layers are shared out over the joints.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseTuning {
    pub lean: LeanPose,
}

impl PoseTuning {
    pub fn check(&self) -> Result<(), String> {
        self.lean.check()
    }
}

/// Which layers are laid on a character; all of them unless a debug view
/// switches one off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layers {
    pub lean: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Self { lean: true }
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
    pub layers: Layers,
}

/// What the layers did to a character this frame.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Posed {
    /// The point between the eyes as the clips left it, in the
    /// character's own space; nothing until the character is posed.
    pub animated_eye: Option<Vec3>,
    /// How far the layers moved that point.
    pub eye_shift: Vec3,
}

/// The point between the eyes of a pose, in the character's own space.
pub fn eyes(joints: &impl Joints) -> Option<Vec3> {
    let left = joints.position(Bone::Eye(Side::Left))?;
    let right = joints.position(Bone::Eye(Side::Right))?;
    Some((left + right) * 0.5)
}

/// How much of the head is held to a rifle's sights by the takes a
/// character is in: there the neck does nothing of its own.
fn held_to_sights(rifle: Option<&RifleLayer>) -> f32 {
    rifle.map_or(0.0, |rifle| (rifle.upper + rifle.full).clamp(0.0, 1.0))
}

/// Lays the layers on a pose and tells what they did.
pub fn pose(
    joints: &mut impl Joints,
    tuning: &PoseTuning,
    upper: &UpperBody,
    held: f32,
) -> Option<Posed> {
    let before = eyes(joints)?;
    if upper.layers.lean {
        lean::lean(
            joints,
            &tuning.lean,
            upper.lean,
            upper.lean_reach,
            upper.hips,
            1.0 - held,
        )?;
    }
    Some(Posed {
        animated_eye: Some(before),
        eye_shift: eyes(joints)? - before,
    })
}

type Posing<'a> = (
    Entity,
    &'a CharacterSkeleton,
    &'a UpperBody,
    &'a mut Posed,
    Option<&'a RifleLayer>,
);

pub(in crate::character) fn lay(
    tuning: Option<Res<PoseTuning>>,
    mut rigs: Query<Posing, With<AnimationRig>>,
    parents: Query<&ChildOf>,
    mut transforms: Query<&'static mut Transform>,
) {
    // The tuning is its owner's to give.
    let Some(tuning) = tuning else {
        return;
    };
    for (body, skeleton, upper, mut posed, rifle) in &mut rigs {
        let Some(mut joints) = BodyJoints::new(body, skeleton, &parents, &mut transforms) else {
            continue;
        };
        let Some(done) = pose(&mut joints, &tuning, upper, held_to_sights(rifle)) else {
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
            for (clip, limit) in [("idle", limits.standing), ("crouch_idle", limits.crouched)] {
                for side in [-1.0, 1.0] {
                    let mut posed = clips.pose(body, clip, 0.5);
                    let chest = posed.rotation(Bone::Spine(5)).unwrap();
                    let head = posed.rotation(Bone::Head).unwrap();
                    let upper = UpperBody {
                        lean: side * limit.angle.to_radians(),
                        lean_reach: limit.head_offset,
                        hips: 1.0,
                        ..default()
                    };
                    let done = pose(&mut posed, &tuning, &upper, 0.0).unwrap();
                    println!(
                        "{name} {clip} lean {side:+}: eyes {:.3} m to the side, {:.3} m down, \
                         {:.3} m forward (movement.ron: {:.3})",
                        -done.eye_shift.x * side,
                        -done.eye_shift.y,
                        done.eye_shift.z,
                        limit.head_offset
                    );
                    // To the character's right (-X) for a lean above
                    // zero, by what the room is looked for.
                    let out = -done.eye_shift.x * side;
                    assert!(
                        (out - limit.head_offset).abs() < 0.005,
                        "{name} {clip}: the head goes {out} m, not {}",
                        limit.head_offset
                    );
                    // It dips a little and hardly moves forward.
                    assert!(done.eye_shift.y < 0.0 && done.eye_shift.y > -0.08);
                    assert!(done.eye_shift.z.abs() < 0.03);
                    let rolled = |from: Quat, to: Quat| from.angle_between(to).to_degrees();
                    let chest_roll = rolled(chest, posed.rotation(Bone::Spine(5)).unwrap());
                    let head_roll = rolled(head, posed.rotation(Bone::Head).unwrap());
                    assert!((chest_roll - limit.angle).abs() < 0.05, "{chest_roll}");
                    assert!(head_roll < chest_roll - 1.0, "{head_roll}");
                    // The hips made up the rest, inside their reach.
                    let was = clips.pose(body, clip, 0.5).position(Bone::Pelvis);
                    let with = -(posed.position(Bone::Pelvis).unwrap().x - was.unwrap().x) * side;
                    println!("    hips {with:+.3} m with the lean");
                    assert!(
                        with > -tuning.lean.hips_back + 1e-4 && with < tuning.lean.hips_out - 1e-4,
                        "{name} {clip}: the hips are at the end of their reach, {with}"
                    );
                }
            }
            // Held to a rifle's sights, the head rolls with the chest.
            let mut posed = clips.pose(body, "idle", 0.0);
            let head = posed.rotation(Bone::Head).unwrap();
            let upper = UpperBody {
                lean: 0.3,
                lean_reach: 0.2,
                hips: 1.0,
                ..default()
            };
            pose(&mut posed, &tuning, &upper, 1.0).unwrap();
            let rolled = head.angle_between(posed.rotation(Bone::Head).unwrap());
            assert!((rolled - 0.3).abs() < 1e-3, "{rolled}");
            // Off, it does nothing.
            let mut posed = clips.pose(body, "idle", 0.0);
            let off = UpperBody {
                layers: Layers { lean: false },
                ..upper
            };
            let done = pose(&mut posed, &tuning, &off, 0.0).unwrap();
            assert_eq!(done.eye_shift, Vec3::ZERO);
        }
    }
}
