/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Height fog: two exponential layers (mist and haze) integrated along each
// view ray, lit by every directional light (sun and moon) through the
// atmosphere's transmittance, by the sky (the atmosphere's own cubemap) and
// by light bounced off the ground. Output is premultiplied: the blend state
// computes scene * transmittance + inscatter.
//
// The ray is cut into segments. Optical depth is exact at every segment
// boundary (closed form for exponential layers), so the density itself never
// bands; only the light source is sampled, once per segment at a jittered
// point, and TAA averages the jitter. Inside the shadow distance the source
// includes the shadow maps (light shafts); beyond it light is unshadowed, and
// the shadowing fades out before the cascades end so there is no boundary.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::atmosphere::{
    functions::{calculate_visible_sun_ratio, clamp_to_surface},
    bruneton_functions::transmittance_lut_r_mu_to_uv,
};
import bevy_pbr::render::mesh_view_bindings::{
    view, lights, globals,
    atmosphere, atmosphere_transmittance_texture, atmosphere_transmittance_sampler
};
import bevy_pbr::render::mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT;
import bevy_pbr::render::shadow_sampling::sample_shadow_map_hardware;
import bevy_pbr::render::shadows::{get_cascade_index, world_to_directional_light_local};
import bevy_pbr::render::utils::interleaved_gradient_noise;
import bevy_pbr::render::view_transformations::{
    frag_coord_to_ndc, position_ndc_to_world, position_world_to_view
};

struct HeightFog {
    mist: vec4<f32>,
    haze: vec4<f32>,
    base_height: f32,
    albedo: f32,
    anisotropy: f32,
    ground_albedo: f32,
    ambient_floor: f32,
    sky_light_scale: f32,
    shadow_distance: f32,
    near_steps: u32,
    far_steps: u32,
}

@group(1) @binding(0) var<uniform> fog: HeightFog;
@if(MULTISAMPLED)
@group(1) @binding(1) var depth_texture: texture_depth_multisampled_2d;
@else
@group(1) @binding(1) var depth_texture: texture_depth_2d;
@group(1) @binding(2) var sky_map: texture_cube<f32>;
@group(1) @binding(3) var sky_sampler: sampler;

// The clouds' shadow maps for the sun (0) and the moon (1). Field order
// matches `sky::clouds::shadows::ShadowLight`.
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
@group(1) @binding(4) var<uniform> cloud_shadows: CloudShadows;
@group(1) @binding(5) var sun_cloud_shadow: texture_2d<f32>;
@group(1) @binding(6) var moon_cloud_shadow: texture_2d<f32>;
@group(1) @binding(7) var cloud_shadow_sampler: sampler;

const PI: f32 = 3.14159265358979;
const FRAC_1_4PI: f32 = 0.0795774715459477;
// Sky rays stop here (the layers are negligible far above the ground).
const MAX_DISTANCE: f32 = 20000.0;
// Rays below the horizon that hit nothing end on a ground plane this far
// below the base height (beyond the terrain, the atmosphere draws ground).
const FLOOR_BELOW_BASE: f32 = 20.0;
// Shadowing fades out over the last part of the shadow distance.
const SHADOW_FADE_START: f32 = 0.75;
// Lowest light elevation (sine) used for the slant path through the layers.
const MIN_LIGHT_SINE: f32 = 0.03;
// Multiple scattering, after Wrenninge et al. 2013 ("Oz"): each octave
// k adds b^k of the light with the optical depth towards the light scaled by
// a^k and the phase asymmetry by c^k.
const OCTAVES: u32 = 3u;
const OCTAVE_A: f32 = 0.5;
const OCTAVE_B: f32 = 0.5;
const OCTAVE_C: f32 = 0.5;
// Sky light reaching into the mist is attenuated by this fraction of the
// vertical optical depth above (diffusion keeps most of it).
const AMBIENT_EXTINCTION: f32 = 0.5;

// Extinction (1/m) of one layer at height y.
fn layer_density(layer: vec4<f32>, y: f32) -> f32 {
    return layer.x * exp(-(y - fog.base_height) / layer.y);
}

fn density(y: f32) -> f32 {
    return layer_density(fog.mist, y) + layer_density(fog.haze, y);
}

// Optical depth of one layer along a straight path of length t from height
// ya to height yb. Exact: the density is exponential in height, and height
// is linear along the path. Heights stay above the floor plane, so the
// exponentials cannot overflow.
fn layer_depth(layer: vec4<f32>, ya: f32, yb: f32, t: f32) -> f32 {
    let x = (yb - ya) / layer.y;
    let ea = exp(-(ya - fog.base_height) / layer.y);
    if (abs(x) < 1e-2) {
        // (1 - e^-x) / x, without the cancellation.
        return layer.x * ea * t * (1.0 - x * (0.5 - x / 6.0));
    }
    let eb = exp(-(yb - fog.base_height) / layer.y);
    return layer.x * t * (ea - eb) / x;
}

