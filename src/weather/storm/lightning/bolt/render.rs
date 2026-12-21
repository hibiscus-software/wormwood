/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The bolt pass: one instanced draw of the lit channel pieces into the
//! main colour target, added to the scene and depth-tested against it,
//! after the temporal anti-aliasing and before bloom and the tone curve
//! (where the rain is drawn, and for the same reason: a stroke is one
//! frame's event).

use bevy::{
    core_pipeline::{Core3dSystems, core_3d::CORE_3D_DEPTH_FORMAT, schedule::Core3d},
    mesh::VertexBufferLayout,
    pbr::{
        MeshPipelineSystems, MeshPipelineViewLayoutKey, MeshPipelineViewLayouts, MeshViewBindGroup,
        ViewKeyCache,
    },
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::ExtractComponentPlugin,
        extract_resource::ExtractResourcePlugin,
        render_resource::*,
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget},
    },
};

use super::{BoltFrame, BoltPiece, BoltView};

const SHADER: &str = "shaders/weather/lightning/bolt.wesl";

/// The lit pieces in a vertex buffer, one instance each.
#[derive(Resource)]
struct BoltBuffer(RawBufferVec<BoltPiece>);

impl Default for BoltBuffer {
    fn default() -> Self {
        Self(RawBufferVec::new(BufferUsages::VERTEX))
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct BoltPipelineKey {
    view_key: MeshPipelineViewLayoutKey,
    target_format: TextureFormat,
}

#[derive(Component)]
struct BoltPipelineId(CachedRenderPipelineId);

#[derive(Resource)]
struct BoltPipeline {
    mesh_view_layouts: MeshPipelineViewLayouts,
    shader: Handle<Shader>,
}

pub(super) fn build(app: &mut App) {
    app.add_plugins((
        ExtractResourcePlugin::<BoltFrame>::default(),
        ExtractComponentPlugin::<BoltView>::default(),
    ));

    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedRenderPipelines<BoltPipeline>>()
        .init_resource::<BoltBuffer>()
        .add_systems(RenderStartup, init_pipeline.after(MeshPipelineSystems))
        .add_systems(
            Render,
            (
                write_pieces.in_set(RenderSystems::PrepareResources),
                prepare_pipelines.in_set(RenderSystems::Prepare),
            ),
        )
        .add_systems(
            Core3d,
            bolts
                .after(Core3dSystems::EarlyPostProcess)
                .before(Core3dSystems::PostProcess),
        );
}

fn write_pieces(
    frame: Res<BoltFrame>,
    mut buffer: ResMut<BoltBuffer>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) {
    if frame.pieces.is_empty() && buffer.0.is_empty() {
        return;
    }
    buffer.0.clear();
    buffer.0.values_mut().extend_from_slice(&frame.pieces);
    buffer.0.write_buffer(&render_device, &render_queue);
}

fn init_pipeline(
    mut commands: Commands,
    mesh_view_layouts: Res<MeshPipelineViewLayouts>,
    asset_server: Res<AssetServer>,
) {
    commands.insert_resource(BoltPipeline {
        mesh_view_layouts: mesh_view_layouts.clone(),
        shader: asset_server.load(SHADER),
    });
}

impl SpecializedRenderPipeline for BoltPipeline {
    type Key = BoltPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let view_layout = self.mesh_view_layouts.get_view_layout(key.view_key);
        RenderPipelineDescriptor {
            label: Some("bolt_pipeline".into()),
            layout: vec![view_layout.main_layout],
            vertex: VertexState {
                shader: self.shader.clone(),
                shader_defs: Vec::new(),
                entry_point: Some("vertex".into()),
                // One piece per instance: its start and light, its end.
                buffers: vec![VertexBufferLayout::from_vertex_formats(
                    VertexStepMode::Instance,
                    [VertexFormat::Float32x4, VertexFormat::Float32x4],
                )],
                constants: Vec::new(),
            },
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState {
                    format: key.target_format,
                    // Light adds to the scene.
                    blend: Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::One,
                            dst_factor: BlendFactor::One,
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
    mut pipelines: ResMut<SpecializedRenderPipelines<BoltPipeline>>,
    pipeline: Option<Res<BoltPipeline>>,
    views: Query<(Entity, &ExtractedView, &Msaa), With<BoltView>>,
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
        let id = pipelines.specialize(
            &pipeline_cache,
            &pipeline,
            BoltPipelineKey {
                view_key: (*mesh_key).into(),
                target_format: view.target_format,
            },
        );
        commands.entity(entity).insert(BoltPipelineId(id));
    }
}

/// What the pass reads from each view.
type BoltViewQuery = (
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static BoltPipelineId,
    &'static MeshViewBindGroup,
);

fn bolts(
    view: ViewQuery<BoltViewQuery, With<BoltView>>,
    pipeline_cache: Res<PipelineCache>,
    buffer: Res<BoltBuffer>,
    mut ctx: RenderContext,
) {
    if buffer.0.is_empty() {
        return;
    }
    let (target, depth, id, view_bind_group) = view.into_inner();
    let (Some(pipeline), Some(pieces)) =
        (pipeline_cache.get_render_pipeline(id.0), buffer.0.buffer())
    else {
        return;
    };

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "lightning_bolts");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("lightning_bolts"),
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
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(0, *pieces.slice(..));
        pass.draw(0..6, 0..buffer.0.len() as u32);
    }
    time_span.end(ctx.command_encoder());
}
