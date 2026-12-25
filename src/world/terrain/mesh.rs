/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Render mesh for one terrain chunk, at one of its levels of detail.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::heightmap::Heightmap;

/// World-space metres covered by one repeat of a tiling texture (UV 0..1).
pub const UV_TILE_METRES: f32 = 4.0;

/// How far the skirt hangs below a chunk's edge, metres. It has to be
/// deeper than the most a coarse level lies off the full grid at an edge
/// (`tests::coarse_levels_stay_close`), or a crack shows between two
/// chunks at different levels.
pub const SKIRT_DEPTH: f32 = 2.0;

/// A mesh of positions, normals and UVs with tangents, for the ground
/// material. It lives in the render world only.
pub fn ground_mesh(
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
    // The ground is normal-mapped.
    .with_generated_tangents()
    .expect("ground mesh has positions, normals and UVs")
}

/// Texture coordinates of a world XZ: continuous over the world, so tiling
/// textures line up across chunk seams.
pub fn ground_uv(x: f32, z: f32) -> [f32; 2] {
    [x / UV_TILE_METRES, z / UV_TILE_METRES]
}

/// Builds the mesh for the chunk whose first sample is (`col0`, `row0`) and
/// that spans `cells` cells per side, using every `step`th sample (1 is
/// the full grid; `cells` must be a multiple of it). Vertex positions are
/// relative to the chunk's own origin, the world position of that first
/// sample in XZ.
///
/// Edge vertices read the same global samples as the neighbouring chunk and
/// normals always come from the full grid, so seams are smooth and the
/// light does not change with the level. A neighbour at another level does
/// not share every edge vertex; a skirt hanging [`SKIRT_DEPTH`] down from
/// each edge hides the cracks that leaves.
pub fn build_chunk_mesh(
    heightmap: &Heightmap,
    col0: usize,
    row0: usize,
    cells: usize,
    step: usize,
) -> Mesh {
    let quads = cells / step;
    let side = quads + 1;
    let base = heightmap.sample_position(col0, row0).with_y(0.0);

    let count = side * side + 4 * side;
    let mut positions = Vec::with_capacity(count);
    let mut normals = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    for row in 0..side {
        for col in 0..side {
            let (c, r) = (col0 + col * step, row0 + row * step);
            let world = heightmap.sample_position(c, r);
            positions.push((world - base).to_array());
            normals.push(heightmap.sample_normal(c, r).to_array());
            uvs.push(ground_uv(world.x, world.z));
        }
    }

    let index = |col: usize, row: usize| (row * side + col) as u32;
    let mut indices = Vec::with_capacity(quads * quads * 6 + 4 * quads * 6);
    for row in 0..quads {
        for col in 0..quads {
            let v00 = index(col, row);
            let v01 = index(col + 1, row); // x1, z0
            let v10 = index(col, row + 1); // x0, z1
            let v11 = index(col + 1, row + 1);
            // Same split and counter-clockwise (from above) winding as parry's
            // heightfield triangles.
            indices.extend_from_slice(&[v00, v10, v01, v10, v11, v01]);
        }
    }

    // The skirts: each edge's vertices again, lower, with the edge's own
    // normals and UVs so the strip shades like the ground above it. The
    // edges are taken so that each strip faces out of the chunk.
    let last = side - 1;
    let edges: [&dyn Fn(usize) -> u32; 4] = [
        &|i| index(i, 0),           // north, facing -Z
        &|i| index(last, i),        // east, facing +X
        &|i| index(last - i, last), // south, facing +Z
        &|i| index(0, last - i),    // west, facing -X
    ];
    for edge in edges {
        let first = positions.len() as u32;
        for i in 0..side {
            let top = edge(i) as usize;
            let [x, y, z] = positions[top];
            positions.push([x, y - SKIRT_DEPTH, z]);
            normals.push(normals[top]);
            uvs.push(uvs[top]);
        }
        for i in 0..quads {
            let (a, b) = (edge(i), edge(i + 1));
            let (low_a, low_b) = (first + i as u32, first + i as u32 + 1);
            indices.extend_from_slice(&[a, b, low_a, b, low_b, low_a]);
        }
    }

    ground_mesh(positions, normals, uvs, indices)
}

#[cfg(test)]
mod tests {
    use bevy::mesh::VertexAttributeValues;

    use super::*;
    use crate::world::terrain::HillParams;

    fn positions(mesh: &Mesh) -> Vec<Vec3> {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        positions.iter().copied().map(Vec3::from).collect()
    }

    /// Every level's top lies on the heightmap's own samples, and every
    /// skirt triangle faces out of the chunk.
    #[test]
    fn levels_lie_on_the_samples_and_skirts_face_out() {
        let heightmap = Heightmap::generate(64, 1.0, HillParams::default());
        let origin = heightmap.origin();
        for step in [1, 2, 4, 8] {
            let mesh = build_chunk_mesh(&heightmap, 16, 32, 32, step);
            let side = 32 / step + 1;
            let points = positions(&mesh);
            assert_eq!(points.len(), side * side + 4 * side);
            for p in &points[..side * side] {
                let world = Vec2::new(origin.x + 16.0 + p.x, origin.y + 32.0 + p.z);
                assert!((p.y - heightmap.height_at(world.x, world.y)).abs() < 1e-4);
            }
            let Some(Indices::U32(indices)) = mesh.indices() else {
                panic!("no indices");
            };
            let centre = Vec3::new(16.0, 0.0, 16.0);
            let top = (side - 1) * (side - 1) * 6;
            assert_eq!(indices.len(), top + 4 * (side - 1) * 6);
            for triangle in indices[..top].chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| points[triangle[i] as usize]);
                assert!((b - a).cross(c - a).y > 0.0, "the ground faces up");
            }
            for triangle in indices[top..].chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| points[triangle[i] as usize]);
                let normal = (b - a).cross(c - a);
                let out = ((a + b + c) / 3.0 - centre).with_y(0.0);
                assert!(normal.dot(out) > 0.0, "a skirt faces into its chunk");
                assert!(normal.y.abs() < 1e-4, "a skirt is not upright");
            }
        }
    }
}
