/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A bench for tests: the bodies and clips the game plays, read from
//! their files and posed in code the way the game lays them, so that what
//! the pose layers do can be measured without running the game. A pose
//! here is a [`Joints`], as a character's entities are in the game.

use std::collections::HashMap;

use bevy::{math::Affine3A, prelude::*};

use super::{
    animation::ClipSet,
    skeleton::{BodyMeasurements, Bone, Joints, RestPose},
};
use crate::{
    core::tiered_textures::on_disk,
    inventory::defs::{
        Rig,
        rig::{Clip, Keys},
    },
};

/// The male and the female body of the game.
pub const MALE: &str = "models/characters/char_male_01/body.near.glb";
pub const FEMALE: &str = "models/character/pilot_female/body.near.glb";
/// The locomotion clips.
pub const LOCOMOTION: &str = "animations/character/locomotion.glb";

/// The nodes and clips of a binary glTF file; nothing where it is not on
/// disk (`git lfs pull`).
pub fn read_glb(asset: &str) -> Option<Rig> {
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

/// A body read from its file.
pub struct Body {
    pub rig: Rig,
    pub measurements: BodyMeasurements,
    bones: HashMap<Bone, usize>,
    /// The space the pelvis is in, in the body's own.
    root: Affine3A,
}

impl Body {
    pub fn read(asset: &str) -> Option<Self> {
        let rig = read_glb(asset)?;
        let bones: HashMap<Bone, usize> = Bone::all()
            .into_iter()
            .filter_map(|bone| Some((bone, rig.node(&bone.name())?)))
            .collect();
        let world = rig.world(&rig.rest());
        let pelvis = *bones.get(&Bone::Pelvis)?;
        let root = match rig.nodes[pelvis].parent {
            Some(parent) => world[parent],
            None => Affine3A::IDENTITY,
        };
        let rest = RestPose::new(
            bones
                .iter()
                .map(|(bone, node)| (*bone, Vec3::from(world[*node].translation))),
        );
        Some(Self {
            measurements: BodyMeasurements::from_rest(&rest)?,
            rig,
            bones,
            root,
        })
    }

    /// The body at rest.
    pub fn rest(&self) -> Pose<'_> {
        Pose {
            body: self,
            joints: self.rig.rest(),
        }
    }

    pub fn node(&self, bone: Bone) -> usize {
        self.bones[&bone]
    }
}

/// A body in a pose.
#[derive(Clone)]
pub struct Pose<'a> {
    pub body: &'a Body,
    /// Every node of the body's file, in its parent's space.
    pub joints: Vec<Transform>,
}

impl Joints for Pose<'_> {
    fn local(&self, bone: Bone) -> Option<Transform> {
        Some(self.joints[*self.body.bones.get(&bone)?])
    }

    fn set_local(&mut self, bone: Bone, local: Transform) {
        if let Some(node) = self.body.bones.get(&bone) {
            self.joints[*node] = local;
        }
    }

    fn root(&self) -> Affine3A {
        self.body.root
    }
}

impl Pose<'_> {
    /// The point between the eyes.
    pub fn eyes(&self) -> Vec3 {
        super::procedural::eyes(self).unwrap()
    }
}

/// A file of clips made for the reference body.
pub struct Clips {
    pub rig: Rig,
    pub set: ClipSet,
}

impl Clips {
    pub fn locomotion() -> Option<Self> {
        Some(Self {
            rig: read_glb(LOCOMOTION)?,
            set: ClipSet::from_repository(),
        })
    }

    pub fn clip(&self, name: &str) -> &Clip {
        self.rig
            .clip(name)
            .unwrap_or_else(|| panic!("no clip {name}"))
    }

    /// Lays a clip of `rig` on the joints of a pose that `takes` picks,
    /// as the game does: rotations as they are, the pelvis's travel
    /// scaled to the body's legs (`animation::fit_pelvis`).
    pub fn lay_from(
        &self,
        pose: &mut Pose,
        rig: &Rig,
        clip: &Clip,
        seconds: f32,
        takes: impl Fn(Bone) -> bool,
    ) {
        let mut posed = rig.rest();
        clip.apply(seconds, &mut posed);
        let body = pose.body;
        for track in &clip.tracks {
            let name = rig.nodes[track.node].name.as_str();
            let Some((bone, node)) = body
                .bones
                .iter()
                .find(|(bone, _)| bone.name() == name)
                .map(|(bone, node)| (*bone, *node))
                .filter(|(bone, _)| takes(*bone))
            else {
                continue;
            };
            match track.keys {
                Keys::Translation(_) if bone == Bone::Pelvis => {
                    let scale = body.measurements.leg_length / self.set.reference.leg_length;
                    let travel = posed[track.node].translation - self.set.reference.pelvis;
                    pose.joints[node].translation = body.measurements.pelvis + travel * scale;
                }
                Keys::Translation(_) => {
                    pose.joints[node].translation = posed[track.node].translation
                }
                Keys::Rotation(_) => pose.joints[node].rotation = posed[track.node].rotation,
                Keys::Scale(_) => pose.joints[node].scale = posed[track.node].scale,
            }
        }
    }

    /// The body in a locomotion clip at a moment.
    pub fn pose<'a>(&self, body: &'a Body, clip: &str, seconds: f32) -> Pose<'a> {
        let mut pose = body.rest();
        self.lay_from(&mut pose, &self.rig, self.clip(clip), seconds, |_| true);
        pose
    }
}

/// The bodies and the locomotion clips, or nothing where they are not on
/// disk.
pub fn bodies() -> Option<([(&'static str, Body); 2], Clips)> {
    Some((
        [("male", Body::read(MALE)?), ("female", Body::read(FEMALE)?)],
        Clips::locomotion()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::skeleton::Side;

    /// The bench's bodies are the ones the game measures, and a pose is
    /// where the file says: the feet are on the ground standing still.
    #[test]
    fn the_bench_poses_the_games_bodies() {
        let Some((bodies, clips)) = bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        for ((name, body), wanted) in bodies
            .iter()
            .zip([BodyMeasurements::TEST_MALE, BodyMeasurements::TEST_FEMALE])
        {
            let measured = body.measurements;
            assert!((measured.height - wanted.height).abs() < 0.005, "{name}");
            assert!((measured.leg_length - wanted.leg_length).abs() < 0.005);
            let rest = body.rest();
            assert!(rest.eyes().distance(measured.eye) < 1e-3, "{name}");
            let idle = clips.pose(body, "idle", 0.0);
            let ankle = idle.position(Bone::Foot(Side::Left)).unwrap();
            let at_rest = rest.position(Bone::Foot(Side::Left)).unwrap();
            assert!((ankle.y - at_rest.y).abs() < 0.04, "{name}: {}", ankle.y);
            // Standing, the eyes are near where they rest.
            assert!(idle.eyes().distance(measured.eye) < 0.1, "{name}");
        }
    }
}
