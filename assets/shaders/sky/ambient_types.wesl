/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The sky light constants (`sky::ambient`): the parameters of the pass and
// the texel each value is written to. Field order matches
// `sky::ambient::SkyAmbient` and `sky::clouds::shadows::ShadowLight`.

struct SkyAmbient {
    // Diffuse sky light under the clouds relative to the clear sky.
    sky_light_scale: f32,
    // Cloud base above the ground, metres.
    cloud_base: f32,
}

struct ShadowLight {
    origin: vec3<f32>,
    enabled: u32,
    axis_x: vec3<f32>,
    texel: f32,
    axis_y: vec3<f32>,
    steps: u32,
    to_light: vec3<f32>,
    uv_from_world: mat4x4<f32>,
}

struct CloudShadows {
    lights: array<ShadowLight, 2>,
}

// Directional lights considered (sun and moon, with room to spare).
const MAX_LIGHTS: u32 = 4u;

// Mean radiance of the clear sky over the upper hemisphere.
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
// Width of the row.
const TEXEL_COUNT: u32 = 12u;
