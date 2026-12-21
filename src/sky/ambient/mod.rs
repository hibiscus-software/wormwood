/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sky light: what is the same for every pixel of a view, once per
//! frame, and the sky under the clouds that the environment map is
//! filtered from (docs/decisions/0014-sky-realism.md).
//!
//! **Constants** (`shaders/sky/ambient.wesl`). A one-row target holds the
//! sky's mean radiance under the clouds, the clear sky's horizontal
//! irradiance, the ground's irradiance at the eye, each directional light
//! after the atmosphere at the eye and at the cloud base, the cloud base's
//! radiance and the cover. The fog reads it with `textureLoad` instead of
//! sampling the sky cubemap and the transmittance table in every pixel.
//!
//! **Sky under the clouds** ([`under_clouds`]). The atmosphere writes the
//! clear sky into a cubemap; the clouds and the constants read that one.
//! The image-based light is filtered from a second cubemap, written here
//! from the first with the cloud base where the cover hides the sky.

use bevy::{
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    pbr::{
        MeshPipelineSystems, MeshPipelineViewLayoutKey, MeshPipelineViewLayouts, MeshViewBindGroup,
        ViewKeyCache,
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_cube, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        sync_world::RenderEntity,
        texture::{CachedTexture, GpuImage, TextureCache},
        view::ExtractedView,
    },
};

mod under_clouds;

pub use under_clouds::SkyMaps;

use super::{
    FogSystems,
    clouds::{CloudShadowGpu, CloudShadowLights},
};
use crate::{
    render::MainCamera,
    weather::{WeatherState, storm::StormLocal},
};

const SHADER: &str = "shaders/sky/ambient.wesl";
/// Texels in the row (`shaders/sky/ambient_types.wesl`, `TEXEL_COUNT`).
const TEXEL_COUNT: u32 = 19;
/// Radiance and illuminance in physical units: sunlight overflows f16.
const FORMAT: TextureFormat = TextureFormat::Rgba32Float;

/// The pass in the `Core3d` schedule; the clouds and the fog run after it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AmbientPass;

/// The pass's parameters, as the shader reads them. Field order matters.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, ShaderType, ExtractResource)]
#[extract_app(RenderApp)]
pub struct SkyAmbient {
    /// Cloud cover over the eye, 0 to 1: the weather's, closed further by
    /// a storm cell overhead.
    pub cover: f32,
    /// Cloud base above the ground, metres.
    pub cloud_base: f32,
    /// Factor on the light under the clouds from the depth of a storm
    /// cell overhead (`weather::storm`), 1 without one.
    pub gloom: f32,
}

/// A view's constants row.
#[derive(Component)]
pub struct SkyConstants(pub CachedTexture);

/// The atmosphere's sky cubemap for a view (unfiltered radiance).
#[derive(Component)]
struct AmbientSkyMap(AssetId<Image>);

#[derive(Component)]
struct AmbientPipelineId(CachedRenderPipelineId);

#[derive(Resource)]
struct AmbientPipeline {
    mesh_view_layouts: MeshPipelineViewLayouts,
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    shader: Handle<Shader>,
    fullscreen: FullscreenShader,
}

/// [`SkyAmbient`] in a uniform buffer.
#[derive(Resource, Default)]
struct SkyAmbientBuffer(UniformBuffer<SkyAmbient>);

pub(super) fn build(app: &mut App) {
    app.init_resource::<SkyAmbient>()
        .add_plugins(ExtractResourcePlugin::<SkyAmbient>::default())
        .add_systems(Update, update.after(FogSystems::Apply));
    under_clouds::build(app);

    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedRenderPipelines<AmbientPipeline>>()
        .init_resource::<SkyAmbientBuffer>()
        .add_systems(RenderStartup, init_pipeline.after(MeshPipelineSystems))
        .add_systems(ExtractSchedule, extract_sky_map)
        .add_systems(
            Render,
            (
                write_buffer.in_set(RenderSystems::PrepareResources),
                prepare_targets.in_set(RenderSystems::PrepareResources),
                prepare_pipelines.in_set(RenderSystems::Prepare),
            ),
        )
        .add_systems(
            Core3d,
            sky_ambient
                .in_set(AmbientPass)
                .after(Core3dSystems::MainPass)
                .before(Core3dSystems::EarlyPostProcess),
        );
}

fn update(weather: Res<WeatherState>, storm: Res<StormLocal>, mut ambient: ResMut<SkyAmbient>) {
    let next = SkyAmbient {
        cover: storm.cover_over(weather.cloud_cover),
        cloud_base: weather.cloud_base,
        gloom: storm.gloom,
    };
    ambient.set_if_neq(next);
}

