/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Height fog, half resolution: the light of the sun and moon scattered by
// the fog, with the shadow cascades (light shafts) and the cloud shadow maps
// (sun breaks in the haze).
//
// Each half-resolution pixel stands for one of the four full-resolution
// pixels below it: in a checkerboard, the farthest and the nearest, so
// every 2x2 neighbourhood holds both and the upsampler finds a match on
// either side of an edge. The ray is cut into segments (quadratic inside the
// shadow distance, geometric beyond) and the light is sampled once per
// segment at a point jittered per frame; the resolve accumulates the jitter
// over frames. The phase lobes depend only on the ray, so they are computed
// once per light; inside the loop only the attenuation towards the light
// and the shadows change.
//
// Output: rgb the in-scattered direct light (pre-exposed, albedo applied),
// a the length of the ray it was integrated over, metres.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::render::mesh_view_bindings::{view, lights, globals};
import bevy_pbr::render::mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT;
import bevy_pbr::render::shadow_sampling::sample_shadow_map_hardware;
import bevy_pbr::render::shadows::{get_cascade_index, world_to_directional_light_local};
import bevy_pbr::render::utils::interleaved_gradient_noise;
import bevy_pbr::render::view_transformations::{position_world_to_view, uv_to_ndc};
import super::fog_medium::{
    fog, optical_depth, column_above, henyey_greenstein, fog_ray, segment_end,
};
import super::ambient_types::{CloudShadows, MAX_LIGHTS, TEXEL_LIGHT_AT_EYE, TEXEL_SHADOW_MEAN};

@if(MULTISAMPLED)
@group(1) @binding(1) var depth_texture: texture_depth_multisampled_2d;
@else
@group(1) @binding(1) var depth_texture: texture_depth_2d;
@group(1) @binding(2) var sky_constants: texture_2d<f32>;
@group(1) @binding(3) var<uniform> cloud_shadows: CloudShadows;
@group(1) @binding(4) var sun_cloud_shadow: texture_2d<f32>;
@group(1) @binding(5) var moon_cloud_shadow: texture_2d<f32>;
@group(1) @binding(6) var cloud_shadow_sampler: sampler;

// Shadowing fades out over the last part of the shadow distance.
const SHADOW_FADE_START: f32 = 0.75;
// Lowest light elevation (sine) used for the slant path through the layers.
const MIN_LIGHT_SINE: f32 = 0.03;
// Multiple scattering, after Wrenninge et al. 2013 ("Oz"): each octave
// k adds b^k of the light with the optical depth towards the light scaled by
// a^k and the phase asymmetry by c^k.
const OCTAVES: u32 = 3u;
const OCTAVE_A: f32 = 0.5;
const OCTAVE_B: f32 = 0.5;
const OCTAVE_C: f32 = 0.5;

// How much of a shadow-map lookup at `uv` comes from the map: 1 inside it,
// falling to 0 over the outer sixth, where the mean takes over.
fn inside_map(uv: vec2<f32>) -> f32 {
    let edge = max(abs(uv.x - 0.5), abs(uv.y - 0.5));
    return 1.0 - smoothstep(0.42, 0.5, edge);
}

// Transmittance of the clouds towards a directional light at a world
// position, from the clouds' shadow map of that light (1 for any other
// light). The maps cover a few kilometres around the eye; beyond them the
// fog gets the maps' mean transmittance around the eye, which is the mean
// for the cover, instead of tiled repeats.
fn cloud_shadow(to_light: vec3<f32>, position: vec3<f32>) -> f32 {
    let mean = textureLoad(sky_constants, vec2(TEXEL_SHADOW_MEAN, 0u), 0).rg;
    let sun = cloud_shadows.lights[0];
    if (sun.enabled == 1u && dot(sun.to_light, to_light) > 0.9999) {
        let uv = (sun.uv_from_world * vec4(position, 1.0)).xy;
        let inside = inside_map(uv);
        if (inside <= 0.0) {
            return mean.x;
        }
        return mix(mean.x, textureSampleLevel(sun_cloud_shadow, cloud_shadow_sampler, uv, 0.0).r, inside);
    }
    let moon = cloud_shadows.lights[1];
    if (moon.enabled == 1u && dot(moon.to_light, to_light) > 0.9999) {
        let uv = (moon.uv_from_world * vec4(position, 1.0)).xy;
        let inside = inside_map(uv);
        if (inside <= 0.0) {
            return mean.y;
        }
        return mix(mean.y, textureSampleLevel(moon_cloud_shadow, cloud_shadow_sampler, uv, 0.0).r, inside);
    }
    return 1.0;
}

