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
/// The body and what each wears in play, as the files of their skins.
pub const WORN_MALE: [&str; 3] = [
    MALE,
    "models/characters/char_male_01/sweater.near.glb",
    "models/characters/char_male_01/trousers.near.glb",
];
pub const WORN_FEMALE: [&str; 2] = [FEMALE, "models/character/pilot_female/garment.near.glb"];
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

/// The skinned meshes of a file, for measuring where a pose puts the
/// skin (handoff 12c): each vertex with the joints it hangs on, by the
/// joints' names, so that a garment's file is posed by its wearer's
/// pose.
pub struct Skinned {
    pub meshes: Vec<SkinnedMesh>,
}

/// One primitive of a skinned mesh.
pub struct SkinnedMesh {
    /// The name of the node it is the mesh of.
    pub name: String,
    /// Where each vertex is in the mesh's own space, bound.
    pub points: Vec<Vec3>,
    /// The four joints of each vertex, as places in `joints`, and how
    /// much it hangs on each.
    pub on: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    /// The joints of its skin: their names and inverse bind matrices.
    pub joints: Vec<(String, Mat4)>,
}

impl Skinned {
    /// Reads a binary glTF file; nothing where it is not on disk.
    pub fn read(asset: &str) -> Option<Self> {
        let bytes = std::fs::read(on_disk(asset)).ok()?;
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        if bytes.len() < 20 || &bytes[..4] != b"glTF" {
            return None;
        }
        let json_end = 20 + word(12);
        let gltf: serde_json::Value = serde_json::from_slice(&bytes[20..json_end]).ok()?;
        let bin = bytes.get(json_end + 8..)?;
        let at =
            |value: &serde_json::Value, key: &str| value.get(key)?.as_u64().map(|n| n as usize);
        // An accessor's numbers, each element as `width` floats.
        let read = |accessor: usize, width: usize| -> Option<Vec<f32>> {
            let accessor = gltf.get("accessors")?.get(accessor)?;
            let view = gltf.get("bufferViews")?.get(at(accessor, "bufferView")?)?;
            let kind = at(accessor, "componentType")?;
            let size = match kind {
                5120 | 5121 => 1,
                5122 | 5123 => 2,
                5125 | 5126 => 4,
                _ => return None,
            };
            let start =
                at(view, "byteOffset").unwrap_or(0) + at(accessor, "byteOffset").unwrap_or(0);
            let stride = at(view, "byteStride").unwrap_or(size * width);
            let normalized = accessor
                .get("normalized")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let mut out = Vec::with_capacity(at(accessor, "count")? * width);
            for element in 0..at(accessor, "count")? {
                for part in 0..width {
                    let from = start + element * stride + part * size;
                    let raw = bin.get(from..from + size)?;
                    out.push(match kind {
                        5121 if normalized => f32::from(raw[0]) / 255.0,
                        5121 => f32::from(raw[0]),
                        5123 => {
                            let value = f32::from(u16::from_le_bytes([raw[0], raw[1]]));
                            if normalized { value / 65535.0 } else { value }
                        }
                        5125 => u32::from_le_bytes(raw.try_into().ok()?) as f32,
                        5126 => f32::from_le_bytes(raw.try_into().ok()?),
                        _ => return None,
                    });
                }
            }
            Some(out)
        };
        let nodes = gltf.get("nodes")?.as_array()?;
        let name_of = |node: usize| -> Option<String> {
            Some(nodes.get(node)?.get("name")?.as_str()?.to_owned())
        };
        let mut meshes = Vec::new();
        for node in nodes {
            let (Some(mesh), Some(skin)) = (at(node, "mesh"), at(node, "skin")) else {
                continue;
            };
            let skin = gltf.get("skins")?.get(skin)?;
            let binds = read(at(skin, "inverseBindMatrices")?, 16)?;
            let joints: Vec<(String, Mat4)> = skin
                .get("joints")?
                .as_array()?
                .iter()
                .zip(binds.chunks_exact(16))
                .map(|(joint, bind)| {
                    Some((
                        name_of(joint.as_u64()? as usize)?,
                        Mat4::from_cols_slice(bind),
                    ))
                })
                .collect::<Option<_>>()?;
            let mesh = gltf.get("meshes")?.get(mesh)?;
            for primitive in mesh.get("primitives")?.as_array()? {
                let attributes = primitive.get("attributes")?;
                let points = read(at(attributes, "POSITION")?, 3)?;
                let on = read(at(attributes, "JOINTS_0")?, 4)?;
                let weights = read(at(attributes, "WEIGHTS_0")?, 4)?;
                meshes.push(SkinnedMesh {
                    name: node
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    points: points.chunks_exact(3).map(Vec3::from_slice).collect(),
                    on: on
                        .chunks_exact(4)
                        .map(|four| [four[0], four[1], four[2], four[3]].map(|joint| joint as u16))
                        .collect(),
                    weights: weights
                        .chunks_exact(4)
                        .map(|four| [four[0], four[1], four[2], four[3]])
                        .collect(),
                    joints: joints.clone(),
                });
            }
        }
        Some(Self { meshes })
    }
}

