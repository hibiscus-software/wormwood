/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What code needs of a vehicle model, read straight from its glTF file:
//! the nodes with their names, parents and rest transforms, the collision
//! shapes stored in the nodes' `extras`, the clip names and the triangles
//! drawn. This is known whether or not a scene of the model is spawned, so
//! a vehicle's body and state never depend on the detail level shown.

use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;
use serde_json::Value;

/// A collision shape in its node's own space.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// The convex hull of these points.
    Hull(Vec<Vec3>),
    /// A box of these half extents about the node's origin.
    Box(Vec3),
}

#[derive(Clone, Debug)]
pub struct ModelNode {
    // For messages and tests.
    #[allow(dead_code)]
    pub name: String,
    pub parent: Option<usize>,
    /// Relative to the parent, at rest.
    pub rest: Transform,
    pub shape: Option<Shape>,
}

/// The nodes of a model, parents before children.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub nodes: Vec<ModelNode>,
    by_name: HashMap<String, usize>,
    pub clips: Vec<String>,
    /// Triangles drawn, every instance counted.
    pub triangles: u32,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    scene: usize,
    scenes: Vec<Scene>,
    nodes: Vec<Node>,
    #[serde(default)]
    meshes: Vec<Mesh>,
    #[serde(default)]
    accessors: Vec<Accessor>,
    #[serde(default)]
    animations: Vec<Animation>,
}

#[derive(Deserialize)]
struct Scene {
    nodes: Vec<usize>,
}

#[derive(Deserialize)]
struct Node {
    #[serde(default)]
    name: String,
    #[serde(default)]
    children: Vec<usize>,
    translation: Option<[f32; 3]>,
    rotation: Option<[f32; 4]>,
    scale: Option<[f32; 3]>,
    mesh: Option<usize>,
    #[serde(default)]
    extras: Value,
}

#[derive(Deserialize)]
struct Mesh {
    primitives: Vec<Primitive>,
}

#[derive(Deserialize)]
struct Primitive {
    indices: Option<usize>,
    attributes: HashMap<String, usize>,
    #[serde(default = "triangles_mode")]
    mode: u32,
}

fn triangles_mode() -> u32 {
    4
}

#[derive(Deserialize)]
struct Accessor {
    count: u32,
}

#[derive(Deserialize)]
struct Animation {
    #[serde(default)]
    name: String,
}

fn vec3(value: &Value) -> Option<Vec3> {
    let numbers = value.as_array()?;
    let at = |i: usize| Some(numbers.get(i)?.as_f64()? as f32);
    Some(Vec3::new(at(0)?, at(1)?, at(2)?))
}

/// The shape a node's extras hold, if its role is collision.
fn shape(extras: &Value, node: &str) -> Result<Option<Shape>, String> {
    if extras.get("role").and_then(Value::as_str) != Some("collision") {
        return Ok(None);
    }
    let kind = extras.get("shape").and_then(Value::as_str).unwrap_or("");
    match kind {
        "convex_hull" => {
            let points: Option<Vec<Vec3>> = extras
                .get("points")
                .and_then(Value::as_array)
                .map(|points| points.iter().filter_map(vec3).collect());
            match points {
                Some(points) if points.len() >= 4 => Ok(Some(Shape::Hull(points))),
                _ => Err(format!("{node}: a convex hull needs four points or more")),
            }
        }
        "box" => extras
            .get("halfExtents")
            .and_then(vec3)
            .filter(|half| half.min_element() > 0.0)
            .map(|half| Some(Shape::Box(half)))
            .ok_or_else(|| format!("{node}: a box needs halfExtents")),
        other => Err(format!("{node}: unknown collision shape {other:?}")),
    }
}

