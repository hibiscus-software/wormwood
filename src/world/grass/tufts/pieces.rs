/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The meadow model's pieces (`assets/models/meadow/`, brought in by
//! `tools/meadow/import_meadow.py`), read into one buffer the tuft shader
//! takes its vertices from: a slot can then show any piece, chosen while
//! drawing.
//!
//! The buffer is `vec4`s. Two to a piece, in the order of
//! `recipe::Kind`: (first vertex, vertices, vertices of the first card,
//! texture layer), (height, radius, 0, 0). Then three to a vertex:
//! (position, u), (normal, v), (tangent, handedness). A piece's triangles
//! are laid out whole, the first card's first, so a prefix of its
//! vertices is the far level of detail.

use std::path::Path;

use bevy::prelude::*;
use serde::Deserialize;

use super::recipe::{Class, Kind, REED_SCALE};
use crate::core::tiered_textures::on_disk;

/// `vec4`s of the buffer to a piece, and to a vertex.
pub const PIECE_WORDS: usize = 2;
pub const VERTEX_WORDS: usize = 3;

/// What is known of one piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub first: u32,
    /// Vertices of both cards, and of the first alone.
    pub vertices: u32,
    pub first_card: u32,
    pub layer: u32,
    /// Metres, at the model's size.
    pub height: f32,
    pub radius: f32,
}

/// Every piece, and the buffer.
#[derive(Resource, Clone, Debug)]
pub struct Pieces {
    pub pieces: Vec<Piece>,
    pub data: Vec<f32>,
}

#[derive(Deserialize)]
struct Gltf {
    accessors: Vec<Accessor>,
    #[serde(rename = "bufferViews")]
    views: Vec<View>,
    buffers: Vec<Buffer>,
    meshes: Vec<GltfMesh>,
    materials: Vec<GltfMaterial>,
}

#[derive(Deserialize)]
struct Accessor {
    #[serde(rename = "bufferView")]
    view: usize,
    count: usize,
}

#[derive(Deserialize)]
struct View {
    #[serde(rename = "byteOffset", default)]
    offset: usize,
}

#[derive(Deserialize)]
struct Buffer {
    uri: String,
}

#[derive(Deserialize)]
struct GltfMesh {
    primitives: Vec<Primitive>,
}

#[derive(Deserialize)]
struct Primitive {
    attributes: Attributes,
    indices: usize,
    extras: PrimitiveExtras,
}

#[derive(Deserialize)]
struct Attributes {
    #[serde(rename = "POSITION")]
    position: usize,
    #[serde(rename = "NORMAL")]
    normal: usize,
    #[serde(rename = "TANGENT")]
    tangent: usize,
    #[serde(rename = "TEXCOORD_0")]
    uv: usize,
}

#[derive(Deserialize)]
struct PrimitiveExtras {
    first_card_indices: u32,
}

#[derive(Deserialize)]
struct GltfMaterial {
    extras: MaterialExtras,
}

#[derive(Deserialize)]
struct MaterialExtras {
    layer: u32,
}

impl Pieces {
    /// Reads every piece from the project's assets.
    pub fn load() -> Result<Self, String> {
        Self::load_from(&on_disk("models/meadow"))
    }

    pub fn load_from(folder: &Path) -> Result<Self, String> {
        let mut pieces = Vec::new();
        let mut vertices: Vec<f32> = Vec::new();
        for kind in Kind::ALL {
            let path = folder.join(format!("{}.gltf", kind.name()));
            let said = |what: String| format!("{}: {what}", path.display());
            let text = std::fs::read_to_string(&path).map_err(|e| said(e.to_string()))?;
            let gltf: Gltf = serde_json::from_str(&text).map_err(|e| said(e.to_string()))?;
            let bin = std::fs::read(folder.join(&gltf.buffers[0].uri))
                .map_err(|e| said(e.to_string()))?;
            let primitive = &gltf.meshes[0].primitives[0];
            let floats = |accessor: usize, width: usize| -> Vec<f32> {
                let a = &gltf.accessors[accessor];
                let at = gltf.views[a.view].offset;
                bin[at..at + a.count * width * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes(*b))
                    .collect()
            };
            let indices: Vec<usize> = {
                let a = &gltf.accessors[primitive.indices];
                let at = gltf.views[a.view].offset;
                bin[at..at + a.count * 2]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| usize::from(u16::from_le_bytes(*b)))
                    .collect()
            };
            let position = floats(primitive.attributes.position, 3);
            let normal = floats(primitive.attributes.normal, 3);
            let tangent = floats(primitive.attributes.tangent, 4);
            let uv = floats(primitive.attributes.uv, 2);

            let (mut height, mut radius) = (0.0f32, 0.0f32);
            let first = (vertices.len() / (4 * VERTEX_WORDS)) as u32;
            for &i in &indices {
                let p = Vec3::from_slice(&position[3 * i..]);
                height = height.max(p.y);
                radius = radius.max(p.xz().length());
                vertices.extend_from_slice(&[p.x, p.y, p.z, uv[2 * i]]);
                vertices.extend_from_slice(&normal[3 * i..3 * i + 3]);
                vertices.push(uv[2 * i + 1]);
                vertices.extend_from_slice(&tangent[4 * i..4 * i + 4]);
            }
            pieces.push(Piece {
                first,
                vertices: indices.len() as u32,
                first_card: primitive.extras.first_card_indices,
                layer: gltf.materials[0].extras.layer,
                height,
                radius,
            });
        }
        let mut data = Vec::with_capacity(pieces.len() * 4 * PIECE_WORDS + vertices.len());
        for piece in &pieces {
            data.extend_from_slice(&[
                piece.first as f32,
                piece.vertices as f32,
                piece.first_card as f32,
                piece.layer as f32,
                piece.height,
                piece.radius,
                0.0,
                0.0,
            ]);
        }
        data.extend(vertices);
        Ok(Self { pieces, data })
    }

    pub fn of(&self, kind: Kind) -> &Piece {
        &self.pieces[kind as usize]
    }

    /// The most vertices a slot of `class` can need: with both cards, or
    /// (`far`) with the first alone.
    pub fn slot_vertices(&self, class: Class, far: bool) -> u32 {
        Kind::of(class)
            .iter()
            // Far off the whole reed is drawn as one of its halves.
            .filter(|kind| !(far && **kind == Kind::TallWhole))
            .map(|kind| {
                let piece = self.of(*kind);
                if far {
                    piece.first_card
                } else {
                    piece.vertices
                }
            })
            .max()
            .unwrap_or(0)
    }

    /// The tallest and the widest a tuft of `class` stands, metres (at
    /// the largest size the recipe gives it).
    pub fn reach(&self, class: Class) -> (f32, f32) {
        let reed = if class == Class::Tall {
            REED_SCALE
        } else {
            1.0
        };
        let largest = class.scale() * 1.2 * reed;
        Kind::of(class).iter().fold((0.0f32, 0.0f32), |most, kind| {
            let piece = self.of(*kind);
            (
                most.0.max(piece.height * largest),
                most.1.max(piece.radius * largest),
            )
        })
    }
}
