/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Height fog, full resolution: the closed-form transmittance of the two
// layers, the ambient in-scatter (sky, ground bounce, night floor) over a
// few segments, and the direct light of the sun and moon from the
// half-resolution pass (`fog_direct.wesl`, accumulated by
// `fog_resolve.wesl`), upsampled against depth. Output is premultiplied: the
// blend state computes scene * transmittance + inscatter.
//
// The atmosphere's aerial perspective (drawn before this pass over the
// terrain) is the clear sky's, lit by an unshadowed sun. Under cover the air
// below the deck is lit by the grey sky instead, so its share is replaced
// here: dimmed to the cloudy global fraction and turned towards the colour
// of the sky under the clouds as the cover closes.
//
// The ambient light is the same everywhere except for how deep in the mist
// a point lies, so its segments need no jitter and no shadow reads. The
// optical depth is exact at every segment boundary, so the density never
// bands however few segments there are.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::frag_coord_to_ndc;
import super::fog_medium::{
    fog, PI, AMBIENT_EXTINCTION, optical_depth, column_above, fog_ray, segment_end,
};
import super::ambient_types::{TEXEL_SKY_MEAN, TEXEL_GROUND_IRRADIANCE, TEXEL_COVER};

@if(MULTISAMPLED)
@group(1) @binding(1) var depth_texture: texture_depth_multisampled_2d;
@else
@group(1) @binding(1) var depth_texture: texture_depth_2d;
@group(1) @binding(2) var sky_constants: texture_2d<f32>;
@group(1) @binding(3) var direct_light: texture_2d<f32>;
@group(1) @binding(4) var aerial_view_lut: texture_3d<f32>;
@group(1) @binding(5) var linear_sampler: sampler;

// How fast a half-resolution sample's weight falls with the relative
// mismatch of its distance: e^(-40 * 0.05) = 0.14 at 5%.
const DEPTH_SHARPNESS: f32 = 40.0;

fn constant(texel: u32) -> vec3<f32> {
    return textureLoad(sky_constants, vec2(texel, 0u), 0).rgb;
}

// The direct light at this pixel from the half-resolution target: the four
// nearest samples, each weighted bilinearly and by how well its distance
// matches this pixel's; with no match, the best-matching one.
fn upsample_direct(frag: vec2<f32>, distance: f32) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(direct_light));
    let position = frag * 0.5 - 0.5;
    let base = vec2<i32>(floor(position));
    let f = position - floor(position);
    var sum = vec3(0.0);
    var weight_sum = 0.0;
    var best = vec3(0.0);
    var best_mismatch = 1e30;
    for (var i = 0; i < 4; i++) {
        let offset = vec2(i & 1, i >> 1u);
        let q = clamp(base + offset, vec2(0), size - 1);
        let bilinear = select(1.0 - f.x, f.x, offset.x == 1) * select(1.0 - f.y, f.y, offset.y == 1);
        let sample = textureLoad(direct_light, q, 0);
        let mismatch = abs(sample.a - distance) / max(distance, 1.0);
        let w = (bilinear + 1e-3) * exp(-DEPTH_SHARPNESS * mismatch);
        sum += sample.rgb * w;
        weight_sum += w;
        if (mismatch < best_mismatch) {
            best = sample.rgb;
            best_mismatch = mismatch;
        }
    }
    return select(best, sum / weight_sum, weight_sum > 1e-3);
}

fn luminance(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}

// The atmosphere's in-scatter between the eye and a point `t` metres away
// at screen position `uv`, as its sky pass reads it (log-encoded slices,
// each holding the integral to its far edge; linear over the first).
fn aerial_inscatter(uv: vec2<f32>, t: f32) -> vec3<f32> {
    let slices = fog.aerial_slices;
    let uvw = vec3(uv, saturate(t / fog.aerial_max_distance - 0.5 / slices));
    let sample = textureSampleLevel(aerial_view_lut, linear_sampler, uvw, 0.0);
    let fade = saturate(t / (fog.aerial_max_distance / slices));
    return exp(sample.rgb) * fade;
}

// What to add to the scene so that the atmosphere's haze over the terrain
// is the one under the clouds (see the header).
fn aerial_under_clouds(uv: vec2<f32>, t: f32) -> vec3<f32> {
    let clear = aerial_inscatter(uv, t);
    let cover = textureLoad(sky_constants, vec2(TEXEL_COVER, 0u), 0).xy;
    let sky = constant(TEXEL_SKY_MEAN);
    let grey = luminance(clear) * sky / max(luminance(sky), 1e-12);
    return mix(clear, grey, cover.x) * cover.y - clear;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let frag = in.position;
    let depth = textureLoad(depth_texture, vec2<i32>(frag.xy), 0);
    let ray = fog_ray(frag_coord_to_ndc(frag).xy, depth);

    // Isotropic scattering sees the mean radiance over the whole sphere:
    // the sky above, the ground's bounce below, and the night floor.
    let ground_irradiance = constant(TEXEL_GROUND_IRRADIANCE);
    let ambient = 0.5 * (constant(TEXEL_SKY_MEAN)
        + fog.ground_albedo * ground_irradiance / PI) + vec3(fog.ambient_floor);

    let steps = max(fog.ambient_steps, 1u);
    var inscatter = vec3(0.0);
    var t_a = 0.0;
    var transmittance_a = 1.0;
    for (var step = 1u; step <= steps; step++) {
        let t_b = segment_end(step, steps, 0u, ray.length, ray.length);
        let transmittance_b = exp(-optical_depth(ray.eye_y, ray.eye_y + ray.direction.y * t_b, t_b));
        // Fraction of the light scattered within this segment that reaches
        // the eye: integral of extinction x transmittance.
        let weight = transmittance_a - transmittance_b;
        let y = ray.eye_y + ray.direction.y * 0.5 * (t_a + t_b);
        inscatter += weight * ambient * exp(-AMBIENT_EXTINCTION * column_above(y));
        t_a = t_b;
        transmittance_a = transmittance_b;
    }

    var color = inscatter * fog.albedo * view.exposure;
    if (depth > 0.0 && fog.aerial_slices > 0.0) {
        // Seen through this pass's own fog, like the scene.
        color += aerial_under_clouds(in.uv, ray.length) * transmittance_a * view.exposure;
    }
    if (fog.direct_weight > 0.0) {
        color += upsample_direct(frag.xy, ray.length) * fog.direct_weight;
    }
    return vec4(color, 1.0 - transmittance_a);
}
