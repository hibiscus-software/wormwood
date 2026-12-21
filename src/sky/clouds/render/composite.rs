/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The composite: a fullscreen pass at full resolution that blends the
//! clouds over the scene (`shaders/clouds/composite.wesl`), before the
//! height fog so mist and haze lie in front of them.

use bevy::{
    core_pipeline::{Core3dSystems, schedule::Core3d},
    pbr::MeshViewBindGroup,
    prelude::*,
    render::{
        diagnostic::RecordDiagnostics,
        extract_component::{ComponentUniforms, DynamicUniformIndex},
        render_resource::*,
        renderer::{RenderContext, ViewQuery},
        view::ViewTarget,
    },
};

use super::{CloudFrameBuffer, CloudPipelineIds, CloudPipelines, CloudTargets, CloudView};
use crate::sky::fog::FogPass;

pub(super) const SHADER: &str = "shaders/clouds/composite.wesl";

pub(super) fn build(render_app: &mut SubApp) {
    render_app.add_systems(
        Core3d,
        cloud_composite
            .after(Core3dSystems::MainPass)
            .before(FogPass)
            .before(Core3dSystems::EarlyPostProcess),
    );
}

type CompositeView = (
    &'static ViewTarget,
    &'static CloudTargets,
    &'static CloudPipelineIds,
    &'static DynamicUniformIndex<CloudView>,
    &'static MeshViewBindGroup,
);

pub(super) fn cloud_composite(
    view: ViewQuery<CompositeView>,
    pipeline_cache: Res<PipelineCache>,
    pipelines: Option<Res<CloudPipelines>>,
    frame: Res<CloudFrameBuffer>,
    view_uniforms: Res<ComponentUniforms<CloudView>>,
    mut ctx: RenderContext,
) {
    let Some(pipelines) = pipelines else {
        return;
    };
    let (target, targets, ids, view_index, view_bind_group) = view.into_inner();
    let (Some(pipeline), Some(frame_binding), Some(view_binding)) = (
        pipeline_cache.get_render_pipeline(ids.composite),
        frame.0.binding(),
        view_uniforms.uniforms().binding(),
    ) else {
        return;
    };
    let bind_group = ctx.render_device().create_bind_group(
        Some("cloud_composite_bind_group"),
        &pipeline_cache.get_bind_group_layout(&pipelines.composite_layout),
        &BindGroupEntries::sequential((
            frame_binding,
            view_binding,
            &targets.color.default_view,
            &targets.depth.default_view,
            &pipelines.linear_sampler,
        )),
    );

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "cloud_composite");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("cloud_composite_pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target.main_texture_view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &view_bind_group.main, &view_bind_group.main_offsets);
        pass.set_bind_group(1, &bind_group, &[view_index.index()]);
        pass.draw(0..3, 0..1);
    }
    time_span.end(ctx.command_encoder());
}
