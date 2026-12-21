/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Sky light constants: what is the same for every pixel of a view, computed
// once per frame into one row of texels (`sky::ambient`) that the fog and
// the clouds read with textureLoad. One fragment per texel; each computes
// only its own value (radiance or irradiance, not pre-exposed). The texel
// indices are in `ambient_types.wesl`.
//
// `sky_map` is the atmosphere's own cubemap: the clear sky. The sky under
// the clouds is derived from it here, with the same rule the environment
// map's source is written with (`sky_under_clouds.wesl`): above the horizon
// (1 - c) clear + c base, with c the cover seen at that elevation; below it
// the clear sky's haze and ground scaled by the cloudy global fraction.
//
// The cloud base radiance takes its colour from the light arriving on top
// of the deck (each light after the atmosphere at the layer, plus the clear
// sky), which the deck diffuses: the cloud model sets the colour and the
// distribution for a thin, sunlit deck. Under a full deck the colour is the
// measured one: overcast daylight is close to 6500 K (CIE D65 was itself
// derived largely from such measurements), neutral in this renderer, whose
// lights are white above the atmosphere. The light on top of the deck here
// (sun through the haze plus sky) is warmer than that, about 5500 K at 30°,
// and what makes real overcast bluer (light trapped between the deck and the
// air above it, the long paths inside the cloud) is not in the model. So the
// colour moves from the model's towards neutral with the square of the
// cover; the level is Kasten & Czeplak's either way. Its level is set so that the diffuse light under the deck
// plus the beam through the gaps matches Kasten & Czeplak's global
// horizontal irradiance: the measurement sets the level.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::atmosphere::{
    functions::{calculate_visible_sun_ratio, clamp_to_surface},
    bruneton_functions::transmittance_lut_r_mu_to_uv,
};
import bevy_pbr::render::mesh_view_bindings::{
    view, lights,
    atmosphere, atmosphere_transmittance_texture, atmosphere_transmittance_sampler
};
import super::ambient_types::{
    SkyAmbient, CloudShadows, MAX_LIGHTS, TEXEL_SKY_MEAN, TEXEL_SKY_IRRADIANCE,
    TEXEL_GROUND_IRRADIANCE, TEXEL_LIGHT_AT_EYE, TEXEL_LIGHT_AT_LAYER, TEXEL_CLOUD_BASE,
    TEXEL_COVER, TEXEL_SHADOW_MEAN, TEXEL_LIGHT_AT_HIGH, HIGH_CLOUD_HEIGHT,
    cloudy_global_fraction, seen_cover,
};

@group(1) @binding(0) var<uniform> ambient: SkyAmbient;
@group(1) @binding(1) var sky_map: texture_cube<f32>;
@group(1) @binding(2) var sky_sampler: sampler;
@group(1) @binding(3) var<uniform> cloud_shadows: CloudShadows;
@group(1) @binding(4) var sun_cloud_shadow: texture_2d<f32>;
@group(1) @binding(5) var moon_cloud_shadow: texture_2d<f32>;
@group(1) @binding(6) var cloud_shadow_sampler: sampler;

