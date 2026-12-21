/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rain pass: an instanced draw of streak quads and one of splash
//! quads into the main colour target, depth-tested against the scene,
//! after the temporal anti-aliasing and before bloom and the tone curve.
//!
//! It sits after TAA because a streak is in a different place every frame:
//! the history blend would keep a tenth of each and smear the rest into a
//! flickering veil. Drawn after it, with the view's own jittered matrices
//! against the jittered depth, every streak is one frame's sharp trace.
//!
//! The pass binds the mesh view bind group (the view and the lights) like
//! the fog, plus its own group: [`RainFrame`], the gust texture, the cover
//! depth of the cover camera (rendered earlier in the same frame), the sky
//! light constants and the terrain's heightfield.

use bevy::{
    core_pipeline::{Core3dSystems, core_3d::CORE_3D_DEPTH_FORMAT, schedule::Core3d},
    pbr::{
        MeshPipelineSystems, MeshPipelineViewLayoutKey, MeshPipelineViewLayouts, MeshViewBindGroup,
        ViewKeyCache,
    },
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::ExtractComponentPlugin,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        texture::GpuImage,
        view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget},
    },
};

use super::{RainFrame, RainGround, RainView};
use crate::{
    sky::SkyConstants, weather::precipitation::occlusion::RainCoverView, world::wind::WindGusts,
};

const SHADER: &str = "shaders/weather/rain.wesl";
const SPLASH_SHADER: &str = "shaders/weather/splash.wesl";

/// The gust texture, extracted.
#[derive(Resource, Clone, Debug, ExtractResource)]
#[extract_app(RenderApp)]
struct RainGusts(Handle<Image>);

/// [`RainFrame`] in a uniform buffer.
#[derive(Resource, Default)]
struct RainFrameBuffer(UniformBuffer<RainFrame>);

#[derive(Clone, PartialEq, Eq, Hash)]
struct RainPipelineKey {
    view_key: MeshPipelineViewLayoutKey,
    target_format: TextureFormat,
    /// The splashes' pipeline, not the streaks'.
    splash: bool,
}

#[derive(Component)]
struct RainPipelineId {
    streaks: CachedRenderPipelineId,
    splashes: CachedRenderPipelineId,
}

#[derive(Resource)]
struct RainPipeline {
    mesh_view_layouts: MeshPipelineViewLayouts,
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    splash_shader: Handle<Shader>,
    /// Bound as the cover depth while the cover camera is off: all zero,
    /// which reads as open sky.
    no_cover: TextureView,
}

pub(super) fn build(app: &mut App) {
    app.add_plugins((
        ExtractResourcePlugin::<RainFrame>::default(),
        ExtractResourcePlugin::<RainGusts>::default(),
        ExtractResourcePlugin::<RainGround>::default(),
        ExtractComponentPlugin::<RainView>::default(),
    ))
    .add_systems(Update, follow_gusts);

    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedRenderPipelines<RainPipeline>>()
        .init_resource::<RainFrameBuffer>()
        .add_systems(RenderStartup, init_pipeline.after(MeshPipelineSystems))
        .add_systems(
            Render,
            (
                write_frame.in_set(RenderSystems::PrepareResources),
                prepare_pipelines.in_set(RenderSystems::Prepare),
            ),
        )
        .add_systems(
            Core3d,
            rain_streaks
                .after(Core3dSystems::EarlyPostProcess)
                .before(Core3dSystems::PostProcess),
        );
}

fn follow_gusts(mut commands: Commands, gusts: Option<Res<WindGusts>>) {
    if let Some(gusts) = gusts.filter(|gusts| gusts.is_changed()) {
        commands.insert_resource(RainGusts(gusts.0.clone()));
    }
}

fn write_frame(
    frame: Res<RainFrame>,
    mut buffer: ResMut<RainFrameBuffer>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) {
    buffer.0.set(*frame);
    buffer.0.write_buffer(&render_device, &render_queue);
}

fn init_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    mesh_view_layouts: Res<MeshPipelineViewLayouts>,
    asset_server: Res<AssetServer>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "rain_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::VERTEX_FRAGMENT,
            (
                uniform_buffer::<RainFrame>(false),
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                texture_depth_2d(),
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: false }),
            ),
        ),
    );
    let no_cover = render_device
        .create_texture(&TextureDescriptor {
            label: Some("rain_no_cover"),
            size: Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: CORE_3D_DEPTH_FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default());
    commands.insert_resource(RainPipeline {
        mesh_view_layouts: mesh_view_layouts.clone(),
        layout,
        shader: asset_server.load(SHADER),
        splash_shader: asset_server.load(SPLASH_SHADER),
        no_cover,
    });
}

