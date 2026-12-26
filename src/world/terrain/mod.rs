/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The terrain of the chosen map (`world::map`): chunked render meshes,
//! covered by the blended PBR ground, over heightfield collision: one
//! heightfield on the generated map, a pool of tiles round whatever needs
//! ground on a map from data (`tiles`).

mod apron;
pub mod far;
pub mod ground;
mod heightmap;
pub mod lod;
mod mesh;
mod ribbons;
pub mod surface;
pub mod tiles;

use avian3d::prelude::*;
use bevy::{
    camera::{primitives::Aabb, visibility::NoAutoAabb},
    prelude::*,
};

use crate::{
    core::Settings,
    physics::GameLayer,
    world::{
        map::{self, FarLand, MapChoice, MapDef, SpawnPoint},
        water::Water,
    },
};

pub use heightmap::Heightmap;
#[cfg(test)]
pub use heightmap::HillParams;
pub use lod::ChunkLevels;
pub use surface::{Surface, SurfaceTag};
#[cfg(test)]
pub use tiles::HeldForGround;
pub use tiles::{CollisionObserver, TerrainTiles};

/// Cells per chunk side: 64 m chunks at the maps' 1 m spacing.
pub const CHUNK_CELLS: usize = 64;

/// One render chunk of the terrain, with its levels of detail in
/// [`ChunkLevels`]. The grass attaches its patches per chunk.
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

/// The ground's collision: the single static heightfield of the generated
/// map, or every tile of a map from data.
#[derive(Component, Debug)]
pub struct TerrainCollider;

pub(super) struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        ground::build(app);
        ribbons::build(app);
        tiles::build(app);
        far::build(app);
        app.add_systems(Startup, spawn_terrain).add_systems(
            Update,
            lod::pick_levels.run_if(resource_exists::<Heightmap>),
        );
    }
}

/// Builds the heightfield collider for a heightmap. Its local origin is the
/// centre of the map: stand it at [`Heightmap::centre`].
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

/// The lowest and the highest sample of a chunk.
fn chunk_heights(heightmap: &Heightmap, col0: usize, row0: usize) -> (f32, f32) {
    (row0..=row0 + CHUNK_CELLS)
        .flat_map(|row| (col0..=col0 + CHUNK_CELLS).map(move |col| (col, row)))
        .map(|(col, row)| heightmap.sample(col, row))
        .fold((f32::MAX, f32::MIN), |(low, high), y| {
            (low.min(y), high.max(y))
        })
}

/// The heights of the chosen map, and its definition if it is made from
/// data. A data map that cannot be read gives way to the generated one,
/// with an error in the log, so the game still starts.
fn load_map(choice: MapChoice) -> (MapChoice, Heightmap, Option<MapDef>) {
    if choice == MapChoice::Slice01 {
        match MapDef::load(choice.name()) {
            Ok((def, heightmap)) => return (choice, heightmap, Some(def)),
            Err(err) => error!("map {} not loaded ({err}); using test512", choice.name()),
        }
    }
    (MapChoice::Test512, Heightmap::test512(), None)
}