// The upper hemisphere in four elevation bands (0-12°, 12-35°, 35-65°,
// 65-90°), each sampled on a ring at its middle elevation (8, 6, 4 and 1
// samples). xyz: direction; w: weight for the mean radiance (band solid
// angle / 2π / samples). See docs/decisions/0002b-fog.md.
const SKY_SAMPLES: u32 = 19u;
const SKY_DIRECTIONS = array<vec4<f32>, 19>(
    vec4(0.994522, 0.104528, 0.000000, 0.025989),
    vec4(0.703233, 0.104528, 0.703233, 0.025989),
    vec4(0.000000, 0.104528, 0.994522, 0.025989),
    vec4(-0.703233, 0.104528, 0.703233, 0.025989),
    vec4(-0.994522, 0.104528, 0.000000, 0.025989),
    vec4(-0.703233, 0.104528, -0.703233, 0.025989),
    vec4(-0.000000, 0.104528, -0.994522, 0.025989),
    vec4(0.703233, 0.104528, -0.703233, 0.025989),
    vec4(0.794197, 0.398749, 0.458530, 0.060944),
    vec4(0.000000, 0.398749, 0.917060, 0.060944),
    vec4(-0.794197, 0.398749, 0.458530, 0.060944),
    vec4(-0.794197, 0.398749, -0.458530, 0.060944),
    vec4(-0.000000, 0.398749, -0.917060, 0.060944),
    vec4(0.794197, 0.398749, -0.458530, 0.060944),
    vec4(0.000000, 0.766044, 0.642788, 0.083183),
    vec4(-0.642788, 0.766044, 0.000000, 0.083183),
    vec4(-0.000000, 0.766044, -0.642788, 0.083183),
    vec4(0.642788, 0.766044, -0.000000, 0.083183),
    vec4(-0.216440, 0.976296, 0.000000, 0.093692)
);
// Weight for the horizontal irradiance (projected solid angle / samples).
const SKY_IRRADIANCE_WEIGHTS = array<f32, 19>(0.016975, 0.016975, 0.016975, 0.016975, 0.016975, 0.016975, 0.016975, 0.016975, 0.149625, 0.149625, 0.149625, 0.149625, 0.149625, 0.149625, 0.386733, 0.386733, 0.386733, 0.386733, 0.561108);

// Sky radiance (not pre-exposed). The atmosphere writes its cubemap with z
// flipped (cubemaps are left-handed).
fn sky_radiance(direction: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(sky_map, sky_sampler, vec3(direction.xy, -direction.z), 0.0).rgb;
}

fn sky_irradiance() -> vec3<f32> {
    var irradiance = vec3(0.0);
    for (var i = 0u; i < SKY_SAMPLES; i++) {
        irradiance += sky_radiance(SKY_DIRECTIONS[i].xyz) * SKY_IRRADIANCE_WEIGHTS[i];
    }
    return irradiance;
}

// Global horizontal irradiance under the clouds relative to a clear sky:
// the cover's (Kasten & Czeplak), and under a storm cell what its depth
// leaves of that.
fn global_fraction() -> f32 {
    return cloudy_global_fraction(ambient.cover) * ambient.gloom;
}

fn luminance(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}

// Each light's beam on a horizontal surface at `position`.
fn beam_at(position: vec3<f32>) -> vec3<f32> {
    var beam = vec3(0.0);
    for (var i = 0u; i < MAX_LIGHTS; i++) {
        let color = light_at(i, position);
        if (any(color > vec3(0.0))) {
            beam += color * max(lights.directional_lights[i].direction_to_light.y, 0.0);
        }
    }
    return beam;
}

// Radiance of the cloud base seen from below (see the header).
fn cloud_base_radiance() -> vec3<f32> {
    let cover = ambient.cover;
    let eye = view.world_position;
    let layer = vec3(eye.x, max(ambient.cloud_base, eye.y), eye.z);
    // The clear sky's irradiance, split by what the cloud hides at each
    // elevation: the gaps' share stays clear sky, `hidden` is the projected
    // solid angle the base fills (pi when it fills the sky).
    var clear = vec3(0.0);
    var through_gaps = vec3(0.0);
    var hidden = 0.0;
    for (var i = 0u; i < SKY_SAMPLES; i++) {
        let d = SKY_DIRECTIONS[i].xyz;
        let w = SKY_IRRADIANCE_WEIGHTS[i];
        let c = seen_cover(cover, d.y);
        let radiance = sky_radiance(d);
        clear += radiance * w;
        through_gaps += radiance * (1.0 - c) * w;
        hidden += c * w;
    }
    if (hidden <= 1e-4) {
        return vec3(0.0);
    }
    // Diffuse light the base must give: the cloudy global minus the beam
    // through the gaps (as the cloud shadow maps pass it, on average) and
    // the clear sky seen through them.
    let global = global_fraction() * luminance(clear + beam_at(eye));
    let diffuse = max(global - luminance(beam_through_gaps()) - luminance(through_gaps), 0.0);
    // Colour: the light on top of the deck, towards the measured overcast
    // white as the deck closes (see the header).
    let on_top = beam_at(layer) + clear;
    let modelled = on_top / max(luminance(on_top), 1e-12);
    let colour = mix(modelled, vec3(1.0), cover * cover);
    return colour * diffuse / hidden;
}

