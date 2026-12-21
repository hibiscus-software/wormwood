/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cloud noise volumes, generated on the GPU on the first frame the compute
//! pipelines are ready (`shaders/clouds/noise.wesl`).
//!
//! - Shape, 128³ RGBA8: Perlin-Worley and three Worley fBm octaves.
//! - Detail, 32³ RGBA8: three Worley fBm octaves.
//!
//! Both tile in every axis and carry full mip chains (2×2×2 box), so
//! distant samples are filtered instead of aliasing. They live only in the
//! render world ([`CloudNoise`]); nothing is downloaded or stored.

use std::borrow::Cow;

use bevy::{
    core_pipeline::schedule::camera_driver,
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        render_resource::{
            binding_types::{texture_3d, texture_storage_3d},
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderGraph},
    },
};

const SHADER: &str = "shaders/clouds/noise.wesl";
/// Edge of the shape volume, texels.
pub const SHAPE_SIZE: u32 = 128;
/// Edge of the detail volume, texels.
pub const DETAIL_SIZE: u32 = 32;
/// Workgroup edge of the generation shaders.
const WORKGROUP: u32 = 4;

/// One noise volume: the texture, a view of every mip (for sampling) and a
/// view of each mip on its own (for writing and downsampling).
pub struct NoiseVolume {
    #[expect(dead_code, reason = "sampled by the ray march")]
    pub view: TextureView,
    levels: Vec<TextureView>,
    size: u32,
}

impl NoiseVolume {
    fn new(render_device: &RenderDevice, label: &'static str, size: u32) -> Self {
        let mip_count = size.ilog2() + 1;
        let texture = render_device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: size,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: TextureDimension::D3,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor {
            label: Some(label),
            dimension: Some(TextureViewDimension::D3),
            ..default()
        });
        let levels = (0..mip_count)
            .map(|level| {
                texture.create_view(&TextureViewDescriptor {
                    label: Some(label),
                    dimension: Some(TextureViewDimension::D3),
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..default()
                })
            })
            .collect();
        Self { view, levels, size }
    }
}

/// The cloud noise volumes and the sampler for them (trilinear, repeat).
#[derive(Resource)]
pub struct CloudNoise {
    pub shape: NoiseVolume,
    pub detail: NoiseVolume,
    #[expect(dead_code, reason = "sampled by the ray march")]
    pub sampler: Sampler,
    /// True once both volumes and their mips are written.
    pub ready: bool,
}

#[derive(Resource)]
struct NoisePipelines {
    output_layout: BindGroupLayoutDescriptor,
    source_layout: BindGroupLayoutDescriptor,
    shape: CachedComputePipelineId,
    detail: CachedComputePipelineId,
    downsample: CachedComputePipelineId,
}

pub(in crate::sky::clouds) fn build(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .add_systems(RenderStartup, init)
        .add_systems(Render, report.in_set(RenderSystems::Cleanup))
        .add_systems(RenderGraph, generate.before(camera_driver));
}

fn init(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    pipeline_cache: Res<PipelineCache>,
    asset_server: Res<AssetServer>,
) {
    let output_layout = BindGroupLayoutDescriptor::new(
        "cloud_noise_output_layout",
        &BindGroupLayoutEntries::single(
            ShaderStages::COMPUTE,
            texture_storage_3d(TextureFormat::Rgba8Unorm, StorageTextureAccess::WriteOnly),
        ),
    );
    let source_layout = BindGroupLayoutDescriptor::new(
        "cloud_noise_source_layout",
        &BindGroupLayoutEntries::single(
            ShaderStages::COMPUTE,
            texture_3d(TextureSampleType::Float { filterable: false }),
        ),
    );
    let shader = asset_server.load(SHADER);
    let queue = |entry: &'static str, layout: Vec<BindGroupLayoutDescriptor>| {
        pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("cloud_noise_{entry}").into()),
            layout,
            shader: shader.clone(),
            entry_point: Some(Cow::from(entry)),
            ..default()
        })
    };
    let pipelines = NoisePipelines {
        shape: queue("shape", vec![output_layout.clone()]),
        detail: queue("detail", vec![output_layout.clone()]),
        downsample: queue(
            "downsample",
            vec![output_layout.clone(), source_layout.clone()],
        ),
        output_layout,
        source_layout,
    };
    commands.insert_resource(pipelines);
    commands.insert_resource(CloudNoise {
        shape: NoiseVolume::new(&render_device, "cloud_shape_noise", SHAPE_SIZE),
        detail: NoiseVolume::new(&render_device, "cloud_detail_noise", DETAIL_SIZE),
        sampler: render_device.create_sampler(&SamplerDescriptor {
            label: Some("cloud_noise_sampler"),
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            address_mode_w: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..default()
        }),
        ready: false,
    });
}

/// Writes both volumes and their mip chains, once.
fn generate(
    mut ctx: RenderContext,
    pipelines: Option<Res<NoisePipelines>>,
    pipeline_cache: Res<PipelineCache>,
    noise: Option<ResMut<CloudNoise>>,
) {
    let (Some(pipelines), Some(mut noise)) = (pipelines, noise) else {
        return;
    };
    if noise.ready {
        return;
    }
    let (Some(shape), Some(detail), Some(downsample)) = (
        pipeline_cache.get_compute_pipeline(pipelines.shape),
        pipeline_cache.get_compute_pipeline(pipelines.detail),
        pipeline_cache.get_compute_pipeline(pipelines.downsample),
    ) else {
        return;
    };
    let output_layout = pipeline_cache.get_bind_group_layout(&pipelines.output_layout);
    let source_layout = pipeline_cache.get_bind_group_layout(&pipelines.source_layout);
    let render_device = ctx.render_device().clone();
    for (volume, pipeline) in [(&noise.shape, shape), (&noise.detail, detail)] {
        let groups = volume.size.div_ceil(WORKGROUP);
        let target = render_device.create_bind_group(
            Some("cloud_noise_output"),
            &output_layout,
            &BindGroupEntries::single(&volume.levels[0]),
        );
        {
            let mut pass = ctx
                .command_encoder()
                .begin_compute_pass(&ComputePassDescriptor {
                    label: Some("cloud_noise"),
                    ..default()
                });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &target, &[]);
            pass.dispatch_workgroups(groups, groups, groups);
        }
        // Each mip in its own pass: it reads the level the previous pass
        // wrote.
        for level in 1..volume.levels.len() {
            let size = (volume.size >> level).max(1);
            let groups = size.div_ceil(WORKGROUP);
            let target = render_device.create_bind_group(
                Some("cloud_noise_mip_output"),
                &output_layout,
                &BindGroupEntries::single(&volume.levels[level]),
            );
            let source = render_device.create_bind_group(
                Some("cloud_noise_mip_source"),
                &source_layout,
                &BindGroupEntries::single(&volume.levels[level - 1]),
            );
            let mut pass = ctx
                .command_encoder()
                .begin_compute_pass(&ComputePassDescriptor {
                    label: Some("cloud_noise_mip"),
                    ..default()
                });
            pass.set_pipeline(downsample);
            pass.set_bind_group(0, &target, &[]);
            pass.set_bind_group(1, &source, &[]);
            pass.dispatch_workgroups(groups, groups, groups);
        }
    }
    noise.ready = true;
}

/// Logs once when the noise is in place.
fn report(noise: Option<Res<CloudNoise>>, mut reported: Local<bool>) {
    if !*reported && noise.is_some_and(|noise| noise.ready) {
        info!("cloud noise generated: shape {SHAPE_SIZE}³, detail {DETAIL_SIZE}³, with mips");
        *reported = true;
    }
}
