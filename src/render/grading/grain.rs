/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Film grain: a fullscreen pass after the tone curve that adds animated,
//! luminance-only, roughly Gaussian noise in display-encoded space. Bevy
//! 0.20 has no grain of its own. Built like Bevy's custom post-processing
//! example: a `post_process_write` in `Core3dSystems::PostProcess`, after
//! tonemapping.

use bevy::{
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d, tonemapping::tonemapping},
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            binding_types::{texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, ViewQuery},
        view::{ExtractedView, ViewTarget},
    },
};

const SHADER: &str = "shaders/render/grain.wesl";

/// Grain on a camera. Kept up to date by the grading module; removing it
/// turns the pass off.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct FilmGrain {
    /// Standard deviation of the noise in display-encoded mid-grey.
    pub strength: f32,
    /// Frame number: the grain changes every frame.
    pub frame: u32,
}

#[derive(Resource)]
struct GrainPipeline {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    fullscreen: FullscreenShader,
}

#[derive(Component)]
struct GrainPipelineId(CachedRenderPipelineId);

pub(super) fn build(app: &mut App) {
    app.add_plugins((
        ExtractComponentPlugin::<FilmGrain>::default(),
        UniformComponentPlugin::<FilmGrain>::default(),
    ));
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedRenderPipelines<GrainPipeline>>()
        .add_systems(RenderStartup, init_pipeline)
        .add_systems(Render, prepare_pipelines.in_set(RenderSystems::Prepare))
        .add_systems(
            Core3d,
            film_grain
                .after(tonemapping)
                .in_set(Core3dSystems::PostProcess),
        );
}

fn init_pipeline(
    mut commands: Commands,
    fullscreen: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    commands.insert_resource(GrainPipeline {
        layout: BindGroupLayoutDescriptor::new(
            "film_grain_layout",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    uniform_buffer::<FilmGrain>(true),
                ),
            ),
        ),
        shader: asset_server.load(SHADER),
        fullscreen: fullscreen.clone(),
    });
}

impl SpecializedRenderPipeline for GrainPipeline {
    type Key = TextureFormat;

    fn specialize(&self, format: Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("film_grain_pipeline".into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                targets: vec![Some(ColorTargetState {
                    format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }
}

fn prepare_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<GrainPipeline>>,
    pipeline: Option<Res<GrainPipeline>>,
    views: Query<(Entity, &ExtractedView), With<FilmGrain>>,
) {
    let Some(pipeline) = pipeline else {
        return;
    };
    for (entity, view) in &views {
        let id = pipelines.specialize(&pipeline_cache, &pipeline, view.target_format);
        commands.entity(entity).insert(GrainPipelineId(id));
    }
}

fn film_grain(
    view: ViewQuery<(
        &ViewTarget,
        &GrainPipelineId,
        &DynamicUniformIndex<FilmGrain>,
    )>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<GrainPipeline>>,
    uniforms: Res<ComponentUniforms<FilmGrain>>,
    mut ctx: RenderContext,
) {
    let Some(pipeline) = pipeline else {
        return;
    };
    let (target, pipeline_id, uniform_index) = view.into_inner();
    let (Some(render_pipeline), Some(uniform)) = (
        pipeline_cache.get_render_pipeline(pipeline_id.0),
        uniforms.uniforms().binding(),
    ) else {
        return;
    };
    let post_process = target.post_process_write();
    let bind_group = ctx.render_device().create_bind_group(
        Some("film_grain_bind_group"),
        &pipeline_cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((post_process.source, uniform)),
    );

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "film_grain");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("film_grain_pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: post_process.destination,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(render_pipeline);
        pass.set_bind_group(0, &bind_group, &[uniform_index.index()]);
        pass.draw(0..3, 0..1);
    }
    time_span.end(ctx.command_encoder());
}
