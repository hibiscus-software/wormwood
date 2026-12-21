/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Writes binary glTF 2.0: one node per level of detail, each a mesh with a
//! bark and a leaf primitive, plus the plant's measurements in the scene
//! `extras`. The wind attributes are the custom attributes `_WIND`,
//! `_PIVOT` and `_LEAF`; the vertex colour holds the crown's shade (see
//! `mesh`).

use glam::Vec3;
use serde_json::{Value, json};

use crate::mesh::MeshData;

pub struct LodMeshes {
    pub name: &'static str,
    pub wood: MeshData,
    pub leaves: MeshData,
}

struct Builder {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
const UNSIGNED_BYTE: u32 = 5121;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

impl Builder {
    fn view(&mut self, bytes: &[u8], target: u32) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        self.views.push(json!({
            "buffer": 0, "byteOffset": offset, "byteLength": bytes.len(), "target": target,
        }));
        self.views.len() - 1
    }

    fn floats(&mut self, data: &[f32], kind: &str, bounds: Option<(Vec3, Vec3)>) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_le_bytes()).collect();
        let view = self.view(&bytes, ARRAY_BUFFER);
        let width = match kind {
            "VEC2" => 2,
            "VEC3" => 3,
            _ => 4,
        };
        let mut accessor = json!({
            "bufferView": view, "componentType": FLOAT, "count": data.len() / width, "type": kind,
        });
        if let Some((min, max)) = bounds {
            accessor["min"] = json!(min.to_array());
            accessor["max"] = json!(max.to_array());
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    /// Colours, as normalised bytes.
    fn colors(&mut self, data: &[[u8; 4]]) -> usize {
        let bytes: Vec<u8> = data.iter().flatten().copied().collect();
        let view = self.view(&bytes, ARRAY_BUFFER);
        self.accessors.push(json!({
            "bufferView": view, "componentType": UNSIGNED_BYTE, "normalized": true,
            "count": data.len(), "type": "VEC4",
        }));
        self.accessors.len() - 1
    }

    fn indices(&mut self, data: &[u32]) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|i| i.to_le_bytes()).collect();
        let view = self.view(&bytes, ELEMENT_ARRAY_BUFFER);
        self.accessors.push(json!({
            "bufferView": view, "componentType": UNSIGNED_INT, "count": data.len(), "type": "SCALAR",
        }));
        self.accessors.len() - 1
    }

    fn primitive(&mut self, mesh: &MeshData, material: usize) -> Value {
        let (min, max) = mesh.positions.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(min, max), p| (min.min(*p), max.max(*p)),
        );
        let flat3 = |v: &[Vec3]| v.iter().flat_map(|p| p.to_array()).collect::<Vec<f32>>();
        let flat4 = |v: &[[f32; 4]]| v.iter().flatten().copied().collect::<Vec<f32>>();
        let uvs: Vec<f32> = mesh.uvs.iter().flat_map(|p| p.to_array()).collect();
        json!({
            "attributes": {
                "POSITION": self.floats(&flat3(&mesh.positions), "VEC3", Some((min, max))),
                "NORMAL": self.floats(&flat3(&mesh.normals), "VEC3", None),
                "TANGENT": self.floats(&flat4(&mesh.tangents), "VEC4", None),
                "TEXCOORD_0": self.floats(&uvs, "VEC2", None),
                "COLOR_0": self.colors(&mesh.colors),
                "_WIND": self.floats(&flat4(&mesh.wind), "VEC4", None),
                "_PIVOT": self.floats(&flat4(&mesh.pivot), "VEC4", None),
                "_LEAF": self.floats(&flat4(&mesh.leaf), "VEC4", None),
            },
            "indices": self.indices(&mesh.indices),
            "material": material,
            "mode": 4,
        })
    }
}

/// `bark` and `leaf` name the texture sets; `extras` is stored on the scene.
pub fn write(lods: &[LodMeshes], bark: &str, leaf: &str, extras: Value) -> Vec<u8> {
    let mut b = Builder {
        bin: Vec::new(),
        views: Vec::new(),
        accessors: Vec::new(),
    };
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    for lod in lods {
        let mut primitives = Vec::new();
        if !lod.wood.indices.is_empty() {
            primitives.push(b.primitive(&lod.wood, 0));
        }
        if !lod.leaves.indices.is_empty() {
            primitives.push(b.primitive(&lod.leaves, 1));
        }
        meshes.push(json!({ "name": lod.name, "primitives": primitives }));
        nodes.push(json!({ "name": lod.name, "mesh": meshes.len() - 1 }));
    }
    while !b.bin.len().is_multiple_of(4) {
        b.bin.push(0);
    }
    let document = json!({
        "asset": { "version": "2.0", "generator": "wormwood gen_trees" },
        "scene": 0,
        "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>(), "extras": extras }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": [
            { "name": format!("bark:{bark}"), "pbrMetallicRoughness": { "metallicFactor": 0.0 } },
            {
                "name": format!("leaf:{leaf}"),
                "pbrMetallicRoughness": { "metallicFactor": 0.0 },
                "doubleSided": true,
                "alphaMode": "MASK",
                "alphaCutoff": 0.5,
            },
        ],
        "buffers": [{ "byteLength": b.bin.len() }],
        "bufferViews": b.views,
        "accessors": b.accessors,
    });
    let mut text = serde_json::to_vec(&document).expect("glTF document serialises");
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }

    let total = 12 + 8 + text.len() + 8 + b.bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(b.bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&b.bin);
    out
}
