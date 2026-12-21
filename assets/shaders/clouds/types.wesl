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

// Debug views (`sky::clouds::CloudDebugView`). The grey ones replace the
// clouds with an opaque value and skip the composite's aerial perspective.
const VIEW_OFF: u32 = 0u;
const VIEW_TRANSMITTANCE: u32 = 1u;
const VIEW_SUN_DEPTH: u32 = 2u;
const VIEW_DIRECT: u32 = 3u;
const VIEW_AMBIENT: u32 = 4u;
const VIEW_STEPS: u32 = 5u;
const VIEW_VIEW_DEPTH: u32 = 6u;

fn is_grey_view(view: u32) -> bool {
    return view == VIEW_TRANSMITTANCE || view == VIEW_SUN_DEPTH || view == VIEW_STEPS
        || view == VIEW_VIEW_DEPTH;
}

// One storm cell's cloud (`sky::clouds::render::storm::StormCloud`).
struct StormCloud {
    // The tower: its middle (XZ), its radius at the base and its top above
    // the ground, metres.
    tower: vec4<f32>,
    // The anvil: its middle (XZ), its reach along and across the heading.
    anvil: vec4<f32>,
    // The heading (unit, XZ) and how much there is of the tower and of the
    // anvil, 0 to 1.
    state: vec4<f32>,
    // The rain: its middle (XZ) and its extinction there, 1/m; and the
    // anvil's depth, metres.
    rain: vec4<f32>,
}

// A lightning flash as the clouds see it
// (`sky::clouds::render::storm::FlashGlow`).
struct FlashGlow {
    // Where (world) and its size, metres.
    at: vec4<f32>,
    // The luminance it gives at its middle, cd/m²: x to cloud, y to the
    // rain under the clouds.
    light: vec4<f32>,
}

// Most flashes lit at once (`weather::storm::lightning::light::MAX_GLOWS`).
const MAX_FLASHES: u32 = 4u;

// Most storm cells drawn (`weather::storm::cells::MAX_CELLS`).
const MAX_STORMS: u32 = 6u;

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
    debug_view: u32,
    high_axis: vec2<f32>,
    high_travel: f32,
    high_cover: f32,
    rain_trail: vec2<f32>,
    rain_extinction: f32,
    rain_local: f32,
    // Storm cells: how far their rain trails by the ground (metres, XZ),
    // the highest top (0 without cells), how many, and each one's cloud.
    storm_trail: vec2<f32>,
    storm_top: f32,
    storm_count: u32,
    storms: array<StormCloud, MAX_STORMS>,
    // Lightning: the flashes lit this frame and how many.
    flashes: array<FlashGlow, MAX_FLASHES>,
    flash_count: u32,
}

struct CloudView {
    clip_from_world: mat4x4<f32>,
    world_from_clip: mat4x4<f32>,
    previous_clip_from_world: mat4x4<f32>,
    target_size: vec2<f32>,
    trace_size: vec2<f32>,
    history_valid: u32,
}
