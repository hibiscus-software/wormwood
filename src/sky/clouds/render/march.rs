/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ray march: a fullscreen pass at trace resolution
//! (`shaders/clouds/march.wesl`). It binds the mesh view bind group
//! (lights, the atmosphere's transmittance LUT, the view) and the cloud
//! group: the frame and view uniforms, the noise volumes, the weather map,
//! the depth buffer, the blue noise and the sky cubemap.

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

use crate::sky::ambient::AmbientPass;

use super::{
    CloudBindGroups, CloudPipelineIds, CloudTargets, CloudView, fullscreen_pass, overwrite,
    resolve::cloud_resolve,
};

pub(super) const SHADER: &str = "shaders/clouds/march.wesl";

pub(super) fn build(render_app: &mut SubApp) {
    render_app.add_systems(
        Core3d,
        cloud_march
            .after(Core3dSystems::MainPass)
            .after(AmbientPass)
            .before(cloud_resolve),
    );
}

type MarchView = (
    &'static CloudTargets,
    &'static CloudPipelineIds,
    &'static CloudBindGroups,
    &'static DynamicUniformIndex<CloudView>,
    &'static MeshViewBindGroup,
);

pub(super) fn cloud_march(
    view: ViewQuery<MarchView>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (targets, ids, bind_groups, view_index, view_bind_group) = view.into_inner();
    let Some(pipeline) = pipeline_cache.get_render_pipeline(ids.march) else {
        return;
    };
    fullscreen_pass(
        &mut ctx,
        "cloud_march",
        &[
            overwrite(&targets.color.default_view),
            overwrite(&targets.depth.default_view),
        ],
        pipeline,
        view_bind_group,
        &bind_groups.march,
        view_index.index(),
    );
}
