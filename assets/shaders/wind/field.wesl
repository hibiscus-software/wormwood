/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The wind field near the ground, shared by everything the wind moves
// (`world::wind`).
//
// The mean wind is uniform; gusts are a tileable noise texture (R: broad
// gust fronts, G: finer flutter) that travels with the wind by
// `gust_offset`. Read at 8x the scale, the same R channel gives gust
// groups: bursts of strong fronts with deeper lulls between them. Every
// consumer samples the same texture with the same offset, and the CPU
// mirrors the shaping (`world::wind::gust_shape`), so grass and sound agree
// on where a gust is. Keep the two in step.

struct WindField {
    // Unit XZ vector the wind blows towards.
    direction: vec2<f32>,
    // Mean speed at 2 m above the ground, m/s.
    speed: f32,
    // 0 steady; 1 the strongest gusts.
    gustiness: f32,
    // Distance the gust pattern has travelled (this frame, last frame).
    gust_offset: vec2<f32>,
    previous_gust_offset: vec2<f32>,
    // Wind time in seconds (this frame, last frame).
    time: f32,
    previous_time: f32,
    // World metres per repeat of the gust texture.
    tile_metres: f32,
    // Mean of `gust_shape` over the field, removed so the local speed
    // averages to the mean speed.
    gust_bias: f32,
}

// Gust groups: tiles per repeat and the shift that keeps them from lining
// up with the fronts (`world::wind::GROUP_TILES`, `GROUP_SHIFT`).
const GROUP_TILES: f32 = 8.0;
const GROUP_SHIFT: vec2<f32> = vec2<f32>(0.37, 0.61);

// Gust noise at world XZ for a given offset: x is the gust front strength,
// y the flutter layer, z the gust group, all in [0, 1].
fn gust_noise(
    gusts: texture_2d<f32>,
    gust_sampler: sampler,
    field: WindField,
    xz: vec2<f32>,
    offset: vec2<f32>,
) -> vec3<f32> {
    let uv = (xz - offset) / field.tile_metres;
    let near = textureSampleLevel(gusts, gust_sampler, uv, 0.0).rg;
    let group = textureSampleLevel(gusts, gust_sampler, uv / GROUP_TILES + GROUP_SHIFT, 0.0).r;
    return vec3<f32>(near, group);
}

// The gust shaping before gustiness: narrow fronts, strong in active groups
// and weak in quiet ones, with lulls between fronts and quiet groups
// lowering the wind further.
fn gust_shape(front: f32, group: f32) -> f32 {
    let peak = smoothstep(0.45, 0.85, front);
    let lull = 1.0 - smoothstep(0.1, 0.45, front);
    let busy = smoothstep(0.25, 0.75, group);
    return 1.2 * peak * (0.3 + 1.0 * busy) - 0.4 * lull - 0.35 * (1.0 - busy);
}

// Local wind speed (m/s) at world XZ, never below zero.
fn gust_speed(field: WindField, noise: vec3<f32>) -> f32 {
    let factor = 1.0 + field.gustiness * (gust_shape(noise.x, noise.z) - field.gust_bias);
    return max(field.speed * factor, 0.0);
}
