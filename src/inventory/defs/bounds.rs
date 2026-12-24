/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The box a model fills, read from its glTF file: what an item's collider
//! is made from, and how the inspector and the cell pictures frame it.

use bevy::prelude::*;
use serde_json::Value;

use crate::core::tiered_textures::on_disk;

/// The corners of a scene's geometry, in its own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn centre(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// The box that holds this one and another.
    pub fn with(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// The box that holds this one once it is moved and turned.
    pub fn moved(&self, by: &bevy::math::Affine3A) -> Self {
        let mut out: Option<Self> = None;
        for corner in 0..8 {
            let pick = |bit: u8, low: f32, high: f32| if corner & bit == 0 { low } else { high };
            let at = by.transform_point3(Vec3::new(
                pick(1, self.min.x, self.max.x),
                pick(2, self.min.y, self.max.y),
                pick(4, self.min.z, self.max.z),
            ));
            let here = Self { min: at, max: at };
            out = Some(out.map_or(here, |so_far| so_far.with(&here)));
        }
        out.unwrap_or(*self)
    }

    /// Reads the bounds of a scene (`<file>.gltf#Scene0`) from disk.
    pub fn read(scene: &str) -> Option<Self> {
        let file = on_disk(scene.split('#').next().unwrap_or(scene));
        parse(&std::fs::read_to_string(file).ok()?)
    }
}

/// The bounds of every mesh's positions. The item files keep their nodes
/// unmoved, so the accessors' own limits are the scene's.
fn parse(gltf: &str) -> Option<Bounds> {
    let gltf: Value = serde_json::from_str(gltf).ok()?;
    let accessors = gltf.get("accessors")?.as_array()?;
    let corner = |accessor: &Value, key: &str| {
        let values = accessor.get(key)?.as_array()?;
        Some(Vec3::new(
            values.first()?.as_f64()? as f32,
            values.get(1)?.as_f64()? as f32,
            values.get(2)?.as_f64()? as f32,
        ))
    };
    let mut bounds: Option<Bounds> = None;
    for mesh in gltf.get("meshes")?.as_array()? {
        for primitive in mesh.get("primitives")?.as_array()? {
            let position = primitive.get("attributes")?.get("POSITION")?.as_u64()?;
            let accessor = accessors.get(position as usize)?;
            let (min, max) = (corner(accessor, "min")?, corner(accessor, "max")?);
            bounds = Some(match bounds {
                Some(so_far) => Bounds {
                    min: so_far.min.min(min),
                    max: so_far.max.max(max),
                },
                None => Bounds { min, max },
            });
        }
    }
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_limits_of_every_primitive() {
        let gltf = r#"{
            "accessors": [
                {"min": [-1.0, 0.0, -0.5], "max": [1.0, 2.0, 0.5]},
                {"count": 3},
                {"min": [-0.2, -1.0, 0.0], "max": [0.2, 0.5, 3.0]}
            ],
            "meshes": [
                {"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]},
                {"primitives": [{"attributes": {"POSITION": 2}}]}
            ]
        }"#;
        let bounds = parse(gltf).unwrap();
        assert_eq!(bounds.min, Vec3::new(-1.0, -1.0, -0.5));
        assert_eq!(bounds.max, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(bounds.centre(), Vec3::new(0.0, 0.5, 1.25));
    }
}
