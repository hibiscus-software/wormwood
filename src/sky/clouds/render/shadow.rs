/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The cloud shadow maps (`shaders/clouds/shadow.wesl`): once per frame,
//! before the cameras, each light's map is filled with the clouds'
//! transmittance along the light (see `sky::clouds::shadows`), then softened
//! to the light's penumbra in two blur passes
//! (`shaders/clouds/shadow_blur.wesl`) through two scratch textures. A light
//! that casts none this frame, or a frame whose inputs are not ready, gets a
//! map of ones. The maps and where they lie are also handed to the height
//! fog ([`CloudShadowGpu`]).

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
    shadows::{CloudShadowMaps, LIGHT_ANGULAR_DIAMETER, SHADOW_FORMAT, ShadowLight},
};

const SHADER: &str = "shaders/clouds/shadow.wesl";
const BLUR_SHADER: &str = "shaders/clouds/shadow_blur.wesl";
/// Lowest sine of a light's elevation used for the penumbra's path length.
const MIN_PENUMBRA_SINE: f32 = 0.05;

/// Both lights' placement, as the fog reads it.
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct CloudShadowLights {
    pub lights: [ShadowLight; 2],
}

/// The shadow maps for the height fog: the sun's and the moon's views, the
/// lights' placement and a sampler.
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
    blur_layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
    /// The blur along the map's X, then along its Y.
    blur: [CachedRenderPipelineId; 2],
    blur_sampler: Sampler,
}

/// What a light that casts shadows needs: the march's bind group, and the
/// two blur passes' (scratch 0 to scratch 1, scratch 1 to the map).
struct LightPasses {
    march: BindGroup,
    blur: [BindGroup; 2],
}

/// Two textures of the maps' size and format that the passes work through:
/// the march writes the first, the first blur the second.
struct Scratch {
    size: u32,
    views: [TextureView; 2],
}

