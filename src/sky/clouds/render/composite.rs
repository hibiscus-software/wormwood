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
        extract_component::DynamicUniformIndex,
        render_resource::*,
        renderer::{RenderContext, ViewQuery},
        view::ViewTarget,
    },
};

use super::{CloudBindGroups, CloudPipelineIds, CloudView, fullscreen_pass};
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
    &'static CloudPipelineIds,
    &'static CloudBindGroups,
    &'static DynamicUniformIndex<CloudView>,
    &'static MeshViewBindGroup,
);

pub(super) fn cloud_composite(
    view: ViewQuery<CompositeView>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (target, ids, bind_groups, view_index, view_bind_group) = view.into_inner();
    let Some(pipeline) = pipeline_cache.get_render_pipeline(ids.composite) else {
        return;
    };
    fullscreen_pass(
        &mut ctx,
        "cloud_composite",
        &[Some(RenderPassColorAttachment {
            view: target.main_texture_view(),
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Load,
                store: StoreOp::Store,
            },
        })],
        pipeline,
        view_bind_group,
        &bind_groups.composite,
        view_index.index(),
    );
}
