/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Softens a cloud shadow map to the light's penumbra, one axis per pass.
//
// The sun's disc is 0.0093 rad across, so the shadow of a cloud edge is
// spread over a disc 0.0093 times the distance along the light from the
// cloud to the ground (`shadow.penumbra`, metres). The map lies across the
// light, so that disc is round in it. A Gaussian of the disc's standard
// deviation (a quarter of its diameter) stands in for it, in two passes.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

// Field order matches `sky::clouds::shadows::ShadowLight`.
struct ShadowLight {
    origin: vec3<f32>,
    enabled: u32,
    axis_x: vec3<f32>,
    texel: f32,
    axis_y: vec3<f32>,
    steps: u32,
    to_light: vec3<f32>,
    penumbra: f32,
    uv_from_world: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> shadow: ShadowLight;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var source_sampler: sampler;

// Taps on each side of the centre, half a standard deviation apart (the
// kernel reaches three standard deviations).
const SIDE_TAPS: i32 = 6;
const TAP_SPACING: f32 = 0.5;
// Widest standard deviation, texels: past it the taps (bilinear) would skip
// texels.
const MAX_SIGMA: f32 = 4.0;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
@if(VERTICAL) {
    let axis = vec2(0.0, 1.0);
}
@if(!VERTICAL) {
    let axis = vec2(1.0, 0.0);
}
    let sigma = min(0.25 * shadow.penumbra / shadow.texel, MAX_SIGMA);
    let step = axis * sigma * TAP_SPACING / vec2<f32>(textureDimensions(source));
    var sum = 0.0;
    var weight = 0.0;
    for (var i = -SIDE_TAPS; i <= SIDE_TAPS; i++) {
        let x = f32(i) * TAP_SPACING;
        let w = exp(-0.5 * x * x);
        sum += w * textureSampleLevel(source, source_sampler, in.uv + step * f32(i), 0.0).r;
        weight += w;
    }
    return vec4(sum / weight, 0.0, 0.0, 1.0);
}
