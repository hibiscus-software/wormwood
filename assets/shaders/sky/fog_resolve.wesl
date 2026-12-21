/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Height fog, half resolution: temporal accumulation of the direct light.
//
// Each pixel's ray end (scene or far limit) is reprojected with last
// frame's unjittered view-projection. The history is clamped to this
// frame's 3x3 neighbourhood (the jitter along the ray is the only noise, so
// a min-max box is enough) and dropped where it left the screen or its ray
// length differs by more than 10% (a disocclusion, or the other side of an
// edge).
//
// Output: the accumulated light (rgb) and this frame's ray length (a).

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;
import super::fog_medium::FogView;

@group(1) @binding(1) var<uniform> fog_view: FogView;
@group(1) @binding(2) var current_light: texture_2d<f32>;
@group(1) @binding(3) var history_light: texture_2d<f32>;
@group(1) @binding(4) var linear_sampler: sampler;

// Weight of this frame against the history.
const BLEND: f32 = 0.15;
// Relative change of the ray length that rejects the history.
const LENGTH_TOLERANCE: f32 = 0.1;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.position.xy);
    let size = vec2<i32>(textureDimensions(current_light));
    let current = textureLoad(current_light, pixel, 0);
    if (fog_view.history_valid == 0u) {
        return current;
    }

    // Where this pixel's ray end was on screen last frame.
    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(size);
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let near = fog_view.world_from_clip * vec4(ndc, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w - view.world_position);
    let point = view.world_position + ray * current.a;
    let clip = fog_view.previous_clip_from_world * vec4(point, 1.0);
    if (clip.w <= 0.0) {
        return current;
    }
    let previous_uv = vec2(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
    if (any(previous_uv < vec2(0.0)) || any(previous_uv > vec2(1.0))) {
        return current;
    }
    let history = textureSampleLevel(history_light, linear_sampler, previous_uv, 0.0);
    if (abs(history.a - current.a) > LENGTH_TOLERANCE * current.a) {
        return current;
    }

    var low = current.rgb;
    var high = current.rgb;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let c = textureLoad(current_light, clamp(pixel + vec2(dx, dy), vec2(0), size - 1), 0).rgb;
            low = min(low, c);
            high = max(high, c);
        }
    }
    let clamped = clamp(history.rgb, low, high);
    return vec4(mix(clamped, current.rgb, BLEND), current.a);
}
