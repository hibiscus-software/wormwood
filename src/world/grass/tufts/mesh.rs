/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The shared tuft meshes. Like the blades' (`generation::slots`), they
//! hold no plant: each vertex says which slot it belongs to and which
//! corner of the slot's piece it is, and the vertex shader fetches that
//! corner of whatever piece the recipe puts in the slot.
//!
//! - `POSITION` is (slot u, slot v, slot index): the slot's point of the
//!   R2 sequence and its number in its class.
//! - `UV_0` is (corner, class + 4 for the one-card level): the corner
//!   counts through the piece's triangles, first card first.
//!
//! A mesh with fewer slots is a prefix of one with more, so a patch whose
//! ground carries a thin stand draws only the slots that can stand there.

use std::collections::HashMap;

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};

use super::recipe::Class;
use crate::world::grass::generation::slots::r2;

/// What says which mesh a patch has: class, slots, one card or two.
pub type MeshKey = (Class, u32, bool);

pub fn tuft_mesh(class: Class, slots: u32, corners: u32, one_card: bool) -> Mesh {
    let count = (slots * corners) as usize;
    let mut positions = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    let tag = class as u32 as f32 + if one_card { 4.0 } else { 0.0 };
    for slot in 0..slots {
        let p = r2(slot);
        for corner in 0..corners {
            positions.push([p.x, p.y, slot as f32]);
            uvs.push([corner as f32, tag]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
}

/// Tuft meshes by key, built when first needed.
#[derive(Resource, Default, Debug)]
pub struct TuftMeshes {
    meshes: HashMap<MeshKey, Handle<Mesh>>,
}

impl TuftMeshes {
    pub fn get(&mut self, key: MeshKey, corners: u32, assets: &mut Assets<Mesh>) -> Handle<Mesh> {
        self.meshes
            .entry(key)
            .or_insert_with(|| assets.add(tuft_mesh(key.0, key.1, corners, key.2)))
            .clone()
    }

    /// Drops every mesh (the slot counts changed with the tier).
    pub fn clear(&mut self) {
        self.meshes.clear();
    }
}
