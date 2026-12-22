/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a frame is made of: the entities in the world, the mesh entities
//! each view holds after culling on the CPU, and their triangles.
//!
//! The counts are those of Bevy's visibility lists (`VisibleEntities` on
//! the camera, `CascadesVisibleEntities` on the sun and moon), so they are
//! after frustum, layer and range culling on the CPU and before anything
//! the GPU culls. The adapter reports no triangle counts; triangles are
//! summed from the meshes, whose sizes are noted as they are added (most
//! leave main memory once uploaded).

use std::any::TypeId;

use bevy::{
    camera::visibility::{CascadesVisibleEntities, VisibleEntities},
    ecs::entity::Entities,
    light::NotShadowCaster,
    platform::collections::HashMap,
    prelude::*,
};

use crate::{
    render::MainCamera,
    world::{grass::render::patches::GrassPatch, terrain::TerrainChunk, vegetation::render::Plant},
};

/// What a mesh entity belongs to, for the counts.
const KINDS: [&str; 4] = ["grass", "plants", "terrain", "other"];

/// Insert to have the next frame's counts logged.
#[derive(Resource, Debug)]
pub struct FrameReport;

/// Triangles of every mesh seen so far.
#[derive(Resource, Default)]
struct MeshSizes(HashMap<AssetId<Mesh>, u32>);

pub(super) fn build(app: &mut App) {
    app.init_resource::<MeshSizes>().add_systems(
        Last,
        (
            measure_meshes,
            report.run_if(resource_exists::<FrameReport>),
        )
            .chain(),
    );
}

fn measure_meshes(
    mut events: MessageReader<AssetEvent<Mesh>>,
    meshes: Res<Assets<Mesh>>,
    mut sizes: ResMut<MeshSizes>,
) {
    for event in events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(mesh) = meshes.get(*id) {
                    let corners = mesh
                        .indices()
                        .map_or_else(|| mesh.count_vertices(), |indices| indices.len());
                    sizes.0.insert(*id, (corners / 3) as u32);
                }
            }
            AssetEvent::Removed { id } => {
                sizes.0.remove(id);
            }
            _ => {}
        }
    }
}

/// A mesh entity: its mesh, whether it casts no shadow, and what marks
/// its kind.
type MeshKind = (
    &'static Mesh3d,
    Has<NotShadowCaster>,
    Has<GrassPatch>,
    Has<TerrainChunk>,
    Option<&'static ChildOf>,
);

/// Mesh entities, those of unknown size, and triangles, in all and by
/// kind (entities, triangles).
#[derive(Default)]
struct Tally {
    entities: usize,
    unsized_entities: usize,
    triangles: u64,
    kinds: [(usize, u64); KINDS.len()],
}

impl std::fmt::Display for Tally {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} meshes, {:.2} M triangles",
            self.entities,
            self.triangles as f64 / 1e6
        )?;
        if self.unsized_entities > 0 {
            write!(f, " ({} of unknown size)", self.unsized_entities)?;
        }
        for (name, (entities, triangles)) in KINDS.iter().zip(self.kinds) {
            if entities > 0 {
                write!(f, "; {name} {entities}, {:.2} M", triangles as f64 / 1e6)?;
            }
        }
        Ok(())
    }
}

fn report(
    mut commands: Commands,
    entities: &Entities,
    sizes: Res<MeshSizes>,
    cameras: Query<(Entity, &VisibleEntities), With<MainCamera>>,
    lights: Query<(&Name, &CascadesVisibleEntities)>,
    meshes: Query<MeshKind>,
    plants: Query<(), With<Plant>>,
) {
    commands.remove_resource::<FrameReport>();
    info!(
        "profile: frame: {} entities, {} with a mesh",
        entities.count_spawned(),
        meshes.iter().len()
    );
    let tally = |list: &[Entity], shadow: bool| {
        let mut tally = Tally::default();
        for (mesh, silent, grass, terrain, parent) in
            list.iter().filter_map(|entity| meshes.get(*entity).ok())
        {
            if shadow && silent {
                continue;
            }
            let kind = if grass {
                0
            } else if parent.is_some_and(|parent| plants.contains(parent.parent())) {
                1
            } else if terrain {
                2
            } else {
                3
            };
            tally.entities += 1;
            tally.kinds[kind].0 += 1;
            match sizes.0.get(&mesh.id()) {
                Some(triangles) => {
                    tally.triangles += u64::from(*triangles);
                    tally.kinds[kind].1 += u64::from(*triangles);
                }
                None => tally.unsized_entities += 1,
            }
        }
        tally
    };
    for (camera, visible) in &cameras {
        info!(
            "profile: frame: main view {}",
            tally(visible.get(TypeId::of::<Mesh3d>()), false)
        );
        for (name, cascades) in &lights {
            let Some(cascades) = cascades.entities.get(&camera) else {
                continue;
            };
            for (index, cascade) in cascades.iter().enumerate() {
                if !cascade.entities.is_empty() {
                    info!(
                        "profile: frame: {name} cascade {index} {}",
                        tally(&cascade.entities, true)
                    );
                }
            }
        }
    }
}