// Shadow-map visibility of directional light `index` at a world position,
// faded to 1 towards the end of the shadow distance.
fn shadow_visibility(index: u32, position: vec3<f32>, to_light: vec3<f32>) -> f32 {
    let light = &lights.directional_lights[index];
    if (((*light).flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u) {
        return 1.0;
    }
    let view_z = position_world_to_view(position).z;
    let fade = smoothstep(
        SHADOW_FADE_START * fog.shadow_distance, fog.shadow_distance, -view_z);
    if (fade >= 1.0) {
        return 1.0;
    }
    let cascade = get_cascade_index(index, view_z);
    if (cascade >= (*light).num_cascades) {
        return 1.0;
    }
    let offset = (*light).shadow_depth_bias * to_light;
    let local = world_to_directional_light_local(index, cascade, vec4(position + offset, 1.0));
    if (local.w == 0.0) {
        return 1.0;
    }
    let array_index = i32((*light).depth_texture_base_index + cascade);
    let visible = sample_shadow_map_hardware(local.xy, local.z, array_index);
    return mix(visible, 1.0, fade);
}

// The full-resolution pixel a half-resolution pixel stands for: the
// farthest of its 2x2 block on one checkerboard colour, the nearest on the
// other. Returns the pixel and its depth.
fn representative(half_pixel: vec2<u32>) -> vec3<f32> {
    let size = vec2<u32>(textureDimensions(depth_texture));
    let farthest = ((half_pixel.x + half_pixel.y) & 1u) == 0u;
    var chosen = vec2<u32>(0u);
    var chosen_depth = select(-1.0, 2.0, farthest);
    for (var i = 0u; i < 4u; i++) {
        let pixel = min(half_pixel * 2u + vec2(i & 1u, i >> 1u), size - 1u);
        let depth = textureLoad(depth_texture, pixel, 0);
        // Reverse-Z: a smaller depth is farther away (0 is the sky).
        if ((farthest && depth < chosen_depth) || (!farthest && depth > chosen_depth)) {
            chosen = pixel;
            chosen_depth = depth;
        }
    }
    return vec3(vec2<f32>(chosen), chosen_depth);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let half_pixel = vec2<u32>(in.position.xy);
    let chosen = representative(half_pixel);
    let full_size = vec2<f32>(textureDimensions(depth_texture));
    let ndc = uv_to_ndc((chosen.xy + 0.5) / full_size);
    let ray = fog_ray(ndc, chosen.z);
    let eye = vec3(view.world_position.x, ray.eye_y, view.world_position.z);

    // Per light: its colour after the atmosphere and its phase lobes (one
    // per octave, with the octave's weight), constant along the ray.
    let light_count = min(lights.n_directional_lights, MAX_LIGHTS);
    var arriving: array<vec3<f32>, MAX_LIGHTS>;
    var phases: array<vec3<f32>, MAX_LIGHTS>;
    var any_light = false;
    for (var i = 0u; i < light_count; i++) {
        arriving[i] = textureLoad(sky_constants, vec2(TEXEL_LIGHT_AT_EYE + i, 0u), 0).rgb;
        let cos_theta = dot(ray.direction, lights.directional_lights[i].direction_to_light.xyz);
        var weight = 1.0;
        var g = fog.anisotropy;
        var lobes = vec3(0.0);
        for (var octave = 0u; octave < OCTAVES; octave++) {
            lobes[octave] = weight * henyey_greenstein(cos_theta, g);
            weight *= OCTAVE_B;
            g *= OCTAVE_C;
        }
        phases[i] = lobes;
        any_light = any_light || any(arriving[i] > vec3(0.0));
    }

    var out = vec4(0.0, 0.0, 0.0, ray.length);
    if (!any_light) {
        return out;
    }

    let near_end = min(ray.length, fog.shadow_distance);
    let near_steps = max(fog.near_steps, 1u);
    var far_steps = 0u;
    if (ray.length > near_end) {
        far_steps = max(fog.far_steps, 1u);
    }
    let jitter = interleaved_gradient_noise(in.position.xy, globals.frame_count);

    var inscatter = vec3(0.0);
    var t_a = 0.0;
    var transmittance_a = 1.0;
    let total_steps = near_steps + far_steps;
    for (var step = 1u; step <= total_steps; step++) {
        let t_b = segment_end(step, near_steps, far_steps, near_end, ray.length);
        let transmittance_b = exp(-optical_depth(ray.eye_y, ray.eye_y + ray.direction.y * t_b, t_b));
        let weight = transmittance_a - transmittance_b;
        if (weight > 1e-5) {
            let position = eye + ray.direction * mix(t_a, t_b, jitter);
            let column = column_above(position.y);
            var source = vec3(0.0);
            for (var i = 0u; i < light_count; i++) {
                if (all(arriving[i] <= vec3(0.0))) {
                    continue;
                }
                let to_light = lights.directional_lights[i].direction_to_light.xyz;
                // Optical depth through the fog towards the light
                // (plane-parallel), halved per octave.
                let slant = column / max(to_light.y, MIN_LIGHT_SINE);
                let lobes = phases[i];
                let scattered = lobes.x * exp(-slant) + lobes.y * exp(-slant * OCTAVE_A)
                    + lobes.z * exp(-slant * OCTAVE_A * OCTAVE_A);
                let visible = shadow_visibility(i, position, to_light)
                    * cloud_shadow(to_light, position);
                source += arriving[i] * (scattered * visible);
            }
            inscatter += weight * source;
        }
        t_a = t_b;
        transmittance_a = transmittance_b;
        if (transmittance_a < 1e-4) {
            break;
        }
    }
    out = vec4(inscatter * fog.albedo * view.exposure, ray.length);
    return out;
}