// Radiance of the sky under the clouds towards `direction`, given the clear
// sky there and the cloud base radiance.
fn under_clouds(direction: vec3<f32>, clear: vec3<f32>, base: vec3<f32>) -> vec3<f32> {
    if (direction.y > 0.0) {
        return mix(clear, base, seen_cover(ambient.cover, direction.y));
    }
    return clear * global_fraction();
}

fn sky_mean_under_clouds() -> vec3<f32> {
    let base = cloud_base_radiance();
    var mean = vec3(0.0);
    for (var i = 0u; i < SKY_SAMPLES; i++) {
        let d = SKY_DIRECTIONS[i].xyz;
        mean += under_clouds(d, sky_radiance(d), base) * SKY_DIRECTIONS[i].w;
    }
    return mean;
}

fn sky_irradiance_under_clouds() -> vec3<f32> {
    let base = cloud_base_radiance();
    var irradiance = vec3(0.0);
    for (var i = 0u; i < SKY_SAMPLES; i++) {
        let d = SKY_DIRECTIONS[i].xyz;
        irradiance += under_clouds(d, sky_radiance(d), base) * SKY_IRRADIANCE_WEIGHTS[i];
    }
    return irradiance;
}

// The atmosphere's transmittance from a point towards a light, with the
// part of the disc above the horizon.
fn atmosphere_transmittance(position: vec3<f32>, to_light: vec3<f32>, disc_size: f32) -> vec3<f32> {
@if(ATMOSPHERE) {
    let p = clamp_to_surface(atmosphere, (atmosphere.world_to_atmosphere * vec4(position, 1.0)).xyz);
    let r = length(p);
    let mu = dot(to_light, normalize(p));
    let uv = transmittance_lut_r_mu_to_uv(atmosphere, r, mu);
    let transmittance = textureSampleLevel(
        atmosphere_transmittance_texture, atmosphere_transmittance_sampler, uv, 0.0).rgb;
    return transmittance * calculate_visible_sun_ratio(atmosphere, r, mu, disc_size);
}
@if(!ATMOSPHERE) {
    return vec3(1.0);
}
}

// Light `index` after the atmosphere at `position` (zero if dark or absent).
fn light_at(index: u32, position: vec3<f32>) -> vec3<f32> {
    if (index >= min(lights.n_directional_lights, MAX_LIGHTS)) {
        return vec3(0.0);
    }
    let light = &lights.directional_lights[index];
    let color = (*light).color.rgb;
    if (all(color <= vec3(0.0))) {
        return vec3(0.0);
    }
    return color * atmosphere_transmittance(
        position, (*light).direction_to_light.xyz, (*light).sun_disk_angular_size);
}

// Transmittance of the clouds towards a light at `position`, from its cloud
// shadow map (1 for a light without one).
fn cloud_shadow_at(position: vec3<f32>, to_light: vec3<f32>) -> f32 {
    let p = vec4(position, 1.0);
    let sun = cloud_shadows.lights[0];
    if (sun.enabled == 1u && dot(sun.to_light, to_light) > 0.9999) {
        let uv = (sun.uv_from_world * p).xy;
        return textureSampleLevel(sun_cloud_shadow, cloud_shadow_sampler, uv, 0.0).r;
    }
    let moon = cloud_shadows.lights[1];
    if (moon.enabled == 1u && dot(moon.to_light, to_light) > 0.9999) {
        let uv = (moon.uv_from_world * p).xy;
        return textureSampleLevel(moon_cloud_shadow, cloud_shadow_sampler, uv, 0.0).r;
    }
    return 1.0;
}

