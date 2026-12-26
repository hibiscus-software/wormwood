/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Temporal resolve of the traced clouds, one fragment per trace pixel.
//
// Last frame's resolved clouds are found by reprojection: the point at the
// pixel's cloud distance, moved back by the cloud drift (the cloud mass
// moves with the wind, the sky behind it does not), through last frame's
// unjittered view-projection. The history is then clipped to the variance
// box of this frame's 3x3 neighbourhood in YCoCg (Salvi 2016), which
// removes ghosts, and blended in at `clouds.history_blend`. History is
// dropped when the view changed size, the point left the screen, or the
// march limit (scene or sky) differs, which marks a disocclusion. The
// trace's rays and its limits are the same every frame for a still view
// (`march.wesl`), so a still view keeps its history everywhere.
//
// Pixels of different kinds do not mix. The trace has hard edges where the
// march limit jumps: at the horizon above all, where the last climbing row
// is marched as sky and the first falling row ends at whatever stands
// there. So the variance box is built only from neighbours whose limit is
// this pixel's, and the history is read only from texels whose limit is
// this pixel's. (Without that, a view that tilted carried the sky's row
// into the row below it on every near surface: a pale line across the
// screen at the horizon, `docs/decisions/0057-horizon-line.md`.)
//
// Output 0: resolved light and transmittance.
// Output 1: resolved cloud distance and this frame's march limit, m.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;
import super::types::{CloudFrame, CloudView};

@group(1) @binding(0) var<uniform> clouds: CloudFrame;
@group(1) @binding(1) var<uniform> cloud_view: CloudView;
@group(1) @binding(2) var trace_light: texture_2d<f32>;
@group(1) @binding(3) var trace_depth: texture_2d<f32>;
@group(1) @binding(4) var history_light: texture_2d<f32>;
@group(1) @binding(5) var history_depth: texture_2d<f32>;
@group(1) @binding(6) var linear_sampler: sampler;

// Width of the variance box, standard deviations.
const CLIP_GAMMA: f32 = 1.25;
// Relative change of the march limit that counts as a disocclusion.
const LIMIT_TOLERANCE: f32 = 0.1;

struct ResolveOutput {
    @location(0) light: vec4<f32>,
    @location(1) depth: vec2<f32>,
}

fn to_ycocg(c: vec4<f32>) -> vec4<f32> {
    return vec4(
        0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
        0.5 * c.r - 0.5 * c.b,
        -0.25 * c.r + 0.5 * c.g - 0.25 * c.b,
        c.a,
    );
}

fn from_ycocg(c: vec4<f32>) -> vec4<f32> {
    return vec4(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z, c.w);
}

// Catmull-Rom sampling of the history in five bilinear taps (the corners
// dropped): sharper than bilinear, so the history does not blur when it is
// resampled every frame.
fn sample_history(uv: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
    let position = uv * size;
    let center = floor(position - 0.5) + 0.5;
    let f = position - center;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let p0 = (center - 1.0) / size;
    let p3 = (center + 2.0) / size;
    let p12 = (center + w2 / w12) / size;
    var sum = textureSampleLevel(history_light, linear_sampler, vec2(p12.x, p0.y), 0.0) * (w12.x * w0.y);
    sum += textureSampleLevel(history_light, linear_sampler, vec2(p0.x, p12.y), 0.0) * (w0.x * w12.y);
    sum += textureSampleLevel(history_light, linear_sampler, p12, 0.0) * (w12.x * w12.y);
    sum += textureSampleLevel(history_light, linear_sampler, vec2(p3.x, p12.y), 0.0) * (w3.x * w12.y);
    sum += textureSampleLevel(history_light, linear_sampler, vec2(p12.x, p3.y), 0.0) * (w12.x * w3.y);
    let weight = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(sum / weight, vec4(0.0));
}

