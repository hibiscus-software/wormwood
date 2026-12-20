/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Uniform layout shared by the celestial shaders. Must match `SkyParams` in
// src/sky/celestial/background.rs field for field.

struct SkyParams {
    sun_direction: vec3<f32>,
    sun_angular_radius: f32,
    moon_direction: vec3<f32>,
    moon_angular_radius: f32,
    moon_north: vec3<f32>,
    moon_radiance_scale: f32,
    equatorial_from_world: mat3x3<f32>,
    sun_illuminance: f32,
    earthshine: f32,
    star_brightness: f32,
    flags: u32,
    star_map_scale: f32,
}

const FLAG_STAR_TEXTURE: u32 = 1u;
