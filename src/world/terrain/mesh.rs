/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Render mesh for one terrain chunk.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::heightmap::Heightmap;

/// World-space metres covered by one repeat of a tiling texture (UV 0..1).
pub const UV_TILE_METRES: f32 = 4.0;

/// Builds the mesh for the chunk whose first sample is (`col0`, `row0`) and
/// that spans `cells` cells per side. Vertex positions are relative to the
/// chunk's own origin, the world position of that first sample in XZ.
///
/// Edge vertices read the same global samples as the neighbouring chunk and
/// normals come from the global grid, so seams are watertight and smooth.
pub fn build_chunk_mesh(heightmap: &Heightmap, col0: usize, row0: usize, cells: usize) -> Mesh {
    let side = cells + 1;
    let base = heightmap.sample_position(col0, row0).with_y(0.0);

    let mut positions = Vec::with_capacity(side * side);
    let mut normals = Vec::with_capacity(side * side);
    let mut uvs = Vec::with_capacity(side * side);
    for row in row0..row0 + side {
        for col in col0..col0 + side {
            let world = heightmap.sample_position(col, row);
            positions.push((world - base).to_array());
            normals.push(heightmap.sample_normal(col, row).to_array());
            // UVs are continuous in world space so tiling textures line up
            // across chunk seams.
            uvs.push([world.x / UV_TILE_METRES, world.z / UV_TILE_METRES]);
        }
    }

    let index = |col: usize, row: usize| (row * side + col) as u32;
    let mut indices = Vec::with_capacity(cells * cells * 6);
    for row in 0..cells {
        for col in 0..cells {
            let v00 = index(col, row);
            let v01 = index(col + 1, row); // x1, z0
            let v10 = index(col, row + 1); // x0, z1
            let v11 = index(col + 1, row + 1);
            // Same split and counter-clockwise (from above) winding as parry's
            // heightfield triangles.
            indices.extend_from_slice(&[v00, v10, v01, v10, v11, v01]);
        }
    }

    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices));

    // Tangents are needed once the terrain gets normal-mapped textures.
    mesh.with_generated_tangents()
        .expect("terrain mesh has positions, normals and UVs")
}