fn optical_depth(ya: f32, yb: f32, t: f32) -> f32 {
    return layer_depth(fog.mist, ya, yb, t) + layer_depth(fog.haze, ya, yb, t);
}

// Vertical optical depth from height y to the top of the layers.
fn column_above(y: f32) -> f32 {
    return layer_density(fog.mist, y) * fog.mist.y + layer_density(fog.haze, y) * fog.haze.y;
}

fn henyey_greenstein(cos_theta: f32, g: f32) -> f32 {
    let denom = 1.0 + g * g - 2.0 * g * cos_theta;
    return FRAC_1_4PI * (1.0 - g * g) / (denom * sqrt(denom));
}

// Sunlight (or moonlight) reaching a point: atmospheric transmittance along
// the light's path and the visible part of the disc above the horizon.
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

// Sky radiance (not pre-exposed) in a world direction. The atmosphere writes
// its cubemap with z flipped (cubemaps are left-handed).
fn sky_radiance(direction: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(sky_map, sky_sampler, vec3(direction.xy, -direction.z), 0.0).rgb
        * fog.sky_light_scale;
}

// Transmittance of the clouds towards a directional light at a world
// position, from the clouds' shadow map of that light (1 for any other
// light). The maps tile, as Bevy's lighting reads them.
fn cloud_shadow(to_light: vec3<f32>, position: vec3<f32>) -> f32 {
    let sun = cloud_shadows.lights[0];
    if (sun.enabled == 1u && dot(sun.to_light, to_light) > 0.9999) {
        let uv = (sun.uv_from_world * vec4(position, 1.0)).xy;
        return textureSampleLevel(sun_cloud_shadow, cloud_shadow_sampler, uv, 0.0).r;
    }
    let moon = cloud_shadows.lights[1];
    if (moon.enabled == 1u && dot(moon.to_light, to_light) > 0.9999) {
        let uv = (moon.uv_from_world * vec4(position, 1.0)).xy;
        return textureSampleLevel(moon_cloud_shadow, cloud_shadow_sampler, uv, 0.0).r;
    }
    return 1.0;
}

struct SkyLight {
    // Mean radiance over the upper hemisphere.
    mean: vec3<f32>,
    // Irradiance on a horizontal surface.
    irradiance: vec3<f32>,
}

// The upper hemisphere in four elevation bands (0-12°, 12-35°, 35-65°,
// 65-90°), each sampled on a ring at its middle elevation (8, 6, 4 and 1
// samples). xyz: direction; w: weight for the mean radiance (band solid
// angle / 2π / samples). Generated; see docs/decisions/0002b-fog.md.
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

fn sky_light() -> SkyLight {
    var mean = vec3(0.0);
    var irradiance = vec3(0.0);
    for (var i = 0u; i < SKY_SAMPLES; i++) {
        let sample = SKY_DIRECTIONS[i];
        let radiance = sky_radiance(sample.xyz);
        mean += radiance * sample.w;
        irradiance += radiance * SKY_IRRADIANCE_WEIGHTS[i];
    }
    return SkyLight(mean, irradiance);
}

