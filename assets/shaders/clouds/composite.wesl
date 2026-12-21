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
//
// Aerial perspective: between the eye and the cloud the atmosphere takes
// away part of the cloud's light (transmittance T_ap, from ratios of the
// transmittance LUT) and adds its own in-scattering, the share of the sky's
// radiance S in that direction that lies in front of the cloud:
// L = L_c T_ap + (1 - T_c) S (1 - T_ap) / (1 - T_sky), where T_sky is the
// transmittance of the whole path to space. Distant clouds fade into the
// horizon sky as distant terrain does.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::render::mesh_view_bindings::{
    view, atmosphere, atmosphere_transmittance_texture, atmosphere_transmittance_sampler
};
import bevy_pbr::atmosphere::{
    functions::clamp_to_surface,
    bruneton_functions::transmittance_lut_r_mu_to_uv,
};
import super::types::{CloudFrame, CloudView, MAX_DISTANCE, is_grey_view};

@group(1) @binding(0) var<uniform> clouds: CloudFrame;
@group(1) @binding(1) var<uniform> cloud_view: CloudView;
@group(1) @binding(2) var cloud_light: texture_2d<f32>;
@group(1) @binding(3) var cloud_depth: texture_2d<f32>;
@group(1) @binding(4) var linear_sampler: sampler;
@group(1) @binding(5) var scene_depth: texture_depth_2d;
@group(1) @binding(6) var sky_map: texture_cube<f32>;

// Distances over which aerial perspective fades in, metres.
const AERIAL_FADE: vec2<f32> = vec2(1000.0, 4000.0);
// How fast a trace pixel's weight falls with the relative mismatch of its
// march limit: e^(-40 * 0.05) = 0.14 at 5%.
const DEPTH_SHARPNESS: f32 = 40.0;

// Transmittance of the atmosphere from `position` along `direction` out to
// space (the LUT is only valid for rays that miss the ground).
fn transmittance_to_space(position: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
@if(ATMOSPHERE) {
    let p = clamp_to_surface(atmosphere, (atmosphere.world_to_atmosphere * vec4(position, 1.0)).xyz);
    let r = length(p);
    let mu = dot(direction, normalize(p));
    let uv = transmittance_lut_r_mu_to_uv(atmosphere, r, mu);
    return textureSampleLevel(atmosphere_transmittance_texture, atmosphere_transmittance_sampler, uv, 0.0).rgb;
}
@if(!ATMOSPHERE) {
    return vec3(1.0);
}
}

// Aerial perspective in front of a cloud at `distance` along `ray`: the
// atmosphere's transmittance to it, and the share of the sky's in-scattered
// radiance that lies in front of it.
struct AerialPerspective {
    transmittance: vec3<f32>,
    inscatter_share: vec3<f32>,
}

fn aerial_perspective(eye: vec3<f32>, ray: vec3<f32>, distance: f32) -> AerialPerspective {
    let cloud = eye + ray * distance;
    var transmittance: vec3<f32>;
    var to_space: vec3<f32>;
    if (ray.y >= 0.0) {
        to_space = transmittance_to_space(eye, ray);
        transmittance = to_space / max(transmittance_to_space(cloud, ray), vec3(1e-6));
    } else {
        // Looking down (from above the layer): the same path seen the other
        // way, towards space through the eye.
        transmittance = transmittance_to_space(cloud, -ray) / max(transmittance_to_space(eye, -ray), vec3(1e-6));
        to_space = vec3(0.0);
    }
    // The LUT ratio is ill-conditioned for near-horizontal rays and short
    // paths (a bright line along the horizon from inside the layer); the
    // true effect over the first kilometres is a few percent, so fade in.
    let reach = smoothstep(AERIAL_FADE.x, AERIAL_FADE.y, distance);
    transmittance = mix(vec3(1.0), clamp(transmittance, vec3(0.0), vec3(1.0)), reach);
    let share = clamp((1.0 - transmittance) / max(1.0 - to_space, vec3(1e-4)), vec3(0.0), vec3(1.0));
    return AerialPerspective(transmittance, share);
}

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
    let clouds_here = select(best, sum / weight_sum, weight_sum > 1e-4);
    if (clouds_here.a >= 0.999) {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    if (is_grey_view(clouds.debug_view)) {
        return clouds_here;
    }

    // The cloud distance, from the nearest trace pixel (it is smooth inside
    // a cloud; the light carries the edges).
    let nearest = clamp(vec2<i32>(in.uv * cloud_view.trace_size), vec2(0), size - 1);
    let cloud_distance = textureLoad(cloud_depth, nearest, 0).x;
    let ndc = vec2(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let near = cloud_view.world_from_clip * vec4(ndc, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w - view.world_position);
    let aerial = aerial_perspective(view.world_position, ray, cloud_distance);
    let sky = textureSampleLevel(sky_map, linear_sampler, vec3(ray.xy, -ray.z), 0.0).rgb * view.exposure;
    let light = clouds_here.rgb * aerial.transmittance
        + (1.0 - clouds_here.a) * sky * aerial.inscatter_share;
    return vec4(light, clouds_here.a);
}
