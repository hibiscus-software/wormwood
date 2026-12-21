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
        diagnostic::RecordDiagnostics,
        extract_component::{ComponentUniforms, DynamicUniformIndex},
        render_asset::RenderAssets,
        render_resource::*,
        renderer::{RenderContext, ViewQuery},
        texture::GpuImage,
        view::ViewDepthStencilTexture,
    },
};

use super::{
    BlueNoise, CloudFrameBuffer, CloudPipelineIds, CloudPipelines, CloudSkyMap, CloudTargets,
    CloudView, ExtractedWeatherMap, composite::cloud_composite,
};
use crate::sky::clouds::noise::CloudNoise;

pub(super) const SHADER: &str = "shaders/clouds/march.wesl";

pub(super) fn build(render_app: &mut SubApp) {
    render_app.add_systems(
        Core3d,
        cloud_march
            .after(Core3dSystems::MainPass)
            .before(cloud_composite),
    );
}

type MarchView = (
    &'static CloudTargets,
    &'static CloudPipelineIds,
    &'static DynamicUniformIndex<CloudView>,
    &'static MeshViewBindGroup,
    &'static ViewDepthStencilTexture,
    &'static CloudSkyMap,
);

#[expect(clippy::too_many_arguments, reason = "a render system's inputs")]
fn cloud_march(
    view: ViewQuery<MarchView>,
    pipeline_cache: Res<PipelineCache>,
    pipelines: Option<Res<CloudPipelines>>,
    frame: Res<CloudFrameBuffer>,
    view_uniforms: Res<ComponentUniforms<CloudView>>,
    noise: Option<Res<CloudNoise>>,
    (blue_noise, weather_map): (Option<Res<BlueNoise>>, Option<Res<ExtractedWeatherMap>>),
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    let (Some(pipelines), Some(noise), Some(blue_noise), Some(weather_map)) =
        (pipelines, noise, blue_noise, weather_map)
    else {
        return;
    };
    if !noise.ready {
        return;
    }
    let (targets, ids, view_index, view_bind_group, depth, sky_map) = view.into_inner();
    let (
        Some(pipeline),
        Some(frame_binding),
        Some(view_binding),
        Some(depth_view),
        Some(blue),
        Some(weather),
        Some(sky),
    ) = (
        pipeline_cache.get_render_pipeline(ids.march),
        frame.0.binding(),
        view_uniforms.uniforms().binding(),
        depth.attachment.depth_stencil_views().depth_only_view(),
        images.get(&blue_noise.0),
        images.get(&weather_map.0),
        images.get(sky_map.0),
    )
    else {
        return;
    };
    let bind_group = ctx.render_device().create_bind_group(
        Some("cloud_march_bind_group"),
        &pipeline_cache.get_bind_group_layout(&pipelines.march_layout),
        &BindGroupEntries::sequential((
            frame_binding,
            &noise.shape.view,
            &noise.detail.view,
            &pipelines.noise_sampler,
            &weather.texture_view,
            view_binding,
            depth_view,
            &blue.texture_view,
            &sky.texture_view,
            &pipelines.linear_sampler,
        )),
    );

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "cloud_march");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("cloud_march_pass"),
                color_attachments: &[
                    Some(RenderPassColorAttachment {
                        view: &targets.color.default_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(default()),
                            store: StoreOp::Store,
                        },
                    }),
                    Some(RenderPassColorAttachment {
                        view: &targets.depth.default_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(default()),
                            store: StoreOp::Store,
                        },
                    }),
                ],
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
