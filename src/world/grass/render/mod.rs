/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Grass rendering: the shared material, the patches that draw it and the
//! per-frame data (camera, wind) the blades read.

pub mod material;
pub mod patches;
pub mod textures;

use bevy::{
    asset::RenderAssetUsages, pbr::MaterialPlugin, prelude::*, render::storage::ShaderBuffer,
};

use super::generation::{GRASS_SEED, GrassField, PatchMeshes};
use super::settings::GrassSettings;
use crate::core::GraphicsQuality;
use crate::render::MainCamera;
use crate::world::terrain::{
    Heightmap, TerrainChunk,
    ground::{Dampness, GroundMap, GroundMapImage},
};
use crate::world::wind::{Wind, WindGusts, WindSystems};
use material::{GrassMaterial, GrassParams, frame_data};
use patches::GrassPatch;

/// The one grass material.
#[derive(Resource, Clone, Debug)]
pub struct GrassMaterialHandle(pub Handle<GrassMaterial>);

/// The per-frame buffer bound by the material.
#[derive(Resource, Clone, Debug)]
struct GrassFrameBuffer(Handle<ShaderBuffer>);

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<GrassMaterial>::default())
        .add_systems(PostStartup, create.after(super::generation::setup))
        .add_systems(
            Update,
            (
                follow_settings.run_if(resource_exists_and_changed::<GrassSettings>),
                update,
            )
                .chain()
                .after(WindSystems)
                .run_if(resource_exists::<GrassMaterialHandle>),
        );
}

/// Range of the grass. Without LOD every blade is drawn at full detail, so
/// the range is kept short.
fn far(settings: &GrassSettings) -> f32 {
    settings.near * 2.0
}

fn params(
    field: &GrassField,
    map: &GroundMap,
    settings: &GrassSettings,
    dampness: f32,
) -> GrassParams {
    GrassParams {
        patch_origin: field.grid.origin,
        map_origin: map.origin(),
        map_inv_size: 1.0 / map.size(),
        heightfield_side: field.heightfield_side,
        heightfield_spacing: field.heightfield_spacing,
        slots: settings.slots(),
        seed: GRASS_SEED,
        near: settings.near,
        far: far(settings),
        dampness,
    }
}

#[expect(clippy::too_many_arguments, reason = "startup wiring of one material")]
fn create(
    mut commands: Commands,
    field: Res<GrassField>,
    heightmap: Res<Heightmap>,
    map: Res<GroundMap>,
    map_image: Res<GroundMapImage>,
    gusts: Res<WindGusts>,
    wind: Res<Wind>,
    dampness: Res<Dampness>,
    settings: Res<GrassSettings>,
    quality: Res<GraphicsQuality>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<GrassMaterial>>,
    chunks: Query<(Entity, &TerrainChunk, &Transform)>,
) {
    let blades = textures::load(*quality, &asset_server, &mut images);
    let frame = buffers.add(ShaderBuffer::new(
        frame_data(Vec3::ZERO, wind.gpu().to_array()),
        RenderAssetUsages::RENDER_WORLD,
    ));
    let material = materials.add(GrassMaterial {
        params: params(&field, &map, &settings, dampness.0),
        frame: frame.clone(),
        heightfield: field.heightfield.clone(),
        ground_map: map_image.0.clone(),
        gusts: gusts.0.clone(),
        blade_albedo: blades.albedo,
        blade_dry: blades.dry,
        blade_normal: blades.normal,
        blade_pack: blades.pack,
    });
    let handle = GrassMaterialHandle(material);
    let count = patches::spawn(&mut commands, &chunks, &field, &heightmap, &handle);
    info!("grass: {count} patches, {} slots each", settings.slots());
    commands.insert_resource(handle);
    commands.insert_resource(GrassFrameBuffer(frame));
}

/// A new tier: new slot count and range.
#[expect(
    clippy::too_many_arguments,
    reason = "rebuilds the material from its inputs"
)]
fn follow_settings(
    settings: Res<GrassSettings>,
    field: Res<GrassField>,
    map: Res<GroundMap>,
    dampness: Res<Dampness>,
    handle: Res<GrassMaterialHandle>,
    mut materials: ResMut<Assets<GrassMaterial>>,
    mut meshes: ResMut<PatchMeshes>,
    mut patches: Query<(Entity, &mut GrassPatch, &mut Visibility)>,
) {
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.params = params(&field, &map, &settings, dampness.0);
    }
    meshes.clear();
    patches::reset_meshes(&mut patches);
}

#[expect(
    clippy::too_many_arguments,
    reason = "one per-frame pass over the patches"
)]
fn update(
    mut commands: Commands,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    wind: Res<Wind>,
    settings: Res<GrassSettings>,
    frame: Res<GrassFrameBuffer>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut meshes: ResMut<PatchMeshes>,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut patches: Query<(Entity, &mut GrassPatch, &mut Visibility)>,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let position = camera.translation();
    if let Some(mut buffer) = buffers.get_mut(&frame.0) {
        *buffer = ShaderBuffer::new(
            frame_data(position, wind.gpu().to_array()),
            RenderAssetUsages::RENDER_WORLD,
        );
    }
    patches::place(
        &mut commands,
        &mut patches,
        position,
        &settings,
        &mut meshes,
        &mut mesh_assets,
        far(&settings),
    );
}
