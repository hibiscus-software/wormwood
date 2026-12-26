/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The finger poses of the rifle takes: `assets/data/hand_poses.ron`,
//! written by `tools/player_motion/import_pilot.py` (handoff 11c). The
//! hand solver of handoff 12 mixes them by the weights of
//! `grips/brn180.ron`; until then the review mode shows them one at a
//! time.

use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    character::skeleton::{Bone, Finger, Side},
    core::tiered_textures::on_disk,
};

/// The data file, relative to the asset root.
const POSES_FILE: &str = "data/hand_poses.ron";

/// How far a kind of joint may turn about each of its axes, degrees
/// (`tools/player_motion/limits.py`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    pub kind: String,
    pub ranges: Vec<(f32, f32)>,
}

/// Something the pilot's own check measured of a pose, degrees.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseCheck {
    pub what: String,
    pub value: f32,
    pub min: Option<f32>,
    pub max: Option<f32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct JointEntry {
    joint: String,
    kind: String,
    rotation: Quat,
    angles: Vec3,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PoseEntry {
    name: String,
    joints: Vec<JointEntry>,
    checks: Vec<PoseCheck>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PosesFile {
    limits: Vec<Limit>,
    poses: Vec<PoseEntry>,
}

/// One finger joint of a pose.
#[derive(Clone, Debug, PartialEq)]
pub struct PoseJoint {
    pub bone: Bone,
    /// The kind of joint it is, by the names of [`HandPoses::limits`].
    pub kind: String,
    /// Its turn in its parent's space.
    pub rotation: Quat,
    /// Degrees of flexion, of spread (the thumb: opposition) and of
    /// twist about its length, as the pilot states them.
    pub angles: Vec3,
}

/// A pose of the fingers of one hand, or of both.
#[derive(Clone, Debug, PartialEq)]
pub struct HandPose {
    pub name: String,
    pub joints: Vec<PoseJoint>,
    pub checks: Vec<PoseCheck>,
}

impl HandPose {
    /// Whether the pose sets the fingers of that hand.
    pub fn sets(&self, side: Side) -> bool {
        self.joints
            .iter()
            .any(|joint| matches!(joint.bone, Bone::Finger(of, _, _) if of == side))
    }
}

/// Every finger pose.
#[derive(Resource, Clone, Debug)]
pub struct HandPoses {
    pub limits: Vec<Limit>,
    pub poses: Vec<HandPose>,
}

/// The finger joint of that name in a character file; the metacarpals
/// are not posed.
fn finger(name: &str) -> Option<Bone> {
    Side::BOTH
        .into_iter()
        .flat_map(|side| {
            Finger::ALL
                .into_iter()
                .flat_map(move |finger| (1..=3).map(move |n| Bone::Finger(side, finger, n)))
        })
        .find(|bone| bone.name() == name)
}

impl HandPoses {
    pub fn load() -> Self {
        let path = on_disk(POSES_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let file: PosesFile = ron::from_str(text).map_err(|error| error.to_string())?;
        let mut poses: Vec<HandPose> = Vec::with_capacity(file.poses.len());
        for entry in file.poses {
            let name = entry.name;
            if poses.iter().any(|pose| pose.name == name) {
                return Err(format!("{name} is there twice"));
            }
            if entry.joints.is_empty() {
                return Err(format!("{name} sets no joint"));
            }
            let mut joints: Vec<PoseJoint> = Vec::with_capacity(entry.joints.len());
            for joint in entry.joints {
                let Some(bone) = finger(&joint.joint) else {
                    return Err(format!("{name}: {} is not a finger joint", joint.joint));
                };
                if joints.iter().any(|other| other.bone == bone) {
                    return Err(format!("{name} sets {} twice", joint.joint));
                }
                if !file.limits.iter().any(|limit| limit.kind == joint.kind) {
                    return Err(format!("{name}: no limits for a {}", joint.kind));
                }
                if joint.rotation.is_nan() || joint.rotation.length() < 0.5 {
                    return Err(format!("{name}: {} has no rotation", joint.joint));
                }
                joints.push(PoseJoint {
                    bone,
                    kind: joint.kind,
                    rotation: joint.rotation.normalize(),
                    angles: joint.angles,
                });
            }
            // A hand is posed whole or not at all.
            for side in Side::BOTH {
                let set = joints
                    .iter()
                    .filter(|joint| matches!(joint.bone, Bone::Finger(of, _, _) if of == side))
                    .count();
                if set != 0 && set != 15 {
                    return Err(format!("{name} sets {set} joints of a hand, not 15"));
                }
            }
            poses.push(HandPose {
                name,
                joints,
                checks: entry.checks,
            });
        }
        Ok(Self {
            limits: file.limits,
            poses,
        })
    }

    pub fn find(&self, name: &str) -> Option<&HandPose> {
        self.poses.iter().find(|pose| pose.name == name)
    }
}

#[cfg(test)]
impl HandPoses {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(include_str!("../../../../assets/data/hand_poses.ron")).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSES: [&str; 13] = [
        "HP_Relaxed",
        "HP_Fist",
        "HP_FlatPalm",
        "HP_GripIndexed",
        "HP_GripOnTrigger",
        "HP_GripPressed",
        "HP_Handguard",
        "HP_MagGrip",
        "HP_ChargingHandle",
        "HP_ThumbSafety",
        "HP_Foregrip",
        "HP_ChargeHook",
        "HP_BoltCatch",
    ];

    #[test]
    fn data_file_has_the_poses() {
        let poses = HandPoses::from_repository();
        let mut names: Vec<&str> = poses.poses.iter().map(|pose| pose.name.as_str()).collect();
        let mut wanted = POSES.to_vec();
        names.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(names, wanted);
        // The three general poses are of both hands; a grip is of the
        // hand that takes it.
        let sides = |name: &str| {
            let pose = poses.find(name).unwrap();
            (pose.sets(Side::Left), pose.sets(Side::Right))
        };
        for name in ["HP_Relaxed", "HP_Fist", "HP_FlatPalm"] {
            assert_eq!(sides(name), (true, true), "{name}");
        }
        for name in [
            "HP_GripIndexed",
            "HP_GripOnTrigger",
            "HP_GripPressed",
            "HP_ThumbSafety",
        ] {
            assert_eq!(sides(name), (false, true), "{name}");
        }
        for name in [
            "HP_Handguard",
            "HP_MagGrip",
            "HP_ChargingHandle",
            "HP_Foregrip",
            "HP_ChargeHook",
            "HP_BoltCatch",
        ] {
            assert_eq!(sides(name), (true, false), "{name}");
        }
        // A fist is more bent than a flat palm.
        let bend = |name: &str| -> f32 {
            let pose = poses.find(name).unwrap();
            pose.joints.iter().map(|joint| joint.angles.x).sum()
        };
        assert!(bend("HP_Fist") > bend("HP_Relaxed"));
        assert!(bend("HP_Relaxed") > bend("HP_FlatPalm"));
    }

    /// Every pose is inside the limit table of `tools/player_motion`:
    /// what the pilot's check measured of it is inside the range it was
    /// held to, and that range is one of the table's.
    #[test]
    fn every_pose_is_inside_the_limits() {
        let poses = HandPoses::from_repository();
        let in_table = |min: f32, max: f32| {
            poses
                .limits
                .iter()
                .flat_map(|limit| &limit.ranges)
                .any(|range| *range == (min, max))
        };
        for pose in &poses.poses {
            // Three angles of each joint, but two of the thumb's base.
            assert!(pose.checks.len() >= 15 * 3 - 1, "{}", pose.name);
            for check in &pose.checks {
                let label = format!("{} {}: {}", pose.name, check.what, check.value);
                assert!(
                    check.min.is_none_or(|min| check.value >= min - 1e-3),
                    "{label}"
                );
                assert!(
                    check.max.is_none_or(|max| check.value <= max + 1e-3),
                    "{label}"
                );
                if let (Some(min), Some(max)) = (check.min, check.max) {
                    assert!(in_table(min, max), "{label}: {min} to {max} is no limit");
                }
            }
            // And the angles the pilot states for a finger are inside the
            // limits of that kind of joint (the thumb's base is held to a
            // cone, which the checks above measure).
            for joint in pose
                .joints
                .iter()
                .filter(|joint| joint.kind != "thumb cone")
            {
                let limit = poses
                    .limits
                    .iter()
                    .find(|limit| limit.kind == joint.kind)
                    .unwrap();
                for (angle, (min, max)) in joint.angles.to_array().iter().zip(&limit.ranges) {
                    assert!(
                        (*min - 1e-3..=*max + 1e-3).contains(angle),
                        "{} {}: {angle} outside {min} to {max}",
                        pose.name,
                        joint.bone.name()
                    );
                }
            }
        }
    }

    fn broken(change: impl Fn(&str) -> String) -> String {
        let text = include_str!("../../../../assets/data/hand_poses.ron");
        HandPoses::parse(&change(text)).unwrap_err()
    }

    #[test]
    fn a_malformed_file_says_why() {
        assert!(HandPoses::parse("(limits: [], poses: [").is_err());
        let error = broken(|text| text.replacen("joint: \"index_01_l\"", "joint: \"hand_l\"", 1));
        assert!(error.contains("hand_l is not a finger joint"), "{error}");
        let error =
            broken(|text| text.replacen("joint: \"index_01_l\"", "joint: \"index_02_l\"", 1));
        assert!(error.contains("twice"), "{error}");
        let error = broken(|text| {
            text.replacen("kind: \"middle\", rotation", "kind: \"toe\", rotation", 1)
        });
        assert!(error.contains("no limits for a toe"), "{error}");
        let error = broken(|text| text.replacen("name: \"HP_Fist\"", "name: \"HP_Relaxed\"", 1));
        assert!(error.contains("HP_Relaxed is there twice"), "{error}");
        let error = broken(|text| text.replacen("checks:", "tests:", 1));
        assert!(error.contains("tests"), "{error}");
    }
}
