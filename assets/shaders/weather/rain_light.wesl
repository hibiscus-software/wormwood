/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The light of falling and splashed water, shared by the rain's passes.
//
// A drop is a small lens that shows mostly the sky behind it, so rain is
// about as bright as the sky: against the sky it darkens it a little, and
// against dark ground it shows light. Direct light adds a strongly
// forward-scattered glint, so rain between the eye and a sun break shines.

import bevy_pbr::render::mesh_view_bindings::lights;
import super::super::sky::ambient_types::{
    MAX_LIGHTS, TEXEL_SKY_MEAN, TEXEL_GROUND_IRRADIANCE, TEXEL_LIGHT_AT_EYE, TEXEL_SHADOW_MEAN,
};
import super::rain_frame::{rain, sky_constants, sky_constant};

const PI: f32 = 3.14159265358979;
const FRAC_1_4PI: f32 = 0.0795774715459477;
// What a drop passes on of the light behind it, and how much of that is
// sky (the rest is the ground seen through its lower half).
const DROP_TRANSMISSION: f32 = 0.85;
const SKY_SHARE: f32 = 0.8;
// Forward scattering of direct light by drops (Henyey-Greenstein), capped
// so a streak across the sun's disc does not flare.
const DROP_ANISOTROPY: f32 = 0.8;
const PHASE_CAP: f32 = 1.5;
// Colour of lightning on what it lights (luminance 1).
const FLASH_COLOR: vec3<f32> = vec3<f32>(0.92, 0.96, 1.12);

fn henyey_greenstein(cos_theta: f32, g: f32) -> f32 {
    let denom = 1.0 + g * g - 2.0 * g * cos_theta;
    return FRAC_1_4PI * (1.0 - g * g) / (denom * sqrt(denom));
}

// Radiance of a drop seen along `to_eye`: the steady light and a flash's.
fn drop_radiance(to_eye: vec3<f32>) -> vec3<f32> {
    return steady_radiance(to_eye) + flash_radiance(to_eye);
}

// What the sky, the ground and the sun and moon give a drop.
fn steady_radiance(to_eye: vec3<f32>) -> vec3<f32> {
    let sky = sky_constant(TEXEL_SKY_MEAN);
    let ground = rain.light.y * sky_constant(TEXEL_GROUND_IRRADIANCE) / PI;
    var radiance = DROP_TRANSMISSION * mix(ground, sky, SKY_SHARE) + vec3<f32>(rain.light.z);

    let towards_eye = normalize(to_eye);
    let cloud_shadow = textureLoad(sky_constants, vec2(TEXEL_SHADOW_MEAN, 0u), 0).rg;
    let count = min(lights.n_directional_lights, MAX_LIGHTS);
    for (var i = 0u; i < count; i++) {
        let arriving = sky_constant(TEXEL_LIGHT_AT_EYE + i);
        if (all(arriving <= vec3<f32>(0.0))) {
            continue;
        }
        let to_light = lights.directional_lights[i].direction_to_light.xyz;
        // The clouds' mean transmittance towards the sun (x) or the moon (y).
        let through = select(cloud_shadow.y, cloud_shadow.x, dot(to_light, rain.sun.xyz) > 0.9999);
        let phase = min(henyey_greenstein(dot(-to_light, towards_eye), DROP_ANISOTROPY), PHASE_CAP);
        radiance += arriving * (through * phase);
    }
    return radiance;
}

// Lightning on a drop: a flash in the clouds lights the whole sky the drop
// shows; a ground flash is a light the drop throws forwards.
fn flash_radiance(to_eye: vec3<f32>) -> vec3<f32> {
    var radiance = FLASH_COLOR * (DROP_TRANSMISSION * rain.light.w);
    if (rain.flash.w > 0.0) {
        let phase = min(henyey_greenstein(dot(-rain.flash.xyz, normalize(to_eye)), DROP_ANISOTROPY), PHASE_CAP);
        // Besides the glint, a drop scatters a little of it every way.
        radiance += FLASH_COLOR * rain.flash.w * (phase + FRAC_1_4PI);
    }
    return radiance;
}