fn cloud_shadow_at_eye(to_light: vec3<f32>) -> f32 {
    return cloud_shadow_at(view.world_position, to_light);
}

// Mean transmittance of the clouds towards a light over the ground around
// the eye: a grid of MEAN_GRID^2 points, MEAN_SPACING apart.
const MEAN_GRID: u32 = 8u;
const MEAN_SPACING: f32 = 250.0;
fn mean_cloud_shadow(to_light: vec3<f32>) -> f32 {
    let eye = view.world_position;
    var sum = 0.0;
    for (var i = 0u; i < MEAN_GRID * MEAN_GRID; i++) {
        let cell = vec2(f32(i % MEAN_GRID), f32(i / MEAN_GRID)) - 0.5 * f32(MEAN_GRID - 1u);
        sum += cloud_shadow_at(eye + vec3(cell.x, 0.0, cell.y) * MEAN_SPACING, to_light);
    }
    return sum / f32(MEAN_GRID * MEAN_GRID);
}

// Each light's beam on a horizontal surface at the eye, times the clouds'
// mean transmittance towards it: the beam the ground gets on average.
fn beam_through_gaps() -> vec3<f32> {
    let eye = view.world_position;
    var beam = vec3(0.0);
    for (var i = 0u; i < MAX_LIGHTS; i++) {
        let color = light_at(i, eye);
        if (any(color > vec3(0.0))) {
            let to_light = lights.directional_lights[i].direction_to_light.xyz;
            beam += color * max(to_light.y, 0.0) * mean_cloud_shadow(to_light);
        }
    }
    return beam;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let texel = u32(in.position.x);
    let eye = view.world_position;
    var value = vec3(0.0);
    if (texel == TEXEL_SKY_MEAN) {
        value = sky_mean_under_clouds();
    } else if (texel == TEXEL_SKY_IRRADIANCE) {
        value = sky_irradiance();
    } else if (texel == TEXEL_GROUND_IRRADIANCE) {
        // The ground around the eye: the sky under the clouds and each
        // light through the gaps.
        value = sky_irradiance_under_clouds();
        for (var i = 0u; i < MAX_LIGHTS; i++) {
            let color = light_at(i, eye);
            if (any(color > vec3(0.0))) {
                let to_light = lights.directional_lights[i].direction_to_light.xyz;
                value += color * max(to_light.y, 0.0) * cloud_shadow_at_eye(to_light);
            }
        }
    } else if (texel >= TEXEL_LIGHT_AT_EYE && texel < TEXEL_LIGHT_AT_EYE + MAX_LIGHTS) {
        value = light_at(texel - TEXEL_LIGHT_AT_EYE, eye);
    } else if (texel >= TEXEL_LIGHT_AT_LAYER && texel < TEXEL_LIGHT_AT_LAYER + MAX_LIGHTS) {
        let base = vec3(eye.x, max(ambient.cloud_base, eye.y), eye.z);
        value = light_at(texel - TEXEL_LIGHT_AT_LAYER, base);
    } else if (texel == TEXEL_CLOUD_BASE) {
        value = cloud_base_radiance();
    } else if (texel == TEXEL_COVER) {
        value = vec3(ambient.cover, global_fraction(), 0.0);
    } else if (texel >= TEXEL_LIGHT_AT_HIGH && texel < TEXEL_LIGHT_AT_HIGH + MAX_LIGHTS) {
        let high = vec3(eye.x, max(HIGH_CLOUD_HEIGHT, eye.y), eye.z);
        value = light_at(texel - TEXEL_LIGHT_AT_HIGH, high);
    } else if (texel == TEXEL_SHADOW_MEAN) {
        value = vec3(
            mean_cloud_shadow(cloud_shadows.lights[0].to_light),
            mean_cloud_shadow(cloud_shadows.lights[1].to_light),
            0.0,
        );
    }
    return vec4(value, 1.0);
}
