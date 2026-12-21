/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Uniform blocks of the cloud passes. Field order matches
// `sky::clouds::render::{CloudFrame, CloudView}`.

// Rays end here at the latest: clouds further away are lost in the haze,
// metres. Also the distance of sky pixels in the cloud targets.
const MAX_DISTANCE: f32 = 60000.0;

struct CloudFrame {
    planet_center: vec3<f32>,
    planet_radius: f32,
    base: f32,
    top: f32,
    extinction: f32,
    cover: f32,
    kind: f32,
    fill: f32,
    weather_tile: f32,
    shape_tile: f32,
    weather_offset: vec2<f32>,
    shape_offset: vec2<f32>,
    detail_offset: vec3<f32>,
    detail_tile: f32,
    previous_weather_offset: vec2<f32>,
    steps: u32,
    light_steps: u32,
    ground_albedo: f32,
    ambient_floor: f32,
    frame: u32,
    history_blend: f32,
}

struct CloudView {
    clip_from_world: mat4x4<f32>,
    world_from_clip: mat4x4<f32>,
    previous_clip_from_world: mat4x4<f32>,
    target_size: vec2<f32>,
    trace_size: vec2<f32>,
    history_valid: u32,
}
