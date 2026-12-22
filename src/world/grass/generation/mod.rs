/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Blade generation: the deterministic recipe that turns a patch slot into a
//! blade, and the data the GPU evaluates it from.
//!
//! Nothing per blade is stored. The GPU runs the recipe while drawing
//! (`shaders/grass/recipe.wesl`); this module provides its inputs: the
//! shared slot meshes, the heightfield texture, the patch grid. The ground
//! map texture (coverage) comes from `terrain::ground`. Since there is no
//! generation step, there is nothing to wait for or hitch on when patches
//! come into range.

pub mod hash;
pub mod layout;
pub mod recipe;
pub mod slots;

use std::collections::HashMap;

use bevy::prelude::*;

use crate::world::terrain::Heightmap;
use layout::PatchGrid;

/// Seed of the grass, independent of the terrain's.
pub const GRASS_SEED: u32 = 0x6a55;

/// Inputs shared by every patch.
#[derive(Resource, Clone, Debug)]
pub struct GrassField {
    pub grid: PatchGrid,
    /// `R32Float` copy of the heightmap.
    pub heightfield: Handle<Image>,
    /// Height samples per side, and metres between them.
    pub heightfield_side: u32,
    pub heightfield_spacing: f32,
}

/// Patch meshes by (slots, vertices per blade), built when first needed.
/// Every one is a prefix of the densest, so they share slot positions.
#[derive(Resource, Default, Debug)]
pub struct PatchMeshes {
    meshes: HashMap<(u32, u32), (Handle<Mesh>, u64)>,
}

impl PatchMeshes {
    pub fn get(&mut self, slots: u32, vertices: u32, assets: &mut Assets<Mesh>) -> Handle<Mesh> {
        self.meshes
            .entry((slots, vertices))
            .or_insert_with(|| {
                let mesh = slots::patch_mesh(slots, vertices);
                let indices = mesh.indices().map_or(0, |indices| indices.len() * 4);
                let bytes = mesh.count_vertices() * mesh.get_vertex_size() as usize + indices;
                (assets.add(mesh), bytes as u64)
            })
            .0
            .clone()
    }

    /// GPU bytes of every mesh built (vertex data plus indices), recorded
    /// when built: the meshes live only in the render world.
    pub fn bytes(&self) -> u64 {
        self.meshes.values().map(|(_, bytes)| bytes).sum()
    }

    /// Drops every mesh (the slot count changed with the quality tier).
    pub fn clear(&mut self) {
        self.meshes.clear();
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<PatchMeshes>()
        .add_systems(PostStartup, setup);
}

pub(super) fn setup(
    mut commands: Commands,
    heightmap: Res<Heightmap>,
    mut images: ResMut<Assets<Image>>,
) {
    let _span = crate::core::profile::span("world::grass::generation::setup");
    commands.insert_resource(GrassField {
        grid: PatchGrid::new(&heightmap),
        heightfield: images.add(layout::heightfield_image(&heightmap)),
        heightfield_side: heightmap.side() as u32,
        heightfield_spacing: heightmap.spacing(),
    });
}