fn extract_sky_map(
    mut commands: Commands,
    cameras: Extract<Query<(RenderEntity, &SkyMaps), With<MainCamera>>>,
) {
    for (entity, maps) in &cameras {
        commands
            .entity(entity)
            .insert(AmbientSkyMap(maps.clear.id()));
    }
}

fn write_buffer(
    ambient: Res<SkyAmbient>,
    mut buffer: ResMut<SkyAmbientBuffer>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) {
    buffer.0.set(*ambient);
    buffer.0.write_buffer(&render_device, &render_queue);
}

fn prepare_targets(
    mut commands: Commands,
    mut texture_cache: ResMut<TextureCache>,
    render_device: Res<RenderDevice>,
    views: Query<Entity, With<AmbientSkyMap>>,
) {
    for entity in &views {
        let texture = texture_cache.get(
            &render_device,
            TextureDescriptor {
                label: Some("sky_constants"),
                size: Extent3d {
                    width: TEXEL_COUNT,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: FORMAT,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
        );
        commands.entity(entity).insert(SkyConstants(texture));
    }
}

fn init_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    mesh_view_layouts: Res<MeshPipelineViewLayouts>,
    fullscreen: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    let float = TextureSampleType::Float { filterable: true };
    let layout = BindGroupLayoutDescriptor::new(
        "sky_ambient_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<SkyAmbient>(false),
                texture_cube(float),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<CloudShadowLights>(false),
                texture_2d(float),
                texture_2d(float),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    commands.insert_resource(AmbientPipeline {
        mesh_view_layouts: mesh_view_layouts.clone(),
        layout,
        sampler: render_device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        }),
        shader: asset_server.load(SHADER),
        fullscreen: fullscreen.clone(),
    });
}

impl SpecializedRenderPipeline for AmbientPipeline {
    type Key = MeshPipelineViewLayoutKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let mut shader_defs = Vec::new();
        if key.contains(MeshPipelineViewLayoutKey::ATMOSPHERE) {
            shader_defs.push("ATMOSPHERE".into());
        }
        let view_layout = self.mesh_view_layouts.get_view_layout(key);
        RenderPipelineDescriptor {
            label: Some("sky_ambient_pipeline".into()),
            layout: vec![view_layout.main_layout, self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs,
                targets: vec![Some(ColorTargetState::from(FORMAT))],
                ..default()
            }),
            ..default()
        }
    }
}

fn prepare_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<AmbientPipeline>>,
    pipeline: Option<Res<AmbientPipeline>>,
    views: Query<(Entity, &ExtractedView), With<AmbientSkyMap>>,
    view_key_cache: Res<ViewKeyCache>,
) {
    let Some(pipeline) = pipeline else {
        return;
    };
    for (entity, view) in &views {
        let Some(mesh_key) = view_key_cache.get(&view.retained_view_entity) else {
            continue;
        };
        let id = pipelines.specialize(&pipeline_cache, &pipeline, (*mesh_key).into());
        commands.entity(entity).insert(AmbientPipelineId(id));
    }
}

type AmbientView = (
    &'static SkyConstants,
    &'static AmbientPipelineId,
    &'static MeshViewBindGroup,
    &'static AmbientSkyMap,
);

fn sky_ambient(
    view: ViewQuery<AmbientView>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<AmbientPipeline>>,
    buffer: Res<SkyAmbientBuffer>,
    images: Res<RenderAssets<GpuImage>>,
    cloud_shadows: Option<Res<CloudShadowGpu>>,
    mut ctx: RenderContext,
) {
    let (Some(pipeline), Some(cloud_shadows)) = (pipeline, cloud_shadows) else {
        return;
    };
    let (target, pipeline_id, view_bind_group, sky_map) = view.into_inner();
    let (Some(render_pipeline), Some(uniform), Some(sky), Some(shadow_lights)) = (
        pipeline_cache.get_render_pipeline(pipeline_id.0),
        buffer.0.binding(),
        images.get(sky_map.0),
        cloud_shadows.lights.binding(),
    ) else {
        return;
    };
    let bind_group = ctx.render_device().create_bind_group(
        Some("sky_ambient_bind_group"),
        &pipeline_cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((
            uniform,
            &sky.texture_view,
            &pipeline.sampler,
            shadow_lights,
            &cloud_shadows.views[0],
            &cloud_shadows.views[1],
            &cloud_shadows.sampler,
        )),
    );

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "sky_ambient");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("sky_ambient_pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &target.0.default_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(default()),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(render_pipeline);
        pass.set_bind_group(0, &view_bind_group.main, &view_bind_group.main_offsets);
        pass.set_bind_group(1, &bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
    time_span.end(ctx.command_encoder());
}
