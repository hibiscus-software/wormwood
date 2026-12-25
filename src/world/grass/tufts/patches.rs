/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tuft patches: 16 m squares under each terrain chunk, one entity for
//! each class that stands anywhere in the square, all drawing the one
//! tuft material with one of the shared meshes.
//!
//! Each frame every patch is placed against the main camera: hidden past
//! its class's range, with as many slots as its thickest place can fill
//! at that distance, one card to a tuft from far off, and casting shadows
//! only near.

use bevy::{
    camera::{primitives::Aabb, visibility::NoAutoAabb},
    light::{NotShadowCaster, TransmittedShadowReceiver},
    prelude::*,
};

use super::{
    TuftMaterialHandle,
    field::TuftField,
    mesh::TuftMeshes,
    pieces::Pieces,
    recipe::{Class, TUFT_PATCH, max_shift},
    settings::TuftSettings,
};
use crate::render::{MainCamera, ShadowReach};
use crate::world::map::SpawnPoint;
use crate::world::terrain::{Heightmap, TerrainChunk};

/// One class of one tuft patch.
#[derive(Component, Debug)]
pub struct TuftPatch {
    pub class: Class,
    /// World bounds of everything it can draw.
    pub world_min: Vec3,
    pub world_max: Vec3,
    /// The largest share of the class's stand anywhere in the patch.
    pub most: f32,
    /// The mesh it has: (slots, one card), none yet.
    pub mesh: Option<(u32, bool)>,
    pub casts_shadows: Option<bool>,
    pub shown: bool,
}

impl TuftPatch {
    pub fn distance(&self, point: Vec3) -> f32 {
        point.clamp(self.world_min, self.world_max).distance(point)
    }
}

/// A terrain chunk whose tuft patches are there.
#[derive(Component, Clone, Copy, Debug)]
pub struct Tufted;

/// A chunk gets its patches when the camera is within the tufts' range
/// and this of it, and loses them at twice this beyond, metres.
const CHUNK_MARGIN: f32 = 16.0;

/// Lowest and highest terrain sample in a world rectangle.
fn height_range(heightmap: &Heightmap, min: Vec2, max: Vec2) -> (f32, f32) {
    let origin = heightmap.origin();
    let last = heightmap.side() - 1;
    let index = |v: f32, start: f32, up: bool| {
        let at = (v - start) / heightmap.spacing();
        ((if up { at.ceil() } else { at.floor() }).max(0.0) as usize).min(last)
    };
    let (c0, c1) = (index(min.x, origin.x, false), index(max.x, origin.x, true));
    let (r0, r1) = (index(min.y, origin.y, false), index(max.y, origin.y, true));
    let mut range = (f32::MAX, f32::MIN);
    for row in r0..=r1 {
        for col in c0..=c1 {
            let h = heightmap.sample(col, row);
            range = (range.0.min(h), range.1.max(h));
        }
    }
    range
}

/// The patches whose corner lies in a chunk: their grid coordinate and
/// world corner.
fn patches_in(origin: Vec2, bounds: Rect) -> impl Iterator<Item = (UVec2, Vec2)> {
    let lo = ((bounds.min - origin) / TUFT_PATCH).round().as_uvec2();
    let hi = ((bounds.max - origin) / TUFT_PATCH).round().as_uvec2();
    (lo.y..hi.y).flat_map(move |z| {
        (lo.x..hi.x).map(move |x| {
            let patch = UVec2::new(x, z);
            (patch, origin + patch.as_vec2() * TUFT_PATCH)
        })
    })
}