fn spawn_terrain(
    mut commands: Commands,
    settings: Res<Settings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ground::GroundMaterial>>,
    mut far_materials: ResMut<Assets<far::FarMaterial>>,
) {
    let _span = crate::core::profile::span("world::terrain::spawn_terrain");
    let (choice, heightmap, def) = load_map(MapChoice::chosen(settings.map));
    info!(
        "map {}: {} m square from {}",
        choice.name(),
        heightmap.size(),
        heightmap.origin()
    );
    // The water of a map from data; none on the generated one, nor where
    // its files cannot be read.
    let water = def.as_ref().map_or_else(Water::default, |_| {
        Water::load(&map::folder(choice.name()), choice.name(), &heightmap).unwrap_or_else(|err| {
            error!("water of {} not loaded ({err})", choice.name());
            Water::default()
        })
    });
    let material = ground::create(
        choice.name(),
        &heightmap,
        def.as_ref(),
        &water,
        &mut commands,
        &mut images,
        &mut materials,
    );

    let spacing = heightmap.spacing();
    let chunks_per_side = (heightmap.side() - 1) / CHUNK_CELLS;
    let terrain = commands
        .spawn((
            Terrain,
            Name::new("Terrain"),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|parent| {
            for cz in 0..chunks_per_side {
                for cx in 0..chunks_per_side {
                    let (col0, row0) = (cx * CHUNK_CELLS, cz * CHUNK_CELLS);
                    let min = heightmap.sample_position(col0, row0).xz();
                    let extent = CHUNK_CELLS as f32 * spacing;
                    // Every chunk starts with its coarsest mesh; the finer
                    // ones are built as the camera first comes near.
                    let coarsest = meshes.add(mesh::build_chunk_mesh(
                        &heightmap,
                        col0,
                        row0,
                        CHUNK_CELLS,
                        lod::LEVEL_STEPS[lod::COARSEST],
                    ));
                    // Bounds that hold every level, set by hand: the mesh
                    // changes and the bounds must not wait for it.
                    let (low, high) = chunk_heights(&heightmap, col0, row0);
                    parent.spawn((
                        TerrainChunk {
                            coord: UVec2::new(cx as u32, cz as u32),
                            bounds: Rect::from_corners(min, min + Vec2::splat(extent)),
                        },
                        Name::new(format!("Terrain chunk {cx},{cz}")),
                        Mesh3d(coarsest.clone()),
                        ChunkLevels::new(col0, row0, coarsest),
                        MeshMaterial3d(material.clone()),
                        Aabb::from_min_max(
                            Vec3::new(0.0, low - mesh::SKIRT_DEPTH, 0.0),
                            Vec3::new(extent, high, extent),
                        ),
                        NoAutoAabb,
                        Transform::from_xyz(min.x, 0.0, min.y),
                    ));
                }
            }
        })
        .id();
    // A map from data ends at its edge; the generated one is left as it
    // always was.
    // Beyond the apron the far land's rasters are drawn, where the map
    // has them.
    if let Some(def) = &def {
        let far = FarLand::load(choice.name(), def.offset).unwrap_or_else(|err| {
            error!("far land of {} not loaded ({err})", choice.name());
            None
        });
        apron::spawn(
            &mut commands,
            terrain,
            &heightmap,
            far.as_ref(),
            material,
            &mut meshes,
        );
        if let Some(far) = &far {
            far::spawn(
                &mut commands,
                &heightmap,
                far,
                def.spawn.xz,
                &mut meshes,
                &mut images,
                &mut far_materials,
            );
        }
    }

    // A map from data has its collision in tiles round whatever needs it
    // (it may be any size); the generated map keeps its one heightfield.
    if def.is_some() {
        tiles::spawn(&mut commands, &heightmap);
    } else {
        let centre = heightmap.centre();
        commands.spawn((
            TerrainCollider,
            Name::new("Terrain collider"),
            RigidBody::Static,
            heightfield_collider(&heightmap),
            GameLayer::terrain(),
            Transform::from_xyz(centre.x, 0.0, centre.y),
        ));
    }

    commands.insert_resource(
        def.as_ref()
            .map_or_else(SpawnPoint::default, MapDef::spawn_point),
    );
    commands.insert_resource(water);
    if let Some(def) = def {
        commands.insert_resource(def);
    }
    commands.insert_resource(choice);
    commands.insert_resource(heightmap);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worst difference between the collider, stood at the map's
    /// centre, and `Heightmap::height_at` over `count` scattered points.
    fn collider_error(heightmap: &Heightmap, collider: &Collider, count: usize) -> f32 {
        let (centre, half) = (heightmap.centre(), heightmap.size() * 0.5);
        let at = Vec3::new(centre.x, 0.0, centre.y);
        let mut worst: f32 = 0.0;
        for i in 0..count {
            // Deterministic scatter, including points near cell diagonals.
            let unit = |step: usize| ((i * step % count) as f32 / count as f32) * 2.0 - 1.0;
            let x = centre.x + unit(37) * (half - 0.5);
            let z = centre.y + unit(91) * (half - 0.5);
            let (distance, _) = collider
                .cast_ray(
                    at,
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
        worst
    }

    /// The collider must sit exactly on `Heightmap::height_at`, which the
    /// render mesh also follows. This catches row/column or diagonal mix-ups.
    #[test]
    fn collider_matches_heightmap() {
        let heightmap = Heightmap::generate(64, 2.0, HillParams::default());
        let collider = heightfield_collider(&heightmap);
        let worst = collider_error(&heightmap, &collider, 400);
        assert!(
            worst < 1e-3,
            "collider deviates from heightmap by {worst} m"
        );
    }

    /// The same on the first slice, whose square is not centred on the
    /// origin: one heightfield over all 2049 x 2049 samples. Prints what
    /// it cost to build (`cargo test collider_matches_slice01 -- --nocapture`).
    #[test]
    fn collider_matches_slice01() {
        let (_, heightmap) = crate::world::map::tests::slice01();
        let start = std::time::Instant::now();
        let collider = heightfield_collider(heightmap);
        println!(
            "slice01 heightfield collider built in {:?}",
            start.elapsed()
        );
        let worst = collider_error(heightmap, &collider, 4000);
        assert!(
            worst < 1e-3,
            "collider deviates from heightmap by {worst} m"
        );
    }

    #[test]
    fn hills_are_gentle() {
        let heightmap = Heightmap::test512();
        let steepest = (0..heightmap.side())
            .flat_map(|row| (0..heightmap.side()).map(move |col| (col, row)))
            .map(|(col, row)| heightmap.sample_normal(col, row).y.acos().to_degrees())
            .fold(0.0, f32::max);
        assert!(steepest < 35.0, "steepest slope is {steepest} degrees");
    }
}