// Moves `history` towards the box centre until it lies inside the box.
fn clip_to_box(low: vec4<f32>, high: vec4<f32>, history: vec4<f32>) -> vec4<f32> {
    let center = 0.5 * (low + high);
    let extent = 0.5 * (high - low) + 1e-5;
    let offset = history - center;
    let units = abs(offset / extent);
    let most = max(max(units.x, units.y), max(units.z, units.w));
    return select(history, center + offset / most, most > 1.0);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> ResolveOutput {
    let pixel = vec2<i32>(in.position.xy);
    let size = vec2<i32>(cloud_view.trace_size);
    let current = textureLoad(trace_light, pixel, 0);
    let current_depth = textureLoad(trace_depth, pixel, 0).xy;
    var out: ResolveOutput;
    out.light = current;
    out.depth = current_depth;
    if (cloud_view.history_valid == 0u) {
        return out;
    }

    // Where this pixel's clouds were last frame.
    let uv = (floor(in.position.xy) + 0.5) / cloud_view.trace_size;
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let near = cloud_view.ray_from_clip * vec4(ndc, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w);
    var point = view.world_position + ray * current_depth.x;
    if (current.a < 0.999) {
        // The weather offset wraps by its tile; take the short way round.
        var drift = clouds.weather_offset - clouds.previous_weather_offset;
        drift -= clouds.weather_tile * round(drift / clouds.weather_tile);
        point = vec3(point.x - drift.x, point.y, point.z - drift.y);
    }
    let clip = cloud_view.previous_clip_from_world * vec4(point, 1.0);
    if (clip.w <= 0.0) {
        return out;
    }
    let previous_uv = vec2(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
    if (any(previous_uv < vec2(0.0)) || any(previous_uv > vec2(1.0))) {
        return out;
    }
    // The four history texels round that place, and which of them are of
    // this pixel's kind.
    let tolerance = LIMIT_TOLERANCE * current_depth.y;
    let corner = previous_uv * cloud_view.trace_size - 0.5;
    let base = vec2<i32>(floor(corner));
    let f = corner - floor(corner);
    var alike = 0;
    var alike_weight = 0.0;
    var alike_light = vec4(0.0);
    var alike_distance = 0.0;
    for (var i = 0; i < 4; i++) {
        let offset = vec2(i & 1, i >> 1u);
        let q = clamp(base + offset, vec2(0), size - 1);
        let depth = textureLoad(history_depth, q, 0).xy;
        if (abs(depth.y - current_depth.y) > tolerance) {
            continue;
        }
        // Never quite nothing, so that a texel the place lies exactly on
        // the far side of still counts when it is the only one alike.
        let w = max(select(1.0 - f.x, f.x, offset.x == 1) * select(1.0 - f.y, f.y, offset.y == 1), 1e-4);
        alike += 1;
        alike_weight += w;
        alike_light += textureLoad(history_light, q, 0) * w;
        alike_distance += depth.x * w;
    }
    if (alike == 0) {
        return out;
    }
    let previous_distance = alike_distance / alike_weight;
    var previous_light = alike_light / alike_weight;
    if (alike == 4) {
        previous_light = sample_history(previous_uv, cloud_view.trace_size);
    }

    // Variance box of this frame's neighbours of the same kind.
    var mean = vec4(0.0);
    var square = vec4(0.0);
    var count = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let q = clamp(pixel + vec2(dx, dy), vec2(0), size - 1);
            if (abs(textureLoad(trace_depth, q, 0).y - current_depth.y) > tolerance) {
                continue;
            }
            let c = to_ycocg(textureLoad(trace_light, q, 0));
            mean += c;
            square += c * c;
            count += 1.0;
        }
    }
    mean /= count;
    let sigma = sqrt(max(square / count - mean * mean, vec4(0.0)));
    let history = to_ycocg(previous_light);
    let clipped = clip_to_box(mean - CLIP_GAMMA * sigma, mean + CLIP_GAMMA * sigma, history);

    let resolved = from_ycocg(mix(clipped, to_ycocg(current), clouds.history_blend));
    out.light = vec4(max(resolved.rgb, vec3(0.0)), clamp(resolved.a, 0.0, 1.0));
    out.depth = vec2(mix(previous_distance, current_depth.x, clouds.history_blend), current_depth.y);
    return out;
}
