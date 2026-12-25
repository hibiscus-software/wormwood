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
//
// Behind the volumetric layer, on sky pixels, lies the high cloud layer
// (`high.wesl`): its light is added through the volumetric layer's
// transmittance and it dims what is behind it (the sky, the sun, the
// stars).

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::render::mesh_view_bindings::{
    view, lights, atmosphere, atmosphere_transmittance_texture, atmosphere_transmittance_sampler
};
import bevy_pbr::atmosphere::{
    functions::clamp_to_surface,
    bruneton_functions::transmittance_lut_r_mu_to_uv,
};
import super::types::{CloudFrame, CloudView, MAX_DISTANCE, VIEW_OFF, is_grey_view};
import super::high::{
    FRAC_1_4PI, high_distance, high_depth, high_slant, high_phase,
};
import package::shaders::sky::ambient_types::{TEXEL_SKY_IRRADIANCE, TEXEL_LIGHT_AT_HIGH};

@group(1) @binding(0) var<uniform> clouds: CloudFrame;
@group(1) @binding(1) var<uniform> cloud_view: CloudView;
@group(1) @binding(2) var cloud_light: texture_2d<f32>;
@group(1) @binding(3) var cloud_depth: texture_2d<f32>;
@group(1) @binding(4) var linear_sampler: sampler;
@group(1) @binding(5) var scene_depth: texture_depth_2d;
@group(1) @binding(6) var sky_map: texture_cube<f32>;
@group(1) @binding(7) var weather_map: texture_2d<f32>;
@group(1) @binding(8) var noise_sampler: sampler;
@group(1) @binding(9) var sky_constants: texture_2d<f32>;

// Most directional lights considered (sun and moon).
const MAX_LIGHTS: u32 = 2u;
// How fast the high layer's scattering turns from the phase function to
// even (many scatterings) with its optical depth along the view.
const HIGH_MULTIPLE: f32 = 0.7;
// Lowest sine of a light's elevation used for its path through the high
// layer: the layer is patchy, so a low sun still reaches it from the side.
const HIGH_MIN_SINE: f32 = 0.25;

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

// The high cloud layer along a sky ray: its light (not pre-exposed) and its
// transmittance. A thin layer: the light scattered towards the eye is the
// share the view path meets, times each light's irradiance at the layer and
// the phase function (turning even as the path thickens), plus the sky's
// light.
fn high_layer(eye: vec3<f32>, ray: vec3<f32>) -> vec4<f32> {
    let distance = high_distance(eye.y, ray, clouds.planet_radius);
    if (distance <= 0.0) {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    let position = eye + ray * distance;
    let up = normalize(position - clouds.planet_center);
    let slant = high_slant(dot(ray, up));
    // The size of a pixel on the layer.
    let pixel_angle = 2.0 / (view.clip_from_view[1][1] * cloud_view.target_size.y);
    let footprint = distance * pixel_angle * slant;
    let depth = high_depth(weather_map, noise_sampler, position.xz, clouds.high_axis,
        clouds.high_travel, clouds.high_cover, footprint);
    if (depth <= 1e-4) {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }
    let along_view = depth * slant;
    let transmittance = exp(-along_view);
    let multiple = 1.0 - exp(-HIGH_MULTIPLE * along_view);
    var source = textureLoad(sky_constants, vec2(TEXEL_SKY_IRRADIANCE, 0u), 0).rgb * FRAC_1_4PI;
    let light_count = min(lights.n_directional_lights, MAX_LIGHTS);
    for (var i = 0u; i < light_count; i++) {
        let color = textureLoad(sky_constants, vec2(TEXEL_LIGHT_AT_HIGH + i, 0u), 0).rgb;
        if (all(color <= vec3(0.0))) {
            continue;
        }
        let to_light = lights.directional_lights[i].direction_to_light.xyz;
        // Half the layer lies, on average, between a point in it and the
        // light.
        let reaching = exp(-0.5 * depth / max(to_light.y, HIGH_MIN_SINE));
        source += color * reaching * mix(high_phase(dot(ray, to_light)), FRAC_1_4PI, multiple);
    }
    return vec4(source * (1.0 - transmittance), transmittance);
}

// A cloud farther than this many times a surface's distance is behind it.
const BEHIND: f32 = 1.05;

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
        var c = textureLoad(cloud_light, q, 0);
        let traced = textureLoad(cloud_depth, q, 0);
        let limit = traced.y;
        // A trace pixel marched past this pixel's surface (it held sky as
        // well) has its cloud behind the surface: nothing of it is seen
        // here.
        if (depth > 0.0 && traced.x > BEHIND * distance) {
            c = vec4(0.0, 0.0, 0.0, 1.0);
        }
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
    let has_clouds = clouds_here.a < 0.999;
    if (is_grey_view(clouds.debug_view)) {
        return select(vec4(0.0, 0.0, 0.0, 1.0), clouds_here, has_clouds);
    }
    let has_high = depth == 0.0 && clouds.high_cover > 0.0 && clouds.debug_view == VIEW_OFF
        && clouds_here.a > 0.01;
    if (!has_clouds && !has_high) {
        return vec4(0.0, 0.0, 0.0, 1.0);
    }

    let eye = view.world_position;
    let ndc = vec2(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let near = cloud_view.world_from_clip * vec4(ndc, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w - eye);
    let sky = textureSampleLevel(sky_map, linear_sampler, vec3(ray.xy, -ray.z), 0.0).rgb * view.exposure;
    var light = vec3(0.0);
    var transmittance = 1.0;
    if (has_clouds) {
        // The cloud distance, from the nearest trace pixel (it is smooth
        // inside a cloud; the light carries the edges).
        let nearest = clamp(vec2<i32>(in.uv * cloud_view.trace_size), vec2(0), size - 1);
        let cloud_distance = textureLoad(cloud_depth, nearest, 0).x;
        let aerial = aerial_perspective(eye, ray, cloud_distance);
        light = clouds_here.rgb * aerial.transmittance
            + (1.0 - clouds_here.a) * sky * aerial.inscatter_share;
        transmittance = clouds_here.a;
    }
    if (has_high) {
        let high = high_layer(eye, ray);
        if (high.a < 0.999) {
            let aerial = aerial_perspective(eye, ray, high_distance(eye.y, ray, clouds.planet_radius));
            light += transmittance * (high.rgb * view.exposure * aerial.transmittance
                + (1.0 - high.a) * sky * aerial.inscatter_share);
            transmittance *= high.a;
        }
    }
    return vec4(light, transmittance);
}
