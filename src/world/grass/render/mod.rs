/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Grass rendering: the shared material, the patches that draw it and the
//! per-frame data (camera, wind) the blades read.

pub mod material;
pub mod patches;
pub mod stats;
pub mod textures;

use bevy::{
    asset::RenderAssetUsages, pbr::MaterialPlugin, prelude::*, render::storage::ShaderBuffer,
};

use super::generation::{GRASS_SEED, GrassField, PatchMeshes};
use super::settings::GrassSettings;
use crate::core::TextureQuality;
use crate::render::MainCamera;
use crate::world::terrain::{
    Heightmap, TerrainChunk,
    ground::{GroundMap, GroundMapImage, GroundMaterial, GroundMaterialHandle, SurfaceWater},
};
use crate::world::wind::{Wind, WindGusts, WindSystems};
use crate::{character::skeleton::BodyMeasurements, player::Player};
use material::{BodyPush, GrassMaterial, GrassParams, frame_data};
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
        )
        .add_systems(
            Update,
            follow_textures.run_if(
                resource_exists::<GrassMaterialHandle>.and_then(resource_changed::<TextureQuality>),
            ),
        )
        .add_systems(
            Update,
            stats::report
                .after(update)
                .run_if(resource_exists::<stats::GrassReport>),
        );
}

/// How far from the player's feet blades lean away, metres.
const PUSH_RADIUS: f32 = 0.55;

/// Range of the grass.
fn far(settings: &GrassSettings) -> f32 {
    settings.distance
}

/// Where the ground under the grass takes on the canopy colour: from where
/// the grass starts to thin to where it ends.
fn ground_fade(settings: &GrassSettings) -> (f32, f32) {
    (settings.near * 2.0, settings.distance)
}

fn params(field: &GrassField, map: &GroundMap, settings: &GrassSettings) -> GrassParams {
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
    settings: Res<GrassSettings>,
    quality: Res<TextureQuality>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<GrassMaterial>>,
    chunks: Query<(Entity, &TerrainChunk, &Transform)>,
) {
    let _span = crate::core::profile::span("world::grass::render::create");
    let blades = textures::load(quality.0, &asset_server, &mut images);
    let frame = buffers.add(ShaderBuffer::new(
        frame_data(
            Vec3::ZERO,
            0.0,
            wind.gpu().to_array(),
            BodyPush::default(),
            Vec4::ZERO,
        ),
        RenderAssetUsages::RENDER_WORLD,
    ));
    let material = materials.add(GrassMaterial {
        params: params(&field, &map, &settings),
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
    info!("grass: {count} patches");
    commands.insert_resource(handle);
    commands.insert_resource(GrassFrameBuffer(frame));
}

/// A new texture tier: the blade strips of that tier.
fn follow_textures(
    quality: Res<TextureQuality>,
    asset_server: Res<AssetServer>,
    handle: Res<GrassMaterialHandle>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GrassMaterial>>,
) {
    let blades = textures::load(quality.0, &asset_server, &mut images);
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.blade_albedo = blades.albedo;
        material.blade_dry = blades.dry;
        material.blade_normal = blades.normal;
        material.blade_pack = blades.pack;
    }
}

/// A new tier: new slot count and range, for the grass and for the ground's
/// canopy colour under it. Also runs once at start.
#[expect(
    clippy::too_many_arguments,
    reason = "rebuilds the material from its inputs"
)]
fn follow_settings(
    settings: Res<GrassSettings>,
    field: Res<GrassField>,
    map: Res<GroundMap>,
    handle: Res<GrassMaterialHandle>,
    mut materials: ResMut<Assets<GrassMaterial>>,
    mut meshes: ResMut<PatchMeshes>,
    mut patches: Query<(Entity, &mut GrassPatch, &mut Visibility)>,
    ground: (Res<GroundMaterialHandle>, ResMut<Assets<GroundMaterial>>),
) {
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.params = params(&field, &map, &settings);
    }
    let (ground_handle, mut ground_materials) = ground;
    if let Some(mut ground) = ground_materials.get_mut(&ground_handle.0) {
        (ground.params.grass_fade_start, ground.params.grass_fade_end) = ground_fade(&settings);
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
    camera: Query<(&GlobalTransform, &Camera, &Projection), With<MainCamera>>,
    player: Query<(&GlobalTransform, &BodyMeasurements), With<Player>>,
    mut last_body: Local<Vec4>,
    (wind, water): (Res<Wind>, Res<SurfaceWater>),
    settings: Res<GrassSettings>,
    frame: Res<GrassFrameBuffer>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut meshes: ResMut<PatchMeshes>,
    mut mesh_assets: ResMut<Assets<Mesh>>,
    mut patches: Query<(Entity, &mut GrassPatch, &mut Visibility)>,
) {
    let Ok((transform, camera, projection)) = camera.single() else {
        return;
    };
    let position = transform.translation();
    // Angle of one pixel, for the shader's minimum blade width.
    let pixel_angle = match (projection, camera.physical_viewport_size()) {
        (Projection::Perspective(perspective), Some(size)) if size.y > 0 => {
            perspective.fov / size.y as f32
        }
        _ => 0.0,
    };
    let body = player.single().map_or(Vec4::ZERO, |(transform, body)| {
        let feet = transform.translation() - Vec3::Y * (body.capsule_height() * 0.5);
        feet.extend(PUSH_RADIUS)
    });
    let push = BodyPush {
        now: body,
        previous: if last_body.w > 0.0 { *last_body } else { body },
    };
    *last_body = body;
    if let Some(mut buffer) = buffers.get_mut(&frame.0) {
        *buffer = ShaderBuffer::new(
            frame_data(
                position,
                pixel_angle,
                wind.gpu().to_array(),
                push,
                Vec4::new(water.soak, water.film, 0.0, 0.0),
            ),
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
