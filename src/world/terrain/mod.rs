/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! 512 m x 512 m rolling-hill terrain: chunked render meshes over a single
//! heightfield collider, covered by the blended PBR ground.

pub mod ground;
mod heightmap;
mod mesh;
pub mod surface;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::physics::GameLayer;

pub use heightmap::{Heightmap, HillParams};
pub use surface::{Surface, SurfaceTag};

/// Edge length of the terrain in metres.
pub const TERRAIN_SIZE: f32 = 512.0;
/// Distance between height samples in metres.
pub const SAMPLE_SPACING: f32 = 1.0;
/// Cells per chunk side. 64 m chunks give an 8 x 8 grid.
pub const CHUNK_CELLS: usize = 64;

pub(crate) const CELLS: usize = (TERRAIN_SIZE / SAMPLE_SPACING) as usize;
const CHUNKS_PER_SIDE: usize = CELLS / CHUNK_CELLS;

/// One render chunk of the terrain. Stage 03 attaches grass per chunk.
#[derive(Component, Clone, Copy, Debug)]
pub struct TerrainChunk {
    /// Chunk grid coordinate; (0, 0) is the -X, -Z corner.
    #[expect(dead_code, reason = "identifies the chunk in the inspector and logs")]
    pub coord: UVec2,
    /// World-space XZ bounds of the chunk.
    pub bounds: Rect,
}

/// Parent of all terrain chunks.
#[derive(Component, Debug)]
pub struct Terrain;

/// The single static heightfield collider covering the whole terrain.
#[derive(Component, Debug)]
pub struct TerrainCollider;

pub(super) struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        ground::build(app);
        app.add_systems(Startup, spawn_terrain);
    }
}

/// Builds the heightfield collider for a heightmap. Its local origin is the
/// centre of the map.
pub fn heightfield_collider(heightmap: &Heightmap) -> Collider {
    // Avian takes `heights[outer][inner]` with the outer index along X and the
    // inner index along Z. It flattens that row by row into parry's
    // column-major array, whose rows run along Z, so the two layouts agree.
    let side = heightmap.side();
    let heights: Vec<Vec<f32>> = (0..side)
        .map(|col| (0..side).map(|row| heightmap.sample(col, row)).collect())
        .collect();
    Collider::heightfield(heights, Vec3::new(heightmap.size(), 1.0, heightmap.size()))
}

fn spawn_terrain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ground::GroundMaterial>>,
) {
    let _span = crate::core::profile::span("world::terrain::spawn_terrain");
    let heightmap = Heightmap::generate(CELLS, SAMPLE_SPACING, HillParams::default());
    let material = ground::create(&heightmap, &mut commands, &mut images, &mut materials);

    let spacing = heightmap.spacing();
    commands
        .spawn((
            Terrain,
            Name::new("Terrain"),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|parent| {
            for cz in 0..CHUNKS_PER_SIDE {
                for cx in 0..CHUNKS_PER_SIDE {
                    let (col0, row0) = (cx * CHUNK_CELLS, cz * CHUNK_CELLS);
                    let min = heightmap.sample_position(col0, row0).xz();
                    let max = min + Vec2::splat(CHUNK_CELLS as f32 * spacing);
                    parent.spawn((
                        TerrainChunk {
                            coord: UVec2::new(cx as u32, cz as u32),
                            bounds: Rect::from_corners(min, max),
                        },
                        Name::new(format!("Terrain chunk {cx},{cz}")),
                        Mesh3d(meshes.add(mesh::build_chunk_mesh(
                            &heightmap,
                            col0,
                            row0,
                            CHUNK_CELLS,
                        ))),
                        MeshMaterial3d(material.clone()),
                        Transform::from_xyz(min.x, 0.0, min.y),
                    ));
                }
            }
        });

    commands.spawn((
        TerrainCollider,
        Name::new("Terrain collider"),
        RigidBody::Static,
        heightfield_collider(&heightmap),
        GameLayer::terrain(),
        Transform::default(),
    ));

    commands.insert_resource(heightmap);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The collider must sit exactly on `Heightmap::height_at`, which the
    /// render mesh also follows. This catches row/column or diagonal mix-ups.
    #[test]
    fn collider_matches_heightmap() {
        let heightmap = Heightmap::generate(64, 2.0, HillParams::default());
        let collider = heightfield_collider(&heightmap);
        let half = heightmap.size() * 0.5;

        let mut worst: f32 = 0.0;
        for i in 0..400 {
            // Deterministic scatter, including points near cell diagonals.
            let x = ((i * 37 % 400) as f32 / 400.0 * 2.0 - 1.0) * (half - 0.5);
            let z = ((i * 91 % 400) as f32 / 400.0 * 2.0 - 1.0) * (half - 0.5);
            let (distance, _) = collider
                .cast_ray(
                    Vec3::ZERO,
                    Quat::IDENTITY,
                    Vec3::new(x, 1000.0, z),
                    Vec3::NEG_Y,
                    2000.0,
                    true,
                )
                .expect("ray hits the terrain");
            let error = ((1000.0 - distance) - heightmap.height_at(x, z)).abs();
            worst = worst.max(error);
        }
        assert!(
            worst < 1e-3,
            "collider deviates from heightmap by {worst} m"
        );
    }

    #[test]
    fn hills_are_gentle() {
        let heightmap = Heightmap::generate(CELLS, SAMPLE_SPACING, HillParams::default());
        let steepest = (0..heightmap.side())
            .flat_map(|row| (0..heightmap.side()).map(move |col| (col, row)))
            .map(|(col, row)| heightmap.sample_normal(col, row).y.acos().to_degrees())
            .fold(0.0, f32::max);
        assert!(steepest < 35.0, "steepest slope is {steepest} degrees");
    }
}
