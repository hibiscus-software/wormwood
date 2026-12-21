/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The cloud shadow maps (`shaders/clouds/shadow.wesl`): once per frame,
//! before the cameras, each light's map is filled with the clouds'
//! transmittance along the light (see `sky::clouds::shadows`). A light that
//! casts none this frame, or a frame whose inputs are not ready, gets a map
//! of ones. The maps and where they lie are also handed to the height fog
//! ([`CloudShadowGpu`]).

use bevy::{
    core_pipeline::{FullscreenShader, schedule::camera_driver},
    pbr::decal::clustered::clustered_decals_are_usable,
    prelude::*,
    render::{
        Render, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_3d, uniform_buffer},
            *,
        },
        renderer::{RenderAdapter, RenderContext, RenderDevice, RenderGraph, RenderQueue},
        texture::GpuImage,
    },
};

use super::{CloudFrame, CloudFrameBuffer, CloudPipelines, ExtractedWeatherMap};
use crate::sky::clouds::{
    noise::CloudNoise,
    shadows::{CloudShadowMaps, SHADOW_FORMAT, ShadowLight},
};

const SHADER: &str = "shaders/clouds/shadow.wesl";

/// Both lights' placement, as the fog reads it.
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct CloudShadowLights {
    pub lights: [ShadowLight; 2],
}

/// The shadow maps for the height fog: the sun's and the moon's views, the
/// lights' placement and a tiling sampler.
#[derive(Resource)]
pub struct CloudShadowGpu {
    pub views: [TextureView; 2],
    pub lights: UniformBuffer<CloudShadowLights>,
    pub sampler: Sampler,
}

#[derive(Resource)]
struct ShadowPipeline {
    light_layout: BindGroupLayoutDescriptor,
    medium_layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

/// This frame's work: per light, its target and (if it casts shadows) its
/// bind group; the medium's bind group when every input is ready.
#[derive(Resource, Default)]
struct ShadowWork {
    buffers: [UniformBuffer<ShadowLight>; 2],
    targets: Vec<(TextureView, Option<BindGroup>)>,
    medium: Option<BindGroup>,
}

pub(super) fn build(render_app: &mut SubApp) {
    render_app
        .init_resource::<ShadowWork>()
        .add_systems(RenderStartup, (init, warn_if_unusable))
        .add_systems(
            Render,
            prepare
                .in_set(RenderSystems::PrepareBindGroups)
                .run_if(resource_exists::<CloudShadowMaps>),
        )
        .add_systems(RenderGraph, render_maps.before(camera_driver));
}

fn init(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    fullscreen: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    let float = TextureSampleType::Float { filterable: true };
    let light_layout = BindGroupLayoutDescriptor::new(
        "cloud_shadow_light_layout",
        &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT,
            uniform_buffer::<ShadowLight>(false),
        ),
    );
    // The medium's bindings, as `shaders/clouds/bindings.wesl` declares them.
    let medium_layout = BindGroupLayoutDescriptor::new(
        "cloud_shadow_medium_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<CloudFrame>(false),
                texture_3d(float),
                texture_3d(float),
                sampler(SamplerBindingType::Filtering),
                texture_2d(float),
            ),
        ),
    );
    let id = pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cloud_shadow_pipeline".into()),
        layout: vec![light_layout.clone(), medium_layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: asset_server.load(SHADER),
            targets: vec![Some(ColorTargetState::from(SHADOW_FORMAT))],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(ShadowPipeline {
        light_layout,
        medium_layout,
        id,
    });
}

/// Without binding arrays Bevy's lighting cannot read light textures: the
/// clouds still render and the fog still darkens, but the ground gets no
/// cloud shadows.
fn warn_if_unusable(render_device: Res<RenderDevice>, render_adapter: Res<RenderAdapter>) {
    if !clustered_decals_are_usable(&render_device, &render_adapter) {
        warn!(
            "cloud shadows: this GPU backend has no binding arrays, so Bevy's light textures \
             are off; terrain and grass get no cloud shadows (the fog still does)"
        );
    }
}

