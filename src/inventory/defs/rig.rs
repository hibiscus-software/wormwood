/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The nodes and clips of a model, read from its glTF file: where each
//! node rests, what it is called, and every clip's keys. A part's states
//! are shown by putting its nodes where its clips say (`inventory::model`),
//! and the same numbers give the box an assembled weapon fills, so the
//! pose on the screen and the pose the rules reckon with are one.
//!
//! Only what the weapon parts use is read: linear and stepped keys of
//! translation, rotation and scale, as 32-bit floats.

use std::collections::HashMap;

use bevy::{math::Affine3A, prelude::*};
use serde_json::Value;

use crate::core::tiered_textures::on_disk;

use super::Bounds;

/// A node of the first scene of a file.
#[derive(Clone, Debug)]
pub struct RigNode {
    pub name: String,
    pub parent: Option<usize>,
    /// Where it rests, in its parent's space.
    pub rest: Transform,
    /// The box of its mesh, in its own space.
    pub mesh: Option<Bounds>,
}

/// The keys of one property of one node.
#[derive(Clone, Debug)]
pub enum Keys {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

#[derive(Clone, Debug)]
pub struct Track {
    pub node: usize,
    pub times: Vec<f32>,
    pub keys: Keys,
    /// Held from key to key, not blended.
    pub step: bool,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub name: String,
    /// Seconds: the time of its last key.
    pub duration: f32,
    pub tracks: Vec<Track>,
}

impl Clip {
    /// Puts the nodes it moves where they are `seconds` in. Before its
    /// first key and after its last it holds them.
    pub fn apply(&self, seconds: f32, pose: &mut [Transform]) {
        for track in &self.tracks {
            let Some(place) = pose.get_mut(track.node) else {
                continue;
            };
            let (at, share) = bracket(&track.times, seconds);
            let next = (at + 1).min(track.times.len().saturating_sub(1));
            let share = if track.step { 0.0 } else { share };
            match &track.keys {
                Keys::Translation(keys) => place.translation = keys[at].lerp(keys[next], share),
                Keys::Rotation(keys) => place.rotation = keys[at].slerp(keys[next], share),
                Keys::Scale(keys) => place.scale = keys[at].lerp(keys[next], share),
            }
        }
    }
}

/// The key at or before `seconds` and how far it is to the next, 0 to 1.
fn bracket(times: &[f32], seconds: f32) -> (usize, f32) {
    let last = times.len().saturating_sub(1);
    let after = times.partition_point(|time| *time <= seconds);
    if after == 0 {
        return (0, 0.0);
    }
    let at = (after - 1).min(last);
    if at == last {
        return (last, 0.0);
    }
    let span = times[at + 1] - times[at];
    let share = if span > 0.0 {
        (seconds - times[at]) / span
    } else {
        0.0
    };
    (at, share.clamp(0.0, 1.0))
}

/// The nodes and clips of a file's first scene.
#[derive(Clone, Debug, Default)]
pub struct Rig {
    pub nodes: Vec<RigNode>,
    pub clips: Vec<Clip>,
    by_name: HashMap<String, usize>,
}

impl Rig {
    /// Reads a scene (`<file>.gltf#Scene0`) and its buffers from disk.
    pub fn read(scene: &str) -> Option<Self> {
        let file = on_disk(scene.split('#').next().unwrap_or(scene));
        let text = std::fs::read_to_string(&file).ok()?;
        let folder = file.parent()?.to_owned();
        Self::parse(&text, |uri| std::fs::read(folder.join(uri)).ok())
    }

