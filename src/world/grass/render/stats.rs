/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Grass statistics for budgets: how many blades the main camera sees, the
//! vertices submitted and the memory of the patch meshes.
//!
//! Blades are counted with the CPU mirror of the recipe and the thinning
//! (the same rules the shader applies), over the patches inside the main
//! camera's frustum, so the count is what is drawn, not an estimate from
//! density. Every `SAMPLE_STEP`-th slot is evaluated and the count scaled.
//! A patch partly inside the frustum counts whole.

use bevy::{camera::primitives::Aabb, camera::primitives::Frustum, prelude::*};

use super::super::generation::{
    GRASS_SEED, GrassField, PatchMeshes,
    recipe::{GroundSample, blade, blade_root},
    slots::r2,
};
use super::super::settings::GrassSettings;
use super::patches::GrassPatch;
use crate::render::MainCamera;
use crate::world::terrain::{Heightmap, ground::GroundMap};

/// Slots evaluated per counted slot.
const SAMPLE_STEP: u32 = 8;

/// Insert to log the grass statistics once (the capture run does).
#[derive(Resource, Debug, Default)]
pub struct GrassReport;

/// What the main camera's view holds.
#[derive(Clone, Copy, Debug, Default)]
pub struct GrassStats {
    pub patches: u32,
    pub blades: u64,
    pub vertices: u64,
    pub mesh_bytes: u64,
}

#[expect(
    clippy::too_many_arguments,
    reason = "reads everything a blade depends on"
)]
pub(super) fn report(
    mut commands: Commands,
    camera: Query<(&GlobalTransform, &Frustum), With<MainCamera>>,
    patches: Query<(&GrassPatch, &GlobalTransform, &Aabb)>,
    settings: Res<GrassSettings>,
    field: Res<GrassField>,
    map: Res<GroundMap>,
    heightmap: Res<Heightmap>,
    meshes: Res<PatchMeshes>,
) {
    commands.remove_resource::<GrassReport>();
    let Ok((camera, frustum)) = camera.single() else {
        return;
    };
    let eye = camera.translation();
    let full = settings.slots();
    let mut stats = GrassStats {
        mesh_bytes: meshes.bytes(),
        ..default()
    };
    for (patch, transform, aabb) in &patches {
        if !patch.shown || !frustum.intersects_obb(aabb, &transform.affine(), true, true) {
            continue;
        }
        let (slots, vertices) = patch.mesh;
        stats.patches += 1;
        stats.vertices += u64::from(slots) * u64::from(vertices);
        for index in (0..slots).step_by(SAMPLE_STEP as usize) {
            let root = blade_root(
                patch.coord,
                r2(index),
                index,
                full,
                field.grid.origin,
                GRASS_SEED,
            );
            let base = Vec3::new(
                root.xz.x,
                heightmap.height_at(root.xz.x, root.xz.y),
                root.xz.y,
            );
            let rank = (index as f32 + 0.5) / full as f32;
            let lod = GrassSettings::presence(rank, settings.fraction(base.distance(eye)));
            if lod <= 0.0 {
                continue;
            }
            let cell = map.cell_at(root.xz.x, root.xz.y);
            let ground = GroundSample {
                coverage: cell.coverage,
                trampled: cell.trampled,
                dead: cell.dead,
            };
            if blade(&root, ground).presence > 0.0 {
                stats.blades += u64::from(SAMPLE_STEP);
            }
        }
    }
    info!(
        "grass: {} blades in view, {} patches, {:.1} M vertices submitted, patch meshes {:.1} MiB \
         ({} slots per patch at full density)",
        stats.blades,
        stats.patches,
        stats.vertices as f64 / 1e6,
        stats.mesh_bytes as f64 / (1024.0 * 1024.0),
        full,
    );
}
