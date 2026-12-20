/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Film grain after the tone curve. Luminance-only noise (no colour
// speckle), roughly Gaussian (sum of four uniforms), new every frame, added
// in display-encoded space so it is equally visible at every brightness,
// and weighted towards the midtones as film grain is: it fades in clipped
// highlights and the deepest shadows.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct FilmGrain {
    strength: f32,
    frame: u32,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var<uniform> grain: FilmGrain;

// Display encoding used for the noise (close to sRGB, cheap to invert).
const ENCODE: f32 = 0.45454545;
const DECODE: f32 = 2.2;
// Share of the grain left at black and white.
const EDGE_WEIGHT: f32 = 0.35;

// PCG 3D hash (Jarzynski and Olano 2020).
fn pcg3d(seed: vec3<u32>) -> vec3<u32> {
    var v = seed * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

// Zero-mean noise with unit standard deviation, approximately Gaussian.
fn gaussian(pixel: vec2<u32>, frame: u32) -> f32 {
    let a = pcg3d(vec3(pixel, frame));
    let b = pcg3d(vec3(pixel, frame ^ 0x9e3779b9u));
    let u = vec4(f32(a.x), f32(a.y), f32(b.x), f32(b.y)) * (1.0 / 4294967296.0);
    // Sum of four uniforms: mean 2, variance 1/3.
    return (u.x + u.y + u.z + u.w - 2.0) * 1.7320508;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let pixel = vec2<u32>(in.position.xy);
    let color = textureLoad(screen, vec2<i32>(pixel), 0);
    let encoded = pow(max(color.rgb, vec3(0.0)), vec3(ENCODE));
    let luma = dot(encoded, vec3(0.2126, 0.7152, 0.0722));
    let midtones = clamp(4.0 * luma * (1.0 - luma), 0.0, 1.0);
    let weight = mix(EDGE_WEIGHT, 1.0, midtones);
    let noise = gaussian(pixel, grain.frame) * grain.strength * weight;
    let grained = max(encoded + vec3(noise), vec3(0.0));
    return vec4(pow(grained, vec3(DECODE)), color.a);
}