fn spawn(
    commands: &mut Commands,
    (entity, chunk, chunk_transform): (Entity, &TerrainChunk, &Transform),
    field: &TuftField,
    heightmap: &Heightmap,
    pieces: &Pieces,
    settings: &TuftSettings,
    material: &TuftMaterialHandle,
) {
    commands
        .entity(entity)
        .insert(Tufted)
        .with_children(|parent| {
            for (_, corner) in patches_in(heightmap.origin(), chunk.bounds) {
                for class in Class::ALL {
                    let (tall, wide) = pieces.reach(class);
                    let out = max_shift(settings.slots(class));
                    // The field's texels the slots can stand in.
                    let most = field.most_in(
                        corner - Vec2::splat(out),
                        corner + Vec2::splat(TUFT_PATCH + out),
                    )[class as usize];
                    if most <= 0.0 {
                        continue;
                    }
                    let out = out + wide;
                    let (lo, hi) = height_range(
                        heightmap,
                        corner - Vec2::splat(out),
                        corner + Vec2::splat(TUFT_PATCH + out),
                    );
                    let min = Vec3::new(-out, lo, -out);
                    let max = Vec3::new(TUFT_PATCH + out, hi + tall, TUFT_PATCH + out);
                    let at = Vec3::new(corner.x, 0.0, corner.y);
                    let local = corner - chunk_transform.translation.xz();
                    parent.spawn((
                        TuftPatch {
                            class,
                            world_min: min + at,
                            world_max: max + at,
                            most,
                            mesh: None,
                            casts_shadows: None,
                            shown: false,
                        },
                        MeshMaterial3d(material.0.clone()),
                        Transform::from_xyz(local.x, 0.0, local.y),
                        Aabb::from_min_max(min, max),
                        NoAutoAabb,
                        TransmittedShadowReceiver,
                        Visibility::Hidden,
                    ));
                }
            }
        });
}

/// What `keep` reads of a chunk.
type Chunk = (
    Entity,
    &'static TerrainChunk,
    &'static Transform,
    Has<Tufted>,
    Option<&'static Children>,
);

/// Keeps patches under the chunks the tufts can reach from the camera
/// (from the spawn point before there is one) and nowhere else.
#[expect(clippy::too_many_arguments, reason = "what a patch is made from")]
pub fn keep(
    mut commands: Commands,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    spawn_point: Option<Res<SpawnPoint>>,
    settings: Res<TuftSettings>,
    field: Res<TuftField>,
    heightmap: Res<Heightmap>,
    pieces: Res<Pieces>,
    material: Res<TuftMaterialHandle>,
    chunks: Query<Chunk>,
    patches: Query<(), With<TuftPatch>>,
) {
    let eye = match (camera.single(), spawn_point) {
        (Ok(camera), _) => camera.translation().xz(),
        (Err(_), Some(spawn_point)) => spawn_point.0,
        (Err(_), None) => return,
    };
    let far = settings.furthest();
    for (entity, chunk, transform, tufted, children) in &chunks {
        let bounds = chunk.bounds;
        let distance = eye.clamp(bounds.min, bounds.max).distance(eye);
        if !tufted && distance < far + CHUNK_MARGIN {
            spawn(
                &mut commands,
                (entity, chunk, transform),
                &field,
                &heightmap,
                &pieces,
                &settings,
                &material,
            );
        } else if tufted && (distance > far + 2.0 * CHUNK_MARGIN || settings.is_changed()) {
            // A new tier has other slot counts, and so other bounds.
            for child in children.into_iter().flatten() {
                if patches.contains(*child) {
                    commands.entity(*child).despawn();
                }
            }
            commands.entity(entity).remove::<Tufted>();
        }
    }
}

/// Places every patch against the camera: shown or hidden, mesh, shadows.
pub fn place(
    mut commands: Commands,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    settings: Res<TuftSettings>,
    pieces: Res<Pieces>,
    mut meshes: ResMut<TuftMeshes>,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut patches: Query<(Entity, &mut TuftPatch, &mut Visibility)>,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let eye = camera.translation();
    for (entity, mut patch, mut visibility) in &mut patches {
        let class = patch.class;
        let distance = patch.distance(eye);
        let slots = settings.lod_slots(class, patch.most, distance);
        let shown = distance < settings.range[class as usize] && slots > 0;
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
        let key = (slots, settings.one_card(class, distance));
        if Some(key) != patch.mesh {
            patch.mesh = Some(key);
            let corners = pieces.slot_vertices(class, key.1);
            commands.entity(entity).insert(Mesh3d(meshes.get(
                (class, key.0, key.1),
                corners,
                &mut mesh_assets,
            )));
        }
        let casts = distance < settings.shadow_distance;
        if Some(casts) != patch.casts_shadows {
            patch.casts_shadows = Some(casts);
            if casts {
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