impl SkinnedMesh {
    /// Where each joint of the skin carries a bound point in a pose of
    /// `body`, in the body's own space: nothing for a joint the body
    /// has not.
    pub fn carriers(&self, pose: &Pose) -> Vec<Option<Affine3A>> {
        let world = pose.body.rig.world(&pose.joints);
        self.joints
            .iter()
            .map(|(name, bind)| {
                let node = pose.body.rig.node(name)?;
                Some(world[node] * Affine3A::from_mat4(*bind))
            })
            .collect()
    }

    /// Where a vertex is under `carriers`, by linear blend skinning as
    /// the game's shader does it.
    pub fn skinned(&self, carriers: &[Option<Affine3A>], vertex: usize) -> Vec3 {
        let mut at = Vec3::ZERO;
        let mut whole = 0.0;
        for (joint, weight) in self.on[vertex].into_iter().zip(self.weights[vertex]) {
            if weight <= 0.0 {
                continue;
            }
            if let Some(Some(carrier)) = carriers.get(usize::from(joint)) {
                at += carrier.transform_point3(self.points[vertex]) * weight;
                whole += weight;
            }
        }
        if whole > 0.0 {
            at / whole
        } else {
            self.points[vertex]
        }
    }

    /// Where a vertex would be under `carriers` if its joints' turns
    /// were blended as turns (dual quaternions) and not as matrices: a
    /// bend or a twist shared between joints then keeps the skin on
    /// its arc where the game's linear blend cuts the corner. How far
    /// the two are apart is how far the skin has collapsed.
    pub fn smooth(&self, carriers: &[Option<Affine3A>], vertex: usize) -> Vec3 {
        let (mut real, mut dual) = (Vec4::ZERO, Vec4::ZERO);
        let (mut bound, mut whole) = (Vec3::ZERO, 0.0);
        let mut first: Option<Quat> = None;
        for (joint, weight) in self.on[vertex].into_iter().zip(self.weights[vertex]) {
            if weight <= 0.0 {
                continue;
            }
            let Some(Some(carrier)) = carriers.get(usize::from(joint)) else {
                continue;
            };
            let (scale, turn, to) = carrier.to_scale_rotation_translation();
            // The nearer of the two quaternions of the same turn.
            let turn = if first.get_or_insert(turn).dot(turn) < 0.0 {
                -turn
            } else {
                turn
            };
            let half = Quat::from_xyzw(to.x, to.y, to.z, 0.0) * turn;
            real += Vec4::from(turn) * weight;
            dual += Vec4::from(half) * (0.5 * weight);
            bound += scale * self.points[vertex] * weight;
            whole += weight;
        }
        if whole <= 0.0 || real.length() < 1e-6 {
            return self.points[vertex];
        }
        let length = real.length();
        let turn = Quat::from_vec4(real / length);
        let moved = Quat::from_vec4(dual / length) * turn.conjugate();
        turn * (bound / whole) + 2.0 * Vec3::new(moved.x, moved.y, moved.z)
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

    /// The skin is read as the game draws it: at rest every vertex of
    /// the body and of what it wears is where it was bound.
    #[test]
    fn the_skin_at_rest_is_where_it_was_bound() {
        let Some((bodies, _)) = bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        for ((name, body), files) in bodies.iter().zip([&WORN_MALE[..], &WORN_FEMALE[..]]) {
            let rest = body.rest();
            for file in files {
                let skinned = Skinned::read(file).unwrap();
                assert!(!skinned.meshes.is_empty(), "{file}");
                let mut seen = 0;
                for mesh in &skinned.meshes {
                    let carriers = mesh.carriers(&rest);
                    assert!(carriers.iter().all(Option::is_some), "{name} {file}");
                    for vertex in (0..mesh.points.len()).step_by(7) {
                        let at = mesh.skinned(&carriers, vertex);
                        let off = at.distance(mesh.points[vertex]);
                        assert!(off < 2e-3, "{name} {file} {}: {off} m", mesh.name);
                        seen += 1;
                    }
                }
                println!("{name} {file}: {seen} vertices where they were bound");
            }
        }
    }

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
