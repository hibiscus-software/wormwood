/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Grass patches: 4 m x 4 m entities under each terrain chunk, all drawing
//! one shared material with one of the shared slot meshes. Bevy culls them
//! against the view by their hand-set bounds and batches them together.
//!
//! Each frame every patch is placed against the main camera: out of range
//! patches are hidden, patches near enough cast shadows, and the mesh
//! follows the distance (fewer slots as the grass thins, fewer vertices per
//! blade as blades get smaller). A patch's distance is that of its nearest
//! point, where the thinning is least, so every slot that is drawn anywhere
//! in the patch is in its mesh.

use bevy::{
    camera::visibility::NoAutoAabb,
    light::{NotShadowCaster, TransmittedShadowReceiver},
    prelude::*,
};

use super::super::generation::{GrassField, PatchMeshes};
use super::super::settings::GrassSettings;
use super::GrassMaterialHandle;
use crate::render::{MainCamera, ShadowReach};
use crate::world::map::SpawnPoint;
use crate::world::terrain::{Heightmap, TerrainChunk};

/// Set to `0` to stop the grass casting shadows, to measure what its
/// shadows cost (docs/decisions/0018-performance.md).
const SHADOWS_ENV_VAR: &str = "WORMWOOD_DEBUG_GRASS_SHADOWS";

fn shadows_off() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var(SHADOWS_ENV_VAR).is_ok_and(|v| v.trim() == "0"))
}

/// One grass patch.
#[derive(Component, Debug)]
pub struct GrassPatch {
    /// Patch grid coordinate.
    pub coord: UVec2,
    /// World bounds of everything the patch can draw.
    pub world_min: Vec3,
    pub world_max: Vec3,
    /// The mesh it has now: (slots, vertices per blade), (0, 0) for none.
    pub mesh: (u32, u32),
    /// Whether it casts shadows; none until it has been placed against
    /// the camera with the settings as they are.
    pub casts_shadows: Option<bool>,
    pub shown: bool,
}

impl GrassPatch {
    /// Distance from `point` to the nearest point of the patch's bounds.
    pub fn distance(&self, point: Vec3) -> f32 {
        point.clamp(self.world_min, self.world_max).distance(point)
    }
}

/// A terrain chunk whose grass patches are there.
#[derive(Component, Clone, Copy, Debug)]
pub struct Grassed;

/// A chunk gets its patches when the camera is within the grass's range
/// and this of it, and loses them at twice this beyond, metres.
const CHUNK_MARGIN: f32 = 12.0;

/// Spawns a chunk's patches, hidden, as its children.
fn spawn(
    commands: &mut Commands,
    (entity, chunk, chunk_transform): (Entity, &TerrainChunk, &Transform),
    field: &GrassField,
    heightmap: &Heightmap,
    material: &GrassMaterialHandle,
) {
    commands
        .entity(entity)
        .insert(Grassed)
        .with_children(|parent| {
            for patch in field.grid.patches_in(chunk.bounds) {
                let corner = field.grid.corner(patch);
                let aabb = field.grid.local_aabb(heightmap, patch);
                let local = corner - chunk_transform.translation.xz();
                let world_min = Vec3::from(aabb.min()) + Vec3::new(corner.x, 0.0, corner.y);
                let world_max = Vec3::from(aabb.max()) + Vec3::new(corner.x, 0.0, corner.y);
                parent.spawn((
                    GrassPatch {
                        coord: patch,
                        world_min,
                        world_max,
                        mesh: (0, 0),
                        casts_shadows: None,
                        shown: false,
                    },
                    MeshMaterial3d(material.0.clone()),
                    Transform::from_xyz(local.x, 0.0, local.y),
                    aabb,
                    NoAutoAabb,
                    TransmittedShadowReceiver,
                    Visibility::Hidden,
                ));
            }
        });
}

/// What `keep` reads of a chunk.
type Chunk = (
    Entity,
    &'static TerrainChunk,
    &'static Transform,
    Has<Grassed>,
    Option<&'static Children>,
);

/// Keeps patches under the chunks the grass can reach from the camera
/// (from the spawn point before there is one) and nowhere else: a map of
/// four square kilometres has a quarter of a million of them.
#[expect(clippy::too_many_arguments, reason = "what a patch is made from")]
pub fn keep(
    mut commands: Commands,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    spawn_point: Option<Res<SpawnPoint>>,
    settings: Res<GrassSettings>,
    field: Res<GrassField>,
    heightmap: Res<Heightmap>,
    material: Res<GrassMaterialHandle>,
    chunks: Query<Chunk>,
    patches: Query<(), With<GrassPatch>>,
) {
    let eye = match (camera.single(), spawn_point) {
        (Ok(camera), _) => camera.translation().xz(),
        (Err(_), Some(spawn_point)) => spawn_point.0,
        (Err(_), None) => return,
    };
    let far = settings.distance;
    for (entity, chunk, transform, grassed, children) in &chunks {
        let bounds = chunk.bounds;
        let distance = eye.clamp(bounds.min, bounds.max).distance(eye);
        if !grassed && distance < far + CHUNK_MARGIN {
            spawn(
                &mut commands,
                (entity, chunk, transform),
                &field,
                &heightmap,
                &material,
            );
        } else if grassed && distance > far + 2.0 * CHUNK_MARGIN {
            for child in children.into_iter().flatten() {
                if patches.contains(*child) {
                    commands.entity(*child).despawn();
                }
            }
            commands.entity(entity).remove::<Grassed>();
        }
    }
}

/// Places every patch against the camera: shown or hidden, mesh, shadows.
pub fn place(
    commands: &mut Commands,
    patches: &mut Query<(Entity, &mut GrassPatch, &mut Visibility)>,
    camera: Vec3,
    settings: &GrassSettings,
    meshes: &mut PatchMeshes,
    mesh_assets: &mut Assets<Mesh>,
    far: f32,
) {
    for (entity, mut patch, mut visibility) in patches {
        let distance = patch.distance(camera);
        let shown = distance < far;
        if shown != patch.shown {
            patch.shown = shown;
            *visibility = if shown {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        if !shown {
            continue;
        }

        // The smallest mesh holding every slot still drawn anywhere in the
        // patch, with fewer vertices per blade as blades get smaller.
        let key = (
            settings.lod_slots(distance),
            settings.lod_vertices(distance),
        );
        if key != patch.mesh {
            patch.mesh = key;
            commands
                .entity(entity)
                .insert(Mesh3d(meshes.get(key.0, key.1, mesh_assets)));
        }

        let casts = distance < settings.shadow_distance && !shadows_off();
        if Some(casts) != patch.casts_shadows {
            patch.casts_shadows = Some(casts);
            if casts {
                // Its blades shadow only the ground about them: the far
                // cascades leave them out.
                commands
                    .entity(entity)
                    .remove::<NotShadowCaster>()
                    .insert(ShadowReach(settings.shadow_distance));
            } else {
                commands.entity(entity).insert(NotShadowCaster);
            }
        }
    }
}

/// Forgets every patch's mesh and shadows, so `place` gives each new ones
/// (the slot count and the shadow range changed).
pub fn reset_meshes(patches: &mut Query<(Entity, &mut GrassPatch, &mut Visibility)>) {
    for (_, mut patch, _) in patches {
        patch.mesh = (0, 0);
        patch.casts_shadows = None;
    }
}