    /// Reads a file's text; `buffer` fetches the bytes of a buffer by its
    /// `uri`, and is only asked if the file has clips.
    pub fn parse(gltf: &str, buffer: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Self> {
        let gltf: Value = serde_json::from_str(gltf).ok()?;
        let listed = gltf.get("nodes").and_then(Value::as_array)?;
        let accessors = gltf.get("accessors").and_then(Value::as_array);
        let scene = gltf
            .get("scenes")
            .and_then(Value::as_array)
            .and_then(|scenes| scenes.first())?;

        // The nodes of the first scene, each after its parent.
        let mut nodes = Vec::new();
        let mut place_of = HashMap::new();
        let mut open: Vec<(usize, Option<usize>)> = indices(scene.get("nodes"))
            .into_iter()
            .rev()
            .map(|root| (root, None))
            .collect();
        while let Some((index, parent)) = open.pop() {
            let node = listed.get(index)?;
            let place = nodes.len();
            place_of.insert(index, place);
            let mesh = node
                .get("mesh")
                .and_then(Value::as_u64)
                .and_then(|mesh| mesh_bounds(&gltf, accessors?, mesh as usize));
            nodes.push(RigNode {
                name: node
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                parent,
                rest: rest_of(node),
                mesh,
            });
            for child in indices(node.get("children")).into_iter().rev() {
                open.push((child, Some(place)));
            }
        }
        let by_name = nodes
            .iter()
            .enumerate()
            .rev()
            .map(|(place, node)| (node.name.clone(), place))
            .collect();

        let mut clips = Vec::new();
        let animations = gltf.get("animations").and_then(Value::as_array);
        if let Some(animations) = animations.filter(|animations| !animations.is_empty()) {
            let buffers: Vec<Vec<u8>> = gltf
                .get("buffers")
                .and_then(Value::as_array)?
                .iter()
                .map(|entry| buffer(entry.get("uri")?.as_str()?))
                .collect::<Option<_>>()?;
            let floats = |accessor: u64| floats(&gltf, &buffers, accessor as usize);
            for animation in animations {
                let samplers = animation.get("samplers").and_then(Value::as_array)?;
                let mut tracks = Vec::new();
                for channel in animation.get("channels").and_then(Value::as_array)? {
                    let target = channel.get("target")?;
                    let Some(&node) = target
                        .get("node")
                        .and_then(Value::as_u64)
                        .and_then(|node| place_of.get(&(node as usize)))
                    else {
                        continue;
                    };
                    let sampler = samplers.get(channel.get("sampler")?.as_u64()? as usize)?;
                    let how = sampler
                        .get("interpolation")
                        .and_then(Value::as_str)
                        .unwrap_or("LINEAR");
                    if how == "CUBICSPLINE" {
                        return None;
                    }
                    let times = floats(sampler.get("input")?.as_u64()?)?;
                    let values = floats(sampler.get("output")?.as_u64()?)?;
                    let threes = || {
                        let (threes, _) = values.as_chunks::<3>();
                        threes.iter().map(|v| Vec3::from_array(*v)).collect()
                    };
                    let keys = match target.get("path")?.as_str()? {
                        "translation" => Keys::Translation(threes()),
                        "scale" => Keys::Scale(threes()),
                        "rotation" => Keys::Rotation(
                            values
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .map(|q| Quat::from_array(*q).normalize())
                                .collect(),
                        ),
                        _ => continue,
                    };
                    let count = match &keys {
                        Keys::Translation(keys) | Keys::Scale(keys) => keys.len(),
                        Keys::Rotation(keys) => keys.len(),
                    };
                    if times.is_empty() || count != times.len() {
                        return None;
                    }
                    tracks.push(Track {
                        node,
                        times,
                        keys,
                        step: how == "STEP",
                    });
                }
                let duration = tracks
                    .iter()
                    .filter_map(|track| track.times.last().copied())
                    .fold(0.0, f32::max);
                clips.push(Clip {
                    name: animation
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    duration,
                    tracks,
                });
            }
        }
        Some(Self {
            nodes,
            clips,
            by_name,
        })
    }

    /// The place of the first node of that name.
    pub fn node(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|clip| clip.name == name)
    }