impl Model {
    /// Reads a glTF file's JSON.
    pub fn parse(gltf: &str) -> Result<Self, String> {
        let file: File = serde_json::from_str(gltf).map_err(|error| error.to_string())?;
        let roots = &file
            .scenes
            .get(file.scene)
            .ok_or("the file has no scene")?
            .nodes;
        let mut model = Model::default();
        // Depth first from the roots, so a parent comes before its children.
        let mut stack: Vec<(usize, Option<usize>)> =
            roots.iter().rev().map(|&root| (root, None)).collect();
        while let Some((index, parent)) = stack.pop() {
            let node = file
                .nodes
                .get(index)
                .ok_or("a node index is out of range")?;
            let rest = Transform {
                translation: node.translation.map(Vec3::from).unwrap_or_default(),
                rotation: node.rotation.map(Quat::from_array).unwrap_or_default(),
                scale: node.scale.map(Vec3::from).unwrap_or(Vec3::ONE),
            };
            if let Some(mesh) = node.mesh.and_then(|mesh| file.meshes.get(mesh)) {
                for primitive in mesh.primitives.iter().filter(|p| p.mode == 4) {
                    let accessor = primitive
                        .indices
                        .or_else(|| primitive.attributes.get("POSITION").copied())
                        .and_then(|accessor| file.accessors.get(accessor));
                    model.triangles += accessor.map_or(0, |accessor| accessor.count / 3);
                }
            }
            let at = model.nodes.len();
            if !node.name.is_empty() {
                model.by_name.entry(node.name.clone()).or_insert(at);
            }
            model.nodes.push(ModelNode {
                name: node.name.clone(),
                parent,
                rest,
                shape: shape(&node.extras, &node.name)?,
            });
            stack.extend(node.children.iter().rev().map(|&child| (child, Some(at))));
        }
        model.clips = file.animations.into_iter().map(|clip| clip.name).collect();
        Ok(model)
    }

    pub fn index(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    pub fn has(&self, name: &str) -> bool {
        self.by_name.contains_key(name)
    }

    /// A node's transform in the vehicle's frame, each node on the way up
    /// placed by `local` (its index and rest transform in, its transform
    /// relative to its parent out).
    pub fn to_root(
        &self,
        node: usize,
        local: impl Fn(usize, &Transform) -> Transform,
    ) -> Transform {
        let mut transform = local(node, &self.nodes[node].rest);
        let mut above = self.nodes[node].parent;
        while let Some(parent) = above {
            transform = local(parent, &self.nodes[parent].rest) * transform;
            above = self.nodes[parent].parent;
        }
        transform
    }

    /// A node's transform in the vehicle's frame at rest.
    #[cfg(test)]
    pub fn rest_to_root(&self, node: usize) -> Transform {
        self.to_root(node, |_, rest| *rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = r#"{
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {"name": "root", "children": [1, 2]},
            {"name": "door", "translation": [1.0, 0.0, 0.0], "children": [3], "mesh": 0},
            {"name": "col_floor", "translation": [0.0, 0.5, 0.0],
             "extras": {"role": "collision", "shape": "box", "halfExtents": [1.0, 0.1, 2.0]}},
            {"name": "col_door", "translation": [0.0, 1.0, 0.0],
             "extras": {"role": "collision", "shape": "convex_hull",
                        "points": [[0,0,0],[1,0,0],[0,1,0],[0,0,1]]}}
        ],
        "meshes": [{"primitives": [{"indices": 0, "attributes": {"POSITION": 1}}]}],
        "accessors": [{"count": 36}, {"count": 24}],
        "animations": [{"name": "open"}]
    }"#;

    #[test]
    fn reads_nodes_shapes_and_counts() {
        let model = Model::parse(SMALL).unwrap();
        assert_eq!(model.nodes.len(), 4);
        assert_eq!(model.triangles, 12);
        assert_eq!(model.clips, ["open"]);
        let floor = model.index("col_floor").unwrap();
        assert_eq!(
            model.nodes[floor].shape,
            Some(Shape::Box(Vec3::new(1.0, 0.1, 2.0)))
        );
        let door = model.index("col_door").unwrap();
        assert!(matches!(&model.nodes[door].shape, Some(Shape::Hull(points)) if points.len() == 4));
        assert_eq!(model.nodes[door].parent, model.index("door"));
        assert_eq!(
            model.rest_to_root(door).translation,
            Vec3::new(1.0, 1.0, 0.0)
        );
    }

    #[test]
    fn a_posed_parent_carries_its_children() {
        let model = Model::parse(SMALL).unwrap();
        let door = model.index("door").unwrap();
        let col = model.index("col_door").unwrap();
        // The door swung a quarter turn about Y: its shape stays above it.
        let swung = model.to_root(col, |node, rest| {
            if node == door {
                rest.with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
            } else {
                *rest
            }
        });
        assert!((swung.translation - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-6);
        assert!(
            swung
                .rotation
                .angle_between(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
                < 1e-3
        );
    }

    #[test]
    fn a_broken_shape_is_named() {
        let broken = SMALL.replace("\"halfExtents\": [1.0, 0.1, 2.0]", "\"halfExtents\": []");
        assert!(Model::parse(&broken).unwrap_err().contains("col_floor"));
    }
}
