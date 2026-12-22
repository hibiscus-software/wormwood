/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The size of a body, measured from its skeleton at rest. Nothing about a
//! body is a constant in code: the controller's capsule, the eye point and
//! the step it can take all come from here, so a body of another height or
//! build needs no change anywhere.

use std::collections::HashMap;

use bevy::{
    gltf::{Gltf, GltfNode},
    math::Affine3A,
    prelude::*,
};

use super::{Bone, Side, Socket};

/// The capsule's radius as a share of the shoulder width (joint to joint):
/// room for the arms at the sides and a hand's breadth around them.
const CAPSULE_RADIUS_PER_SHOULDER_WIDTH: f32 = 0.926;
/// The highest step taken without a jump, as a share of the knee's height.
const STEP_PER_KNEE_HEIGHT: f32 = 0.91;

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
    #[expect(dead_code, reason = "read by the player's body")]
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
    /// The joint the head turns about, at the top of the neck.
    pub head_pivot: Vec3,
    /// Shoulder joint to shoulder joint.
    pub shoulder_width: f32,
    /// Height of the hip joints.
    pub hip_height: f32,
    /// Height of the knee joints.
    pub knee_height: f32,
}

impl BodyMeasurements {
    pub fn from_rest(rest: &RestPose) -> Option<Self> {
        Some(Self {
            height: rest.get(Bone::Socket(Socket::Crown))?.y,
            eye: rest.between(Bone::Eye)?,
            head_pivot: rest.get(Bone::Head)?,
            shoulder_width: rest
                .get(Bone::UpperArm(Side::Left))?
                .distance(rest.get(Bone::UpperArm(Side::Right))?),
            hip_height: rest.between(Bone::Thigh)?.y,
            knee_height: rest.between(Bone::Calf)?.y,
        })
    }

    /// Height of the eyes above the soles.
    #[expect(dead_code, reason = "read by the player's camera")]
    pub fn eye_height(&self) -> f32 {
        self.eye.y
    }

    /// Total height of the controller's capsule.
    pub fn capsule_height(&self) -> f32 {
        self.height
    }

    pub fn capsule_radius(&self) -> f32 {
        self.shoulder_width * CAPSULE_RADIUS_PER_SHOULDER_WIDTH
    }

    /// The highest step the body takes in its stride.
    pub fn step_height(&self) -> f32 {
        self.knee_height * STEP_PER_KNEE_HEIGHT
    }
}

impl std::fmt::Display for BodyMeasurements {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "height {:.3} m, eyes {:.3} m up and {:.3} m forward, head pivot {:.3} m, \
             shoulders {:.3} m, hips {:.3} m, knees {:.3} m; capsule {:.3} x {:.3} m \
             (radius, height), step {:.3} m",
            self.height,
            self.eye.y,
            self.eye.z,
            self.head_pivot.y,
            self.shoulder_width,
            self.hip_height,
            self.knee_height,
            self.capsule_radius(),
            self.capsule_height(),
            self.step_height()
        )
    }
}

#[cfg(test)]
impl BodyMeasurements {
    /// The two bodies of stage 10 as measured (`0020-character-body.md`),
    /// for tests that have no files to load.
    pub const TEST_MALE: Self = Self {
        height: 1.803,
        eye: Vec3::new(0.0, 1.688, 0.103),
        head_pivot: Vec3::new(0.0, 1.622, 0.014),
        shoulder_width: 0.378,
        hip_height: 0.927,
        knee_height: 0.495,
    };
    pub const TEST_FEMALE: Self = Self {
        height: 1.640,
        eye: Vec3::new(0.0, 1.542, 0.075),
        head_pivot: Vec3::new(0.0, 1.502, 0.009),
        shoulder_width: 0.251,
        hip_height: 0.887,
        knee_height: 0.453,
    };
}