    /// Every node where it rests.
    pub fn rest(&self) -> Vec<Transform> {
        self.nodes.iter().map(|node| node.rest).collect()
    }

    /// Where each node of a pose is in the scene's space.
    pub fn world(&self, pose: &[Transform]) -> Vec<Affine3A> {
        let mut world: Vec<Affine3A> = Vec::with_capacity(self.nodes.len());
        for (node, place) in self.nodes.iter().zip(pose) {
            let local = place.compute_affine();
            // A node comes after its parent.
            world.push(match node.parent {
                Some(parent) => world[parent] * local,
                None => local,
            });
        }
        world
    }

    /// The box of each mesh that shows in a pose, in its node's own
    /// space, with where that node is in the scene's: leaving out the
    /// nodes in `hidden` and everything under them.
    pub fn boxes(&self, pose: &[Transform], hidden: &[usize]) -> Vec<(Bounds, Affine3A)> {
        let world = self.world(pose);
        let mut shown = vec![true; self.nodes.len()];
        let mut boxes = Vec::new();
        for (place, node) in self.nodes.iter().enumerate() {
            shown[place] =
                !hidden.contains(&place) && node.parent.is_none_or(|parent| shown[parent]);
            if let Some(mesh) = node.mesh.filter(|_| shown[place]) {
                boxes.push((mesh, world[place]));
            }
        }
        boxes
    }

    /// The box the meshes fill in a pose, in the scene's space, leaving
    /// out the nodes in `hidden` and everything under them.
    pub fn bounds(&self, pose: &[Transform], hidden: &[usize]) -> Option<Bounds> {
        let world = self.world(pose);
        let mut shown = vec![true; self.nodes.len()];
        let mut bounds: Option<Bounds> = None;
        for (place, node) in self.nodes.iter().enumerate() {
            shown[place] =
                !hidden.contains(&place) && node.parent.is_none_or(|parent| shown[parent]);
            let Some(mesh) = node.mesh.filter(|_| shown[place]) else {
                continue;
            };
            let here = mesh.moved(&world[place]);
            bounds = Some(bounds.map_or(here, |so_far| so_far.with(&here)));
        }
        bounds
    }
}

fn indices(list: Option<&Value>) -> Vec<usize> {
    list.and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_u64)
                .map(|index| index as usize)
                .collect()
        })
        .unwrap_or_default()
}

fn numbers<const N: usize>(value: Option<&Value>) -> Option<[f32; N]> {
    let list = value?.as_array()?;
    let mut out = [0.0; N];
    for (slot, number) in out.iter_mut().zip(list) {
        *slot = number.as_f64()? as f32;
    }
    (list.len() == N).then_some(out)
}

/// Where a node rests: its matrix, or its translation, rotation and scale.
fn rest_of(node: &Value) -> Transform {
    if let Some(matrix) = numbers::<16>(node.get("matrix")) {
        return Transform::from_matrix(Mat4::from_cols_array(&matrix));
    }
    Transform {
        translation: numbers::<3>(node.get("translation")).map_or(Vec3::ZERO, Vec3::from),
        rotation: numbers::<4>(node.get("rotation")).map_or(Quat::IDENTITY, |q| {
            Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
        }),
        scale: numbers::<3>(node.get("scale")).map_or(Vec3::ONE, Vec3::from),
    }
}

/// The limits of a mesh's positions, from its accessors.
fn mesh_bounds(gltf: &Value, accessors: &[Value], mesh: usize) -> Option<Bounds> {
    let mesh = gltf.get("meshes")?.as_array()?.get(mesh)?;
    let mut bounds: Option<Bounds> = None;
    for primitive in mesh.get("primitives")?.as_array()? {
        let position = primitive.get("attributes")?.get("POSITION")?.as_u64()?;
        let accessor = accessors.get(position as usize)?;
        let here = Bounds {
            min: Vec3::from(numbers::<3>(accessor.get("min"))?),
            max: Vec3::from(numbers::<3>(accessor.get("max"))?),
        };
        bounds = Some(bounds.map_or(here, |so_far| so_far.with(&here)));
    }
    bounds
}

