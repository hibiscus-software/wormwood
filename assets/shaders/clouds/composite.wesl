/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Cloud composite: the resolved clouds over the scene, at full resolution.
// The blend state computes scene * transmittance + light.
//
// Upsampling is depth-aware: of the four trace pixels around this pixel,
// each counts by its bilinear weight times how well its march limit (the
// scene or the sky behind it) matches this pixel's scene distance, so a
// hill's silhouette does not bleed cloud onto the hill or hill onto the
// sky. When none match (a thin blade against the sky), the best-matching
// one is used.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;
import super::types::{CloudFrame, CloudView, MAX_DISTANCE};

@group(1) @binding(0) var<uniform> clouds: CloudFrame;
@group(1) @binding(1) var<uniform> cloud_view: CloudView;
@group(1) @binding(2) var cloud_light: texture_2d<f32>;
@group(1) @binding(3) var cloud_depth: texture_2d<f32>;
@group(1) @binding(4) var linear_sampler: sampler;
@group(1) @binding(5) var scene_depth: texture_depth_2d;

// How fast a trace pixel's weight falls with the relative mismatch of its
// march limit: e^(-40 * 0.05) = 0.14 at 5%.
const DEPTH_SHARPNESS: f32 = 40.0;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let depth = textureLoad(scene_depth, vec2<i32>(in.position.xy), 0);
    var distance = MAX_DISTANCE;
    if (depth > 0.0) {
        let ndc = vec2(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
        let hit = view.world_from_clip * vec4(ndc, depth, 1.0);
        distance = min(length(hit.xyz / hit.w - view.world_position), MAX_DISTANCE);
    }

    let size = vec2<i32>(cloud_view.trace_size);
    let position = in.uv * cloud_view.trace_size - 0.5;
    let base = vec2<i32>(floor(position));
    let f = position - floor(position);
    var sum = vec4(0.0);
    var weight_sum = 0.0;
    var best = vec4(0.0, 0.0, 0.0, 1.0);
    var best_mismatch = 1e30;
    for (var i = 0; i < 4; i++) {
        let offset = vec2(i & 1, i >> 1u);
        let q = clamp(base + offset, vec2(0), size - 1);
        let bilinear = select(1.0 - f.x, f.x, offset.x == 1) * select(1.0 - f.y, f.y, offset.y == 1);
        let c = textureLoad(cloud_light, q, 0);
        let limit = textureLoad(cloud_depth, q, 0).y;
        let mismatch = abs(limit - distance) / max(distance, 1.0);
        let w = (bilinear + 1e-3) * exp(-DEPTH_SHARPNESS * mismatch);
        sum += c * w;
        weight_sum += w;
        if (mismatch < best_mismatch) {
            best = c;
            best_mismatch = mismatch;
        }
    }
    return select(best, sum / weight_sum, weight_sum > 1e-4);
}
