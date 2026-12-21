/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sky under the clouds, as the image-based light's source.
//!
//! Bevy's atmosphere writes the clear sky into a cubemap (A) and points the
//! camera's `GeneratedEnvironmentMapLight` at it, so the PBR ambient used to
//! be blue clear sky under any cover. When that component is inserted, the
//! observer here keeps A for the clouds and the constants and points the
//! light at a second cubemap (B). A compute pass after the constants writes
//! B from A (`shaders/sky/sky_under_clouds.wesl`): the cloud base where the
//! cover hides the sky, the clear sky through the gaps, the haze and ground
//! below the horizon dimmed by the cloudy global fraction. Bevy filters B
//! into the diffuse and specular maps on its next refresh.

use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::schedule::Core3d,
    light::GeneratedEnvironmentMapLight,
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp, RenderStartup,
        diagnostic::RecordDiagnostics,
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{texture_2d, texture_2d_array, texture_storage_2d_array},
            *,
        },
        renderer::{RenderContext, ViewQuery},
        sync_world::RenderEntity,
        texture::GpuImage,
    },
};

use super::{AmbientPass, SkyConstants, sky_ambient};
use crate::render::MainCamera;

const SHADER: &str = "shaders/sky/sky_under_clouds.wesl";
/// The atmosphere's cubemap format, which the filter expects.
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// Workgroup edge of the pass.
const WORKGROUP: u32 = 8;

/// The camera's two sky cubemaps.
#[derive(Component, Clone, Debug)]
pub struct SkyMaps {
    /// The atmosphere's clear sky (A).
    pub clear: Handle<Image>,
    /// The sky under the clouds (B), the image-based light's source.
    pub under_clouds: Handle<Image>,
}

/// [`SkyMaps`] in the render world.
#[derive(Component)]
struct ExtractedSkyMaps {
    clear: AssetId<Image>,
    under_clouds: AssetId<Image>,
}

#[derive(Resource)]
struct UnderCloudsPipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedComputePipelineId,
}

pub(super) fn build(app: &mut App) {
    app.add_observer(use_sky_under_clouds);
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .add_systems(RenderStartup, init_pipeline)
        .add_systems(ExtractSchedule, extract_maps)
        .add_systems(
            Core3d,
            sky_under_clouds.in_set(AmbientPass).after(sky_ambient),
        );
}

/// Points the main camera's image-based light at the sky under the clouds
/// whenever Bevy (re)inserts it over the clear sky (on spawn and on every
/// quality change, which can resize the map).
fn use_sky_under_clouds(
    insert: On<Insert<GeneratedEnvironmentMapLight>>,
    mut cameras: Query<(&mut GeneratedEnvironmentMapLight, Option<&SkyMaps>), With<MainCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let Ok((mut light, maps)) = cameras.get_mut(insert.entity) else {
        return;
    };
    if maps.is_some_and(|maps| maps.under_clouds == light.environment_map) {
        return;
    }
    let clear = light.environment_map.clone();
    let Some(size) = images
        .get(&clear)
        .map(|image| image.texture_descriptor.size)
    else {
        warn!("sky under the clouds: the atmosphere's cubemap is not loaded");
        return;
    };
    let mut image = Image::new_fill(
        size,
        TextureDimension::D2,
        &[0; 8],
        FORMAT,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC;
    let under_clouds = images.add(image);
    light.environment_map = under_clouds.clone();
    commands.entity(insert.entity).insert(SkyMaps {
        clear,
        under_clouds,
    });
}

fn extract_maps(
    mut commands: Commands,
    cameras: Extract<Query<(RenderEntity, &SkyMaps), With<MainCamera>>>,
) {
    for (entity, maps) in &cameras {
        commands.entity(entity).insert(ExtractedSkyMaps {
            clear: maps.clear.id(),
            under_clouds: maps.under_clouds.id(),
        });
    }
}

fn init_pipeline(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    asset_server: Res<AssetServer>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "sky_under_clouds_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_2d_array(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_storage_2d_array(FORMAT, StorageTextureAccess::WriteOnly),
            ),
        ),
    );
    let id = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("sky_under_clouds_pipeline".into()),
        layout: vec![layout.clone()],
        shader: asset_server.load(SHADER),
        ..default()
    });
    commands.insert_resource(UnderCloudsPipeline { layout, id });
}

fn sky_under_clouds(
    view: ViewQuery<(&SkyConstants, &ExtractedSkyMaps)>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<UnderCloudsPipeline>>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    let Some(pipeline) = pipeline else {
        return;
    };
    let (constants, maps) = view.into_inner();
    let (Some(compute), Some(clear), Some(under_clouds)) = (
        pipeline_cache.get_compute_pipeline(pipeline.id),
        images.get(maps.clear),
        images.get(maps.under_clouds),
    ) else {
        return;
    };
    let layers = TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    };
    let bind_group = ctx.render_device().create_bind_group(
        Some("sky_under_clouds_bind_group"),
        &pipeline_cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((
            &clear.texture.create_view(&layers),
            &constants.0.default_view,
            &under_clouds.texture.create_view(&TextureViewDescriptor {
                mip_level_count: Some(1),
                ..layers
            }),
        )),
    );
    let size = under_clouds.texture.size();

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "sky_under_clouds");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_compute_pass(&ComputePassDescriptor {
                label: Some("sky_under_clouds_pass"),
                ..default()
            });
        pass.set_pipeline(compute);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(
            size.width.div_ceil(WORKGROUP),
            size.height.div_ceil(WORKGROUP),
            6,
        );
    }
    time_span.end(ctx.command_encoder());
}
