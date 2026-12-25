/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The size of a body, measured from its skeleton at rest. Nothing about a
//! body's height is a constant in code: the height of the controller's
//! capsule and the eye point come from here, so a body of another height
//! needs no change anywhere. The capsule's radius and the step are not
//! measured: they are the same for every body (`assets/data/movement.ron`).

use std::collections::HashMap;

use bevy::{
    gltf::{Gltf, GltfNode},
    math::Affine3A,
    prelude::*,
};

use super::{Bone, Side, Socket};

/// Where each bone is when nothing poses the skeleton, in the character's
/// own space: metres, +Y up, feet at the origin, facing +Z.
#[derive(Clone, Debug, Default)]
pub struct RestPose(HashMap<Bone, Vec3>);

impl RestPose {
    pub fn new(bones: impl IntoIterator<Item = (Bone, Vec3)>) -> Self {
        Self(bones.into_iter().collect())
    }

    /// Reads the rest pose of a body file that has loaded, without
    /// spawning it.
    pub fn from_gltf(gltf: &Gltf, nodes: &Assets<GltfNode>) -> Self {
        let mut parent_of = HashMap::new();
        for handle in &gltf.nodes {
            if let Some(node) = nodes.get(handle) {
                for child in &node.children {
                    parent_of.insert(child.id(), handle.id());
                }
            }
        }
        let by_name: HashMap<&str, AssetId<GltfNode>> = gltf
            .nodes
            .iter()
            .filter_map(|handle| Some((nodes.get(handle)?.name.as_str(), handle.id())))
            .collect();
        Self::new(Bone::all().into_iter().filter_map(|bone| {
            let mut at = *by_name.get(bone.name().as_str())?;
            let mut place = Affine3A::IDENTITY;
            loop {
                place = nodes.get(at)?.transform.compute_affine() * place;
                match parent_of.get(&at) {
                    Some(&parent) => at = parent,
                    None => break,
                }
            }
            Some((bone, Vec3::from(place.translation)))
        }))
    }

    pub fn get(&self, bone: Bone) -> Option<Vec3> {
        self.0.get(&bone).copied()
    }

    /// The point half way between a bone's left and right.
    fn between(&self, bone: fn(Side) -> Bone) -> Option<Vec3> {
        Some((self.get(bone(Side::Left))? + self.get(bone(Side::Right))?) * 0.5)
    }
}

/// What the rest of the game needs to know about a body's size. Lengths in
/// metres; points in the character's space (+Y up, feet at the origin,
/// facing +Z).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct BodyMeasurements {
    /// Soles to the crown of the head.
    pub height: f32,
    /// The point between the eyes.
    pub eye: Vec3,
    /// The joint at the base of the neck, which a nod of the head turns
    /// about.
    pub neck_pivot: Vec3,
    /// Between the centres of the two shoulder joints (`upperarm_l`,
    /// `upperarm_r`), which lie well inside the body: the shoulders
    /// themselves are 0.15 to 0.22 m wider than this.
    pub shoulder_width: f32,
    /// Height of the hip joints.
    pub hip_height: f32,
    /// Height of the knee joints.
    pub knee_height: f32,
    /// Hip joint to knee joint to ankle joint.
    pub leg_length: f32,
    /// Where the pelvis joint rests.
    pub pelvis: Vec3,
    /// Height of the ankle joints, the feet flat on the floor.
    pub ankle_height: f32,
}

impl BodyMeasurements {
    pub fn from_rest(rest: &RestPose) -> Option<Self> {
        Some(Self {
            height: rest.get(Bone::Socket(Socket::Crown))?.y,
            eye: rest.between(Bone::Eye)?,
            neck_pivot: rest.get(Bone::Neck(1))?,
            shoulder_width: rest
                .get(Bone::UpperArm(Side::Left))?
                .distance(rest.get(Bone::UpperArm(Side::Right))?),
            hip_height: rest.between(Bone::Thigh)?.y,
            knee_height: rest.between(Bone::Calf)?.y,
            leg_length: {
                let hip = rest.get(Bone::Thigh(Side::Left))?;
                let knee = rest.get(Bone::Calf(Side::Left))?;
                let ankle = rest.get(Bone::Foot(Side::Left))?;
                hip.distance(knee) + knee.distance(ankle)
            },
            pelvis: rest.get(Bone::Pelvis)?,
            ankle_height: rest.between(Bone::Foot)?.y,
        })
    }

    /// Total height of the controller's capsule.
    pub fn capsule_height(&self) -> f32 {
        self.height
    }
}

impl std::fmt::Display for BodyMeasurements {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "height {:.3} m, eyes {:.3} m up and {:.3} m forward, neck pivot {:.3} m, \
             shoulder joints {:.3} m apart, hips {:.3} m, knees {:.3} m",
            self.height,
            self.eye.y,
            self.eye.z,
            self.neck_pivot.y,
            self.shoulder_width,
            self.hip_height,
            self.knee_height
        )
    }
}

#[cfg(test)]
impl BodyMeasurements {
    /// The male of handoff 11b (`0035-character-swap.md`) and the female
    /// of stage 10 (`0020-character-body.md`) as measured, for tests that
    /// have no files to load.
    pub const TEST_MALE: Self = Self {
        height: 1.805,
        eye: Vec3::new(0.0, 1.692, 0.100),
        neck_pivot: Vec3::new(0.0, 1.521, -0.010),
        shoulder_width: 0.402,
        hip_height: 0.939,
        knee_height: 0.496,
        leg_length: 0.855,
        pelvis: Vec3::new(0.0, 0.943, 0.025),
        ankle_height: 0.08,
    };
    pub const TEST_FEMALE: Self = Self {
        height: 1.640,
        eye: Vec3::new(0.0, 1.542, 0.075),
        neck_pivot: Vec3::new(0.0, 1.392, -0.014),
        shoulder_width: 0.251,
        hip_height: 0.887,
        knee_height: 0.453,
        leg_length: 0.817,
        pelvis: Vec3::new(0.0, 0.908, 0.022),
        ankle_height: 0.08,
    };
}
