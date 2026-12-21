/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The wind field, shared by everything the wind moves (`world::wind`).
//
// The mean wind is uniform; gusts are a tileable noise texture (R: broad
// gust fronts, G: finer flutter) that travels with the wind by
// `gust_offset`. Every consumer samples the same texture with the same
// offset, so grass and clouds agree on where a gust is.

struct WindField {
    // Unit XZ vector the wind blows towards.
    direction: vec2<f32>,
    // Mean speed at 2 m above the ground, m/s.
    speed: f32,
    // 0 steady; 1 doubles the speed in the strongest gusts.
    gustiness: f32,
    // Distance the gust pattern has travelled (this frame, last frame).
    gust_offset: vec2<f32>,
    previous_gust_offset: vec2<f32>,
    // Wind time in seconds (this frame, last frame).
    time: f32,
    previous_time: f32,
    // World metres per repeat of the gust texture.
    tile_metres: f32,
    padding: f32,
}

// Gust noise at world XZ for a given offset: x is the gust front strength,
// y the flutter layer, both in [0, 1].
fn gust_noise(
    gusts: texture_2d<f32>,
    gust_sampler: sampler,
    field: WindField,
    xz: vec2<f32>,
    offset: vec2<f32>,
) -> vec2<f32> {
    return textureSampleLevel(gusts, gust_sampler, (xz - offset) / field.tile_metres, 0.0).rg;
}

// Local wind speed (m/s) at world XZ: the mean speed raised in gust fronts
// and lowered in the lulls between them, never below zero. The shaping keeps
// fronts distinct: most of the field is near the mean, the peaks are
// narrow.
fn gust_speed(field: WindField, noise: vec2<f32>) -> f32 {
    let front = smoothstep(0.45, 0.85, noise.x);
    let lull = 1.0 - smoothstep(0.1, 0.45, noise.x);
    let factor = 1.0 + field.gustiness * (1.1 * front - 0.5 * lull);
    return max(field.speed * factor, 0.0);
}