// Shadow-map visibility of directional light `index` at a world position,
// faded to 1 towards the end of the shadow distance.
fn shadow_visibility(index: u32, position: vec3<f32>, to_light: vec3<f32>) -> f32 {
    let light = &lights.directional_lights[index];
    if (((*light).flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u) {
        return 1.0;
    }
    let view_z = position_world_to_view(position).z;
    let fade = smoothstep(
        SHADOW_FADE_START * fog.shadow_distance, fog.shadow_distance, -view_z);
    if (fade >= 1.0) {
        return 1.0;
    }
    let cascade = get_cascade_index(index, view_z);
    if (cascade >= (*light).num_cascades) {
        return 1.0;
    }
    let offset = (*light).shadow_depth_bias * to_light;
    let local = world_to_directional_light_local(index, cascade, vec4(position + offset, 1.0));
    if (local.w == 0.0) {
        return 1.0;
    }
    let array_index = i32((*light).depth_texture_base_index + cascade);
    let visible = sample_shadow_map_hardware(local.xy, local.z, array_index);
    return mix(visible, 1.0, fade);
}

// Most directional lights the fog considers (sun and moon).
const MAX_LIGHTS: u32 = 4u;

// Light scattered towards the eye per unit extinction at a point (before
// the albedo), from every directional light. `arriving` is each light's
// colour after the atmosphere, evaluated once at the eye: within the few
// tens of metres of height the fog spans it does not change.
fn direct_source(
    position: vec3<f32>,
    ray: vec3<f32>,
    arriving: ptr<function, array<vec3<f32>, MAX_LIGHTS>>,
    light_count: u32,
) -> vec3<f32> {
    var total = vec3(0.0);
    let column = column_above(position.y);
    for (var i = 0u; i < light_count; i++) {
        let light = &lights.directional_lights[i];
        let to_light = (*light).direction_to_light.xyz;
        let color = (*arriving)[i];
        if (all(color <= vec3(0.0))) {
            continue;
        }
        // Optical depth through the fog towards the light (plane-parallel).
        let slant = column / max(to_light.y, MIN_LIGHT_SINE);
        let cos_theta = dot(ray, to_light);
        var scattered = 0.0;
        var weight = 1.0;
        var depth_scale = 1.0;
        var g = fog.anisotropy;
        for (var octave = 0u; octave < OCTAVES; octave++) {
            scattered += weight * henyey_greenstein(cos_theta, g) * exp(-slant * depth_scale);
            weight *= OCTAVE_B;
            depth_scale *= OCTAVE_A;
            g *= OCTAVE_C;
        }
        let visible = shadow_visibility(i, position, to_light) * cloud_shadow(to_light, position);
        total += color * (scattered * visible);
    }
    return total;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let frag = in.position;
    let depth = textureLoad(depth_texture, vec2<i32>(frag.xy), 0);
    let ndc = frag_coord_to_ndc(frag).xy;
    let eye = view.world_position;

    // View ray and its length.
    var ray: vec3<f32>;
    var length_end: f32;
    if (depth > 0.0) {
        let end = position_ndc_to_world(vec3(ndc, depth));
        length_end = length(end - eye);
        ray = (end - eye) / max(length_end, 1e-4);
    } else {
        // Sky: reverse-Z puts the near plane at 1.
        ray = normalize(position_ndc_to_world(vec3(ndc, 1.0)) - eye);
        length_end = MAX_DISTANCE;
        let floor_height = fog.base_height - FLOOR_BELOW_BASE;
        if (ray.y < 0.0) {
            length_end = min(length_end, max(eye.y - floor_height, 0.0) / -ray.y);
        }
    }
    // Keep every height above the floor plane (camera included).
    let eye_y = max(eye.y, fog.base_height - FLOOR_BELOW_BASE);

    // Light that is the same everywhere: sky, ground bounce, night floor,
    // and each light's colour after the atmosphere.
    let sky = sky_light();
    var ground_irradiance = sky.irradiance;
    var arriving: array<vec3<f32>, MAX_LIGHTS>;
    let light_count = min(lights.n_directional_lights, MAX_LIGHTS);
    for (var i = 0u; i < light_count; i++) {
        let light = &lights.directional_lights[i];
        let to_light = (*light).direction_to_light.xyz;
        var color = (*light).color.rgb;
        if (any(color > vec3(0.0))) {
            color *= atmosphere_transmittance(eye, to_light, (*light).sun_disk_angular_size);
        }
        arriving[i] = color;
        // The ground around the eye is lit through the clouds' gaps.
        ground_irradiance += color * max(to_light.y, 0.0) * cloud_shadow(to_light, eye);
    }
    // Isotropic scattering sees the mean radiance over the whole sphere.
    let ambient = 0.5 * (sky.mean + fog.ground_albedo * ground_irradiance / PI)
        + vec3(fog.ambient_floor);

    // Segment boundaries: quadratic inside the shadow distance (dense near
    // the eye, where shafts are), geometric beyond.
    let near_end = min(length_end, fog.shadow_distance);
    let near_steps = max(fog.near_steps, 1u);
    var far_steps = 0u;
    if (length_end > near_end) {
        far_steps = max(fog.far_steps, 1u);
    }
    let jitter = interleaved_gradient_noise(frag.xy, globals.frame_count);

    var inscatter = vec3(0.0);
    var t_a = 0.0;
    var depth_a = 0.0;
    var transmittance_a = 1.0;
    let total_steps = near_steps + far_steps;
    for (var step = 1u; step <= total_steps; step++) {
        var t_b: f32;
        if (step <= near_steps) {
            let x = f32(step) / f32(near_steps);
            t_b = near_end * x * x;
        } else {
            let x = f32(step - near_steps) / f32(far_steps);
            t_b = near_end * pow(length_end / max(near_end, 1e-3), x);
        }
        let depth_b = optical_depth(eye_y, eye_y + ray.y * t_b, t_b);
        let transmittance_b = exp(-depth_b);
        // Fraction of the light scattered within this segment that reaches
        // the eye: integral of extinction x transmittance.
        let weight = transmittance_a - transmittance_b;
        if (weight > 1e-5) {
            let t = mix(t_a, t_b, jitter);
            let position = vec3(eye.x, eye_y, eye.z) + ray * t;
            let column = column_above(position.y);
            let source = direct_source(position, ray, &arriving, light_count)
                + ambient * exp(-AMBIENT_EXTINCTION * column);
            inscatter += weight * source;
        }
        t_a = t_b;
        depth_a = depth_b;
        transmittance_a = transmittance_b;
        if (transmittance_a < 1e-4) {
            break;
        }
    }

    let color = inscatter * fog.albedo * view.exposure;
    return vec4(color, 1.0 - transmittance_a);
}
