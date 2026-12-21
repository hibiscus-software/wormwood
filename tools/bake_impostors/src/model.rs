/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Reads the plant models `tools/gen_trees` writes: the near mesh's bark
//! and leaf primitives, out of the binary glTF.

use std::{fs, path::Path};

use glam::{Vec2, Vec3};
use serde_json::Value;

/// One primitive of the near mesh.
pub struct Primitive {
    /// The surface it wears, from its material's name (`bark:<set>` or
    /// `leaf:<set>`).
    pub leaf: bool,
    pub set: String,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    /// Vertex colour, red: the share of the sky's light that gets here.
    pub sky: Vec<f32>,
    pub indices: Vec<u32>,
}

pub struct Model {
    pub primitives: Vec<Primitive>,
}

fn chunk<'a>(bytes: &'a [u8], at: &mut usize, kind: &[u8; 4]) -> Result<&'a [u8], String> {
    let header = bytes.get(*at..*at + 8).ok_or("truncated chunk header")?;
    let length = u32::from_le_bytes(header[0..4].try_into().unwrap()) as usize;
    if &header[4..8] != kind {
        return Err(format!(
            "expected a {} chunk",
            String::from_utf8_lossy(kind)
        ));
    }
    let data = bytes
        .get(*at + 8..*at + 8 + length)
        .ok_or("truncated chunk")?;
    *at += 8 + length;
    Ok(data)
}

struct Document<'a> {
    json: Value,
    bin: &'a [u8],
}

impl Document<'_> {
    /// The bytes of an accessor and its element count.
    fn accessor(&self, index: &Value) -> Result<(&[u8], usize), String> {
        let accessor = &self.json["accessors"][index.as_u64().ok_or("no accessor")? as usize];
        let view = &self.json["bufferViews"][accessor["bufferView"]
            .as_u64()
            .ok_or("accessor without a view")?
            as usize];
        let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize
            + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        let length = view["byteLength"].as_u64().ok_or("view without a length")? as usize;
        let count = accessor["count"]
            .as_u64()
            .ok_or("accessor without a count")? as usize;
        let bytes = self
            .bin
            .get(offset..offset + length)
            .ok_or("view outside the buffer")?;
        Ok((bytes, count))
    }

    fn floats(&self, index: &Value, width: usize) -> Result<Vec<f32>, String> {
        let (bytes, count) = self.accessor(index)?;
        if bytes.len() < count * width * 4 {
            return Err("float accessor is short".into());
        }
        Ok(bytes[..count * width * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect())
    }
}

impl Model {
    pub fn load(path: &Path) -> Result<Model, String> {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Model, String> {
        if bytes.len() < 12 || &bytes[0..4] != b"glTF" {
            return Err("not a binary glTF".into());
        }
        let mut at = 12;
        let json = chunk(bytes, &mut at, b"JSON")?;
        let bin = chunk(bytes, &mut at, b"BIN\0")?;
        let document = Document {
            json: serde_json::from_slice(json).map_err(|e| e.to_string())?,
            bin,
        };
        let json = &document.json;
        let node = json["nodes"]
            .as_array()
            .and_then(|nodes| nodes.iter().find(|n| n["name"] == "near"))
            .ok_or("no `near` node")?;
        let mesh = &json["meshes"][node["mesh"].as_u64().ok_or("node without a mesh")? as usize];
        let mut primitives = Vec::new();
        for primitive in mesh["primitives"]
            .as_array()
            .ok_or("mesh without primitives")?
        {
            let material =
                &json["materials"][primitive["material"].as_u64().ok_or("no material")? as usize];
            let name = material["name"].as_str().unwrap_or("");
            let (kind, set) = name.split_once(':').ok_or("material name without a set")?;
            let attributes = &primitive["attributes"];
            let vec3s = |name: &str| -> Result<Vec<Vec3>, String> {
                Ok(document
                    .floats(&attributes[name], 3)?
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|p| Vec3::new(p[0], p[1], p[2]))
                    .collect())
            };
            let positions = vec3s("POSITION")?;
            let normals = vec3s("NORMAL")?;
            let uvs: Vec<Vec2> = document
                .floats(&attributes["TEXCOORD_0"], 2)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| Vec2::new(p[0], p[1]))
                .collect();
            let sky: Vec<f32> = match attributes.get("COLOR_0") {
                Some(index) => {
                    let (bytes, count) = document.accessor(index)?;
                    bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .take(count)
                        .map(|c| c[0] as f32 / 255.0)
                        .collect()
                }
                None => vec![1.0; positions.len()],
            };
            let (bytes, count) = document.accessor(&primitive["indices"])?;
            let indices: Vec<u32> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .take(count)
                .map(|b| u32::from_le_bytes(*b))
                .collect();
            let vertices = positions.len();
            if normals.len() != vertices || uvs.len() != vertices || sky.len() != vertices {
                return Err("vertex attributes differ in length".into());
            }
            if indices.iter().any(|&i| i as usize >= vertices) {
                return Err("index outside the vertices".into());
            }
            primitives.push(Primitive {
                leaf: kind == "leaf",
                set: set.to_owned(),
                positions,
                normals,
                uvs,
                sky,
                indices,
            });
        }
        Ok(Model { primitives })
    }

    /// Radius about the trunk's axis and the lowest and highest point.
    pub fn extent(&self) -> (f32, f32, f32) {
        let points = self.primitives.iter().flat_map(|p| p.positions.iter());
        points.fold((0.0f32, 0.0f32, 0.0f32), |(r, low, high), p| {
            (r.max(p.x.hypot(p.z)), low.min(p.y), high.max(p.y))
        })
    }
}
