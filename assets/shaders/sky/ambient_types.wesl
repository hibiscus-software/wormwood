/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The sky light constants (`sky::ambient`): the parameters of the pass and
// the texel each value is written to. Field order matches
// `sky::ambient::SkyAmbient` and `sky::clouds::shadows::ShadowLight`.

struct SkyAmbient {
    // Cloud cover over the eye, 0 to 1.
    cover: f32,
    // Cloud base above the ground, metres.
    cloud_base: f32,
    // Factor on the light under the clouds from a storm cell overhead.
    gloom: f32,
}

struct ShadowLight {
    origin: vec3<f32>,
    enabled: u32,
    axis_x: vec3<f32>,
    texel: f32,
    axis_y: vec3<f32>,
    steps: u32,
    to_light: vec3<f32>,
    // Width of the penumbra on the ground, metres.
    penumbra: f32,
    uv_from_world: mat4x4<f32>,
}

struct CloudShadows {
    lights: array<ShadowLight, 2>,
}

// Directional lights considered (sun and moon, with room to spare).
const MAX_LIGHTS: u32 = 4u;

// Mean radiance of the sky under the clouds over the upper hemisphere.
const TEXEL_SKY_MEAN: u32 = 0u;
// Irradiance of the clear sky on a horizontal surface at the eye.
const TEXEL_SKY_IRRADIANCE: u32 = 1u;
// Ground irradiance at the eye: sky under the clouds plus each light
// through the gaps.
const TEXEL_GROUND_IRRADIANCE: u32 = 2u;
// Each light's colour after the atmosphere at the eye (MAX_LIGHTS texels).
const TEXEL_LIGHT_AT_EYE: u32 = 4u;
// The same at the cloud base above the eye.
const TEXEL_LIGHT_AT_LAYER: u32 = 8u;
// Radiance of the cloud base seen from below.
const TEXEL_CLOUD_BASE: u32 = 12u;
// x: cloud cover; y: the cloudy global fraction (Kasten & Czeplak, times
// the gloom under a storm cell).
const TEXEL_COVER: u32 = 13u;
// Mean transmittance of the clouds towards the sun (x) and the moon (y)
// over the ground around the eye, from their shadow maps.
const TEXEL_SHADOW_MEAN: u32 = 14u;
// Each light's colour after the atmosphere at the high cloud layer above
// the eye (MAX_LIGHTS texels).
const TEXEL_LIGHT_AT_HIGH: u32 = 15u;
// Width of the row.
const TEXEL_COUNT: u32 = 19u;

// Height of the high cloud layer above the ground, metres.
const HIGH_CLOUD_HEIGHT: f32 = 7000.0;

// Global horizontal irradiance under cover relative to a clear sky
// (Kasten & Czeplak 1980): 1 - 0.75 C^3.4.
fn cloudy_global_fraction(cover: f32) -> f32 {
    return 1.0 - 0.75 * pow(clamp(cover, 0.0, 1.0), 3.4);
}

// The share of the sky hidden by cloud at elevation `sin_elevation`, for
// cover `cover` (the share seen from straight below). A slant line of sight
// crosses more cells, so the gaps close towards the horizon:
// 1 - (1 - C)^m with m = 1 / sqrt(sin e), floored at 3° of elevation.
fn seen_cover(cover: f32, sin_elevation: f32) -> f32 {
    let m = inverseSqrt(max(sin_elevation, 0.05));
    return 1.0 - pow(1.0 - clamp(cover, 0.0, 1.0), m);
}
