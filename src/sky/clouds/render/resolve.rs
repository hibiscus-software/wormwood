/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Temporal resolve at trace resolution (`shaders/clouds/resolve.wesl`):
//! this frame's trace blended with last frame's resolved clouds,
//! reprojected through the cloud distance and the cloud drift.

use bevy::{
    core_pipeline::{Core3dSystems, schedule::Core3d},
    pbr::MeshViewBindGroup,
    prelude::*,
    render::{
        extract_component::DynamicUniformIndex,
        render_resource::*,
        renderer::{RenderContext, ViewQuery},
    },
};

use super::{
    CloudBindGroups, CloudPipelineIds, CloudTargets, CloudView, composite::cloud_composite,
    fullscreen_pass, overwrite,
};

pub(super) const SHADER: &str = "shaders/clouds/resolve.wesl";

pub(super) fn build(render_app: &mut SubApp) {
    render_app.add_systems(
        Core3d,
        cloud_resolve
            .after(Core3dSystems::MainPass)
            .before(cloud_composite),
    );
}

type ResolveView = (
    &'static CloudTargets,
    &'static CloudPipelineIds,
    &'static CloudBindGroups,
    &'static DynamicUniformIndex<CloudView>,
    &'static MeshViewBindGroup,
);

pub(super) fn cloud_resolve(
    view: ViewQuery<ResolveView>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (targets, ids, bind_groups, view_index, view_bind_group) = view.into_inner();
    let Some(pipeline) = pipeline_cache.get_render_pipeline(ids.resolve) else {
        return;
    };
    fullscreen_pass(
        &mut ctx,
        "cloud_resolve",
        &[
            overwrite(&targets.resolved_color.default_view),
            overwrite(&targets.resolved_depth.default_view),
        ],
        pipeline,
        view_bind_group,
        &bind_groups.resolve,
        view_index.index(),
    );
}