impl SpecializedRenderPipeline for RainPipeline {
    type Key = RainPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let mut shader_defs = Vec::new();
        if key.view_key.contains(MeshPipelineViewLayoutKey::ATMOSPHERE) {
            shader_defs.push("ATMOSPHERE".into());
        }
        let view_layout = self.mesh_view_layouts.get_view_layout(key.view_key);
        let (label, shader) = if key.splash {
            ("rain_splashes_pipeline", &self.splash_shader)
        } else {
            ("rain_streaks_pipeline", &self.shader)
        };
        RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![view_layout.main_layout, self.layout.clone()],
            vertex: VertexState {
                shader: shader.clone(),
                shader_defs: shader_defs.clone(),
                entry_point: Some("vertex".into()),
                buffers: Vec::new(),
                constants: Vec::new(),
            },
            fragment: Some(FragmentState {
                shader: shader.clone(),
                shader_defs,
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState {
                    format: key.target_format,
                    // Premultiplied: streak + scene × (1 − alpha).
                    blend: Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::One,
                            dst_factor: BlendFactor::OneMinusSrcAlpha,
                            operation: BlendOperation::Add,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::Zero,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::Add,
                        },
                    }),
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            // Tested against the scene, never written (reverse-Z).
            depth_stencil: Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            ..default()
        }
    }
}

fn prepare_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<RainPipeline>>,
    pipeline: Option<Res<RainPipeline>>,
    views: Query<(Entity, &ExtractedView, &Msaa), With<RainView>>,
    view_key_cache: Res<ViewKeyCache>,
) {
    let Some(pipeline) = pipeline else {
        return;
    };
    for (entity, view, msaa) in &views {
        // The pass tests against the single-sampled depth buffer.
        if *msaa != Msaa::Off {
            continue;
        }
        let Some(mesh_key) = view_key_cache.get(&view.retained_view_entity) else {
            continue;
        };
        let mut specialize = |splash: bool| {
            pipelines.specialize(
                &pipeline_cache,
                &pipeline,
                RainPipelineKey {
                    view_key: (*mesh_key).into(),
                    target_format: view.target_format,
                    splash,
                },
            )
        };
        let id = RainPipelineId {
            streaks: specialize(false),
            splashes: specialize(true),
        };
        commands.entity(entity).insert(id);
    }
}

/// What the pass reads from each view.
type RainViewQuery = (
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static RainPipelineId,
    &'static MeshViewBindGroup,
    &'static SkyConstants,
);

#[expect(clippy::too_many_arguments, reason = "one pass's inputs")]
fn rain_streaks(
    view: ViewQuery<RainViewQuery, With<RainView>>,
    cover: Query<&ViewDepthStencilTexture, With<RainCoverView>>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<RainPipeline>>,
    frame: Res<RainFrame>,
    buffer: Res<RainFrameBuffer>,
    (gusts, ground): (Option<Res<RainGusts>>, Option<Res<RainGround>>),
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    if frame.count == 0 {
        return;
    }
    let (Some(pipeline), Some(gusts), Some(ground)) = (pipeline, gusts, ground) else {
        return;
    };
    let (target, depth, id, view_bind_group, constants) = view.into_inner();
    let (Some(streaks), Some(frame_binding), Some(gusts), Some(heightfield)) = (
        pipeline_cache.get_render_pipeline(id.streaks),
        buffer.0.binding(),
        images.get(&gusts.0),
        images.get(&ground.heightfield),
    ) else {
        return;
    };
    let splashes = pipeline_cache
        .get_render_pipeline(id.splashes)
        .filter(|_| frame.splash_count > 0);
    let cover = cover
        .single()
        .ok()
        .and_then(|cover| cover.attachment.depth_stencil_views().depth_only_view())
        .unwrap_or(&pipeline.no_cover);
    let bind_group = ctx.render_device().create_bind_group(
        Some("rain_bind_group"),
        &pipeline_cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((
            frame_binding,
            &gusts.texture_view,
            &gusts.sampler,
            cover,
            &constants.0.default_view,
            &heightfield.texture_view,
        )),
    );

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "rain_streaks");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("rain_streaks"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target.main_texture_view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_bind_group(0, &view_bind_group.main, &view_bind_group.main_offsets);
        pass.set_bind_group(1, &bind_group, &[]);
        // The splashes first: they are on the ground, behind the streaks.
        if let Some(splashes) = splashes {
            pass.set_pipeline(splashes);
            pass.draw(0..6, 0..frame.splash_count);
        }
        pass.set_pipeline(streaks);
        // Two boxes, interleaved: even instances near, odd far.
        pass.draw(0..6, 0..frame.count * 2);
    }
    time_span.end(ctx.command_encoder());
}