/// This frame's work: per light, its map and (if it casts shadows) its
/// passes; the medium's bind group when every input is ready.
#[derive(Resource, Default)]
struct ShadowWork {
    buffers: [UniformBuffer<ShadowLight>; 2],
    targets: Vec<(TextureView, Option<LightPasses>)>,
    medium: Option<BindGroup>,
    scratch: Option<Scratch>,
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
    render_device: Res<RenderDevice>,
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
    let blur_layout = BindGroupLayoutDescriptor::new(
        "cloud_shadow_blur_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<ShadowLight>(false),
                texture_2d(float),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let blur_shader = asset_server.load(BLUR_SHADER);
    let blur = [false, true].map(|vertical| {
        pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("cloud_shadow_blur_pipeline".into()),
            layout: vec![blur_layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: blur_shader.clone(),
                shader_defs: if vertical {
                    vec!["VERTICAL".into()]
                } else {
                    Vec::new()
                },
                targets: vec![Some(ColorTargetState::from(SHADOW_FORMAT))],
                ..default()
            }),
            ..default()
        })
    });
    let blur_sampler = render_device.create_sampler(&SamplerDescriptor {
        label: Some("cloud_shadow_blur_sampler"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(ShadowPipeline {
        light_layout,
        medium_layout,
        blur_layout,
        id,
        blur,
        blur_sampler,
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
    Res<'w, CloudFrame>,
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
    (maps, cloud_frame, frame, noise, weather_map): ShadowInputs,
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

    if work
        .scratch
        .as_ref()
        .is_none_or(|scratch| scratch.size != maps.size)
    {
        work.scratch = Some(scratch(&render_device, maps.size));
    }
    let scratch_views = &work.scratch.as_ref().expect("made above").views;

    let light_layout = pipeline_cache.get_bind_group_layout(&pipeline.light_layout);
    let blur_layout = pipeline_cache.get_bind_group_layout(&pipeline.blur_layout);
    let mut lights = maps.lights;
    for (i, image) in [sun, moon].into_iter().enumerate() {
        // Without the medium no light can be traced: the map stays clear.
        if work.medium.is_none() {
            lights[i].enabled = 0;
        }
        // The penumbra on the ground under the cloud base.
        lights[i].penumbra =
            LIGHT_ANGULAR_DIAMETER * cloud_frame.base / lights[i].to_light.y.max(MIN_PENUMBRA_SINE);
        let passes = (lights[i].enabled == 1).then(|| {
            let buffer = &mut work.buffers[i];
            buffer.set(lights[i]);
            buffer.write_buffer(&render_device, &render_queue);
            let light = buffer.binding().expect("written above");
            let blur = |source: &TextureView| {
                render_device.create_bind_group(
                    Some("cloud_shadow_blur_bind_group"),
                    &blur_layout,
                    &BindGroupEntries::sequential((light.clone(), source, &pipeline.blur_sampler)),
                )
            };
            LightPasses {
                march: render_device.create_bind_group(
                    Some("cloud_shadow_light_bind_group"),
                    &light_layout,
                    &BindGroupEntries::single(light.clone()),
                ),
                blur: [blur(&scratch_views[0]), blur(&scratch_views[1])],
            }
        });
        work.targets.push((image.texture_view.clone(), passes));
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
            // Lookups past the map's edge are replaced by the mean
            // (`fog_direct.wesl`), so the sampler does not wrap.
            let address = AddressMode::ClampToEdge;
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

/// Two scratch textures of the maps' size.
fn scratch(render_device: &RenderDevice, size: u32) -> Scratch {
    let views = [0, 1].map(|_| {
        render_device
            .create_texture(&TextureDescriptor {
                label: Some("cloud_shadow_scratch"),
                size: Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: SHADOW_FORMAT,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&TextureViewDescriptor::default())
    });
    Scratch { size, views }
}

/// A pass's only attachment: `target`, cleared to "no cloud".
fn cleared(target: &TextureView) -> [Option<RenderPassColorAttachment<'_>>; 1] {
    [Some(RenderPassColorAttachment {
        view: target,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load: LoadOp::Clear(LinearRgba::WHITE.into()),
            store: StoreOp::Store,
        },
    })]
}

/// The descriptor of a pass over `attachments`.
fn pass_descriptor<'a>(
    attachments: &'a [Option<RenderPassColorAttachment<'a>>],
) -> RenderPassDescriptor<'a> {
    RenderPassDescriptor {
        label: Some("cloud_shadow_pass"),
        color_attachments: attachments,
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    }
}

/// Fills both maps (or clears them to ones): the march into the first
/// scratch texture, the blur along X into the second, the blur along Y into
/// the map.
fn render_maps(
    mut ctx: RenderContext,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<ShadowPipeline>>,
    work: Res<ShadowWork>,
) {
    let pipelines = pipeline.as_deref().and_then(|pipeline| {
        Some((
            pipeline_cache.get_render_pipeline(pipeline.id)?,
            pipeline_cache.get_render_pipeline(pipeline.blur[0])?,
            pipeline_cache.get_render_pipeline(pipeline.blur[1])?,
        ))
    });
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "cloud_shadows");
    for (target, passes) in &work.targets {
        let (Some((march, blur_x, blur_y)), Some(passes), Some(medium), Some(scratch)) = (
            pipelines,
            passes,
            work.medium.as_ref(),
            work.scratch.as_ref(),
        ) else {
            // Nothing to trace: the map is cleared to ones.
            let attachments = cleared(target);
            drop(
                ctx.command_encoder()
                    .begin_render_pass(&pass_descriptor(&attachments)),
            );
            continue;
        };
        {
            let attachments = cleared(&scratch.views[0]);
            let mut pass = ctx
                .command_encoder()
                .begin_render_pass(&pass_descriptor(&attachments));
            pass.set_pipeline(march);
            pass.set_bind_group(0, &passes.march, &[]);
            pass.set_bind_group(1, medium, &[]);
            pass.draw(0..3, 0..1);
        }
        for (pipeline, bind_group, target) in [
            (blur_x, &passes.blur[0], &scratch.views[1]),
            (blur_y, &passes.blur[1], target),
        ] {
            let attachments = cleared(target);
            let mut pass = ctx
                .command_encoder()
                .begin_render_pass(&pass_descriptor(&attachments));
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
    time_span.end(ctx.command_encoder());
}
