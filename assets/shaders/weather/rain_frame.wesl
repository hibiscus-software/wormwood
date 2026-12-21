/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// What every rain pass binds at group 1 (`weather::precipitation::rain`):
// the frame's values, the gust field, the top-down cover depth, the sky
// light constants and the terrain's heights.

import super::super::wind::field::WindField;

// Field order matches `weather::precipitation::rain::RainFrame`.
struct RainFrame {
    wind: WindField,
    // xyz: the camera's velocity, m/s. w: the angle one pixel spans, radians.
    camera_motion: vec4<f32>,
    // xyz: how far the rain has drifted (x, z) and fallen (y), metres,
    // wrapped. w: fall speed of the median drop, m/s.
    travel: vec4<f32>,
    // x: drop diameter, metres. y: the eye's integration time, seconds.
    // z: streak opacity. w: fog extinction at the eye, 1/m.
    drop: vec4<f32>,
    // The two boxes of streaks around the eye: xyz their size, w how far
    // below the eye they start.
    near_box: vec4<f32>,
    far_box: vec4<f32>,
    // The cover depth: xy the world XZ of its (0, 0) corner, z its edge in
    // metres, w the world height of its camera.
    cover: vec4<f32>,
    // x: depth range of the cover camera, metres (0: no cover map).
    // y: albedo of the ground. z: radiance of the night floor, cd/m².
    // w: radiance of the sky lit by lightning in the clouds, cd/m².
    light: vec4<f32>,
    // xyz: direction to the sun.
    sun: vec4<f32>,
    // The terrain heights: xy the world XZ of the first sample, z the
    // metres between samples, w the samples per side.
    ground: vec4<f32>,
    // Lightning: xyz the direction to the strongest ground flash, w what
    // it gives at the eye, lux.
    flash: vec4<f32>,
    // Streaks drawn in each box, and splashes drawn.
    count: u32,
    splash_count: u32,
}

@group(1) @binding(0) var<uniform> rain: RainFrame;
@group(1) @binding(1) var gusts: texture_2d<f32>;
@group(1) @binding(2) var gust_sampler: sampler;
@group(1) @binding(3) var cover_depth: texture_depth_2d;
@group(1) @binding(4) var sky_constants: texture_2d<f32>;
@group(1) @binding(5) var heightfield: texture_2d<f32>;

// A height no rain is below.
const NO_COVER: f32 = -1.0e9;

// World height of the highest cover over a point (a roof, a tree crown),
// from the top-down depth around the eye; `NO_COVER` under open sky and
// beyond the map.
fn cover_height(xz: vec2<f32>) -> f32 {
    if (rain.light.x <= 0.0) {
        return NO_COVER;
    }
    let uv = (xz - rain.cover.xy) / rain.cover.z;
    if (any(uv < vec2(0.0)) || any(uv >= vec2(1.0))) {
        return NO_COVER;
    }
    let size = vec2<f32>(textureDimensions(cover_depth));
    // Reverse-Z, orthographic: 1 at the camera, 0 at the end of its range.
    let depth = textureLoad(cover_depth, vec2<i32>(uv * size), 0);
    if (depth <= 0.0) {
        return NO_COVER;
    }
    return rain.cover.w - (1.0 - depth) * rain.light.x;
}

// Height of the terrain at a point (bilinear between its samples).
fn ground_height(xz: vec2<f32>) -> f32 {
    let last = rain.ground.w - 1.0;
    let g = clamp((xz - rain.ground.xy) / rain.ground.z, vec2<f32>(0.0), vec2<f32>(last));
    let cell = min(vec2<u32>(floor(g)), vec2<u32>(u32(last) - 1u));
    let f = g - vec2<f32>(cell);
    let h00 = textureLoad(heightfield, cell, 0).r;
    let h01 = textureLoad(heightfield, cell + vec2<u32>(1u, 0u), 0).r;
    let h10 = textureLoad(heightfield, cell + vec2<u32>(0u, 1u), 0).r;
    let h11 = textureLoad(heightfield, cell + vec2<u32>(1u, 1u), 0).r;
    return mix(mix(h00, h01, f.x), mix(h10, h11, f.x), f.y);
}

fn sky_constant(texel: u32) -> vec3<f32> {
    return textureLoad(sky_constants, vec2(texel, 0u), 0).rgb;
}