/// The numbers of an accessor of 32-bit floats.
fn floats(gltf: &Value, buffers: &[Vec<u8>], accessor: usize) -> Option<Vec<f32>> {
    const FLOAT: u64 = 5126;
    let accessor = gltf.get("accessors")?.as_array()?.get(accessor)?;
    if accessor.get("componentType")?.as_u64()? != FLOAT {
        return None;
    }
    let width = match accessor.get("type")?.as_str()? {
        "SCALAR" => 1,
        "VEC3" => 3,
        "VEC4" => 4,
        _ => return None,
    };
    let count = accessor.get("count")?.as_u64()? as usize;
    let view = gltf
        .get("bufferViews")?
        .as_array()?
        .get(accessor.get("bufferView")?.as_u64()? as usize)?;
    let bytes = buffers.get(view.get("buffer")?.as_u64()? as usize)?;
    let offset = |of: &Value| of.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let start = offset(view) + offset(accessor);
    let stride = view
        .get("byteStride")
        .and_then(Value::as_u64)
        .map_or(width * 4, |stride| stride as usize);
    let mut out = Vec::with_capacity(count * width);
    for element in 0..count {
        for part in 0..width {
            let at = start + element * stride + part * 4;
            let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
            out.push(f32::from_le_bytes(four));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with a child node, a mesh on it and one clip that slides it.
    fn sample() -> (String, Vec<u8>) {
        let mut bytes = Vec::new();
        for number in [0.0f32, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0] {
            bytes.extend_from_slice(&number.to_le_bytes());
        }
        let gltf = r#"{
            "scenes": [{"nodes": [0]}],
            "nodes": [
                {"name": "root", "children": [1], "translation": [1.0, 0.0, 0.0]},
                {"name": "slide", "mesh": 0}
            ],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 2}}]}],
            "buffers": [{"uri": "a.bin", "byteLength": 32}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 8},
                {"buffer": 0, "byteOffset": 8, "byteLength": 24}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 2, "type": "SCALAR"},
                {"bufferView": 1, "componentType": 5126, "count": 2, "type": "VEC3"},
                {"min": [-0.5, 0.0, -0.5], "max": [0.5, 1.0, 0.5]}
            ],
            "animations": [{
                "name": "Out",
                "channels": [{"sampler": 0, "target": {"node": 1, "path": "translation"}}],
                "samplers": [{"input": 0, "output": 1}]
            }]
        }"#;
        (gltf.to_owned(), bytes)
    }

    #[test]
    fn reads_nodes_and_clips() {
        let (gltf, bytes) = sample();
        let rig = Rig::parse(&gltf, |_| Some(bytes.clone())).unwrap();
        assert_eq!(rig.nodes.len(), 2);
        assert_eq!(rig.node("slide"), Some(1));
        assert_eq!(rig.nodes[1].parent, Some(0));
        let clip = rig.clip("Out").unwrap();
        assert_eq!(clip.duration, 1.0);
        assert_eq!(clip.tracks[0].node, 1);

        // Half way through, the slide is half way out; past the end it
        // stays at the end.
        let mut pose = rig.rest();
        clip.apply(0.5, &mut pose);
        assert_eq!(pose[1].translation, Vec3::new(0.0, 0.0, 1.0));
        clip.apply(9.0, &mut pose);
        assert_eq!(pose[1].translation, Vec3::new(0.0, 0.0, 2.0));

        // The box follows the node and its parent.
        let bounds = rig.bounds(&pose, &[]).unwrap();
        assert_eq!(bounds.min, Vec3::new(0.5, 0.0, 1.5));
        assert_eq!(bounds.max, Vec3::new(1.5, 1.0, 2.5));
        assert!(rig.bounds(&pose, &[0]).is_none(), "hidden with its parent");
    }
}
