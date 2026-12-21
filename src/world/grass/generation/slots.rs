/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Blade slots and the shared patch meshes that carry them.
//!
//! Slot *i* sits at the *i*-th point of the R2 low-discrepancy sequence
//! (Roberts, 2018) in the unit square. Every prefix of R2 is evenly spread,
//! so drawing the first *k* slots is a uniform thinning, and a mesh with
//! fewer slots is a prefix of one with more. The LOD meshes are built that
//! way: a blade keeps its slot, place and shape when its patch changes LOD.
//!
//! The meshes hold no blade data, only where each slot sits and where each
//! vertex sits along its blade; the vertex shader builds the blade.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// Plastic number, the 2D generalisation of the golden ratio.
const PLASTIC: f64 = 1.324_717_957_244_746;

/// Slot `index` of the R2 sequence in the unit square.
pub fn r2(index: u32) -> Vec2 {
    let a1 = 1.0 / PLASTIC;
    let a2 = 1.0 / (PLASTIC * PLASTIC);
    let i = f64::from(index);
    Vec2::new((0.5 + a1 * i).fract() as f32, (0.5 + a2 * i).fract() as f32)
}

/// One of the 8 symmetries of the square (bit 0 mirrors u, bit 1 mirrors v,
/// bit 2 swaps them), then a toroidal offset. Both keep a point set evenly
/// spread, so every patch gets its own arrangement of the same slots. Same
/// as `place_slot` in `shaders/grass/recipe.wesl`.
pub fn place_slot(slot: Vec2, symmetry: u32, offset: Vec2) -> Vec2 {
    let mut p = slot;
    if symmetry & 4 != 0 {
        p = p.yx();
    }
    if symmetry & 1 != 0 {
        p.x = 1.0 - p.x;
    }
    if symmetry & 2 != 0 {
        p.y = 1.0 - p.y;
    }
    (p + offset).fract()
}

/// Vertices per blade at each LOD: pairs of vertices across the width at
/// evenly spaced heights, then a single tip.
#[cfg_attr(not(test), expect(dead_code, reason = "used by the grass LOD"))]
pub const LOD_VERTICES: [u32; 3] = [15, 7, 3];

/// Builds a patch mesh with `slots` blades of `vertices` vertices each.
///
/// - `POSITION` is (slot u, slot v, slot index). The index is exact in f32
///   up to 2^24 slots.
/// - `UV_0` is (t, side): t runs 0 at the root to 1 at the tip, side is -1
///   or +1 across the width and 0 at the tip.
///
/// No normals: the vertex shader computes them.
pub fn patch_mesh(slots: u32, vertices: u32) -> Mesh {
    assert!(
        vertices % 2 == 1 && vertices >= 3,
        "vertices must be 2n + 1"
    );
    let levels = (vertices - 1) / 2;
    let count = (slots * vertices) as usize;
    let mut positions = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    let triangles_per_blade = 2 * (levels - 1) + 1;
    let mut indices = Vec::with_capacity((slots * triangles_per_blade * 3) as usize);

    for slot in 0..slots {
        let p = r2(slot);
        let position = [p.x, p.y, slot as f32];
        let base = slot * vertices;
        for level in 0..levels {
            let t = level as f32 / levels as f32;
            for side in [-1.0, 1.0] {
                positions.push(position);
                uvs.push([t, side]);
            }
        }
        positions.push(position);
        uvs.push([1.0, 0.0]);

        for level in 0..levels - 1 {
            let a = base + 2 * level;
            indices.extend_from_slice(&[a, a + 1, a + 2, a + 1, a + 3, a + 2]);
        }
        let last = base + 2 * (levels - 1);
        indices.extend_from_slice(&[last, last + 1, last + 2]);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Smallest distance between any two points on the unit torus.
    fn min_spacing(points: &[Vec2]) -> f32 {
        let mut best = f32::MAX;
        for (i, a) in points.iter().enumerate() {
            for b in &points[i + 1..] {
                let mut d = (*a - *b).abs();
                d = d.min(Vec2::ONE - d);
                best = best.min(d.length());
            }
        }
        best
    }

    #[test]
    fn every_prefix_is_evenly_spread() {
        // For a perfect lattice of n points the spacing is 1/sqrt(n). R2
        // keeps prefixes within a constant factor of that.
        let points: Vec<Vec2> = (0..2000).map(r2).collect();
        for n in [50, 200, 700, 2000] {
            let ratio = min_spacing(&points[..n]) * (n as f32).sqrt();
            assert!(ratio > 0.5, "prefix {n}: spacing ratio {ratio}");
        }
    }

    #[test]
    fn placement_keeps_the_spread() {
        let points: Vec<Vec2> = (0..500).map(r2).collect();
        let reference = min_spacing(&points);
        for symmetry in 0..8 {
            let placed: Vec<Vec2> = points
                .iter()
                .map(|&p| place_slot(p, symmetry, Vec2::new(0.37, 0.81)))
                .collect();
            assert!(
                placed
                    .iter()
                    .all(|p| (0.0..1.0).contains(&p.x) && (0.0..1.0).contains(&p.y))
            );
            assert!((min_spacing(&placed) - reference).abs() < 1e-4);
        }
    }

    #[test]
    fn mesh_layout() {
        for vertices in LOD_VERTICES {
            let mesh = patch_mesh(10, vertices);
            assert_eq!(mesh.count_vertices(), (10 * vertices) as usize);
            let triangles = 2 * ((vertices - 1) / 2 - 1) + 1;
            assert_eq!(mesh.indices().unwrap().len(), (10 * triangles * 3) as usize);
            let max = mesh.indices().unwrap().iter().max().unwrap();
            assert_eq!(max, (10 * vertices - 1) as usize);
        }
        // 15 vertices: 7 levels of two, then the tip.
        assert_eq!(patch_mesh(1, 15).indices().unwrap().len(), 13 * 3);
    }
}