/// What the shadow pass reads from the cloud renderer.
type ShadowInputs<'w> = (
    Res<'w, CloudShadowMaps>,
    Res<'w, CloudFrameBuffer>,
    Option<Res<'w, CloudNoise>>,
    Option<Res<'w, ExtractedWeatherMap>>,
);

#[expect(clippy::too_many_arguments, reason = "a render system's inputs")]
fn prepare(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<ShadowPipeline>>,
    cloud_pipelines: Option<Res<CloudPipelines>>,
    (maps, frame, noise, weather_map): ShadowInputs,
    images: Res<RenderAssets<GpuImage>>,
    mut work: ResMut<ShadowWork>,
    gpu: Option<ResMut<CloudShadowGpu>>,
) {
    let work = &mut *work;
    work.targets.clear();
    work.medium = None;
    let (Some(pipeline), Some(cloud_pipelines)) = (pipeline, cloud_pipelines) else {
        return;
    };
    let (Some(sun), Some(moon)) = (images.get(&maps.images[0]), images.get(&maps.images[1])) else {
        return;
    };

    // The medium, when everything it reads exists.
    if let (Some(noise), Some(weather_map), Some(frame_binding)) =
        (noise, weather_map, frame.0.binding())
        && noise.ready
        && let Some(weather) = images.get(&weather_map.0)
    {
        work.medium = Some(render_device.create_bind_group(
            Some("cloud_shadow_medium_bind_group"),
            &pipeline_cache.get_bind_group_layout(&pipeline.medium_layout),
            &BindGroupEntries::sequential((
                frame_binding,
                &noise.shape.view,
                &noise.detail.view,
                &cloud_pipelines.noise_sampler,
                &weather.texture_view,
            )),
        ));
    }

    let light_layout = pipeline_cache.get_bind_group_layout(&pipeline.light_layout);
    let mut lights = maps.lights;
    for (i, image) in [sun, moon].into_iter().enumerate() {
        // Without the medium no light can be traced: the map stays clear.
        if work.medium.is_none() {
            lights[i].enabled = 0;
        }
        let bind_group = (lights[i].enabled == 1).then(|| {
            let buffer = &mut work.buffers[i];
            buffer.set(lights[i]);
            buffer.write_buffer(&render_device, &render_queue);
            render_device.create_bind_group(
                Some("cloud_shadow_light_bind_group"),
                &light_layout,
                &BindGroupEntries::single(buffer.binding().expect("written above")),
            )
        });
        work.targets.push((image.texture_view.clone(), bind_group));
    }

    let views = [sun.texture_view.clone(), moon.texture_view.clone()];
    match gpu {
        Some(mut gpu) => {
            gpu.views = views;
            gpu.lights.set(CloudShadowLights { lights });
            gpu.lights.write_buffer(&render_device, &render_queue);
        }
        None => {
            let mut buffer = UniformBuffer::from(CloudShadowLights { lights });
            buffer.write_buffer(&render_device, &render_queue);
            let address = AddressMode::Repeat;
            commands.insert_resource(CloudShadowGpu {
                views,
                lights: buffer,
                sampler: render_device.create_sampler(&SamplerDescriptor {
                    label: Some("cloud_shadow_sampler"),
                    address_mode_u: address,
                    address_mode_v: address,
                    mag_filter: FilterMode::Linear,
                    min_filter: FilterMode::Linear,
                    ..default()
                }),
            });
        }
    }
}

/// Fills both maps (or clears them to ones).
fn render_maps(
    mut ctx: RenderContext,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<ShadowPipeline>>,
    work: Res<ShadowWork>,
) {
    let render_pipeline = pipeline
        .as_deref()
        .and_then(|pipeline| pipeline_cache.get_render_pipeline(pipeline.id));
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "cloud_shadows");
    for (target, bind_group) in &work.targets {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("cloud_shadow_pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(LinearRgba::WHITE.into()),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        if let (Some(render_pipeline), Some(bind_group), Some(medium)) =
            (render_pipeline, bind_group, work.medium.as_ref())
        {
            pass.set_pipeline(render_pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.set_bind_group(1, medium, &[]);
            pass.draw(0..3, 0..1);
        }
    }
    time_span.end(ctx.command_encoder());
}
