/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Cloud ray march, one fragment per trace pixel.
//
// The view ray crosses the layer between its shell boundaries, ending early
// at the scene depth (terrain and grass occlude clouds; inside the layer the
// ray starts at the eye). Each sample adds light from every directional
// light (sun, moon) through a short light march, and from the sky and the
// ground through the diffusion term. Integration is energy-conserving per
// step: L += T S (1 - e^(-sigma ds)), T *= e^(-sigma ds).
//
// Output 0: in-scattered light (pre-exposed) and transmittance.
// Output 1: transmittance-weighted cloud distance and the march limit, m.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_pbr::atmosphere::{
    functions::{calculate_visible_sun_ratio, clamp_to_surface},
    bruneton_functions::transmittance_lut_r_mu_to_uv,
};
import bevy_pbr::render::mesh_view_bindings::{
    view, lights,
    atmosphere, atmosphere_transmittance_texture, atmosphere_transmittance_sampler
};
import super::types::{
    CloudView, MAX_DISTANCE, VIEW_TRANSMITTANCE, VIEW_SUN_DEPTH, VIEW_DIRECT,
    VIEW_AMBIENT, VIEW_STEPS, VIEW_VIEW_DEPTH,
};
import super::bindings::clouds;
import super::medium::{
    PI, layer_segment, height_at, coarse_density, density_at, cloud_phase, beer_powder,
    diffusion, Sample,
};

@group(1) @binding(5) var<uniform> cloud_view: CloudView;
@group(1) @binding(6) var depth_texture: texture_depth_2d;
@group(1) @binding(7) var blue_noise: texture_2d<f32>;
@group(1) @binding(8) var sky_map: texture_cube<f32>;
@group(1) @binding(9) var sky_sampler: sampler;

// Most directional lights considered (sun and moon).
const MAX_LIGHTS: u32 = 2u;
// First light-march step, metres; each next one doubles.
const LIGHT_FIRST_STEP: f32 = 40.0;
// Optical depth below a sample is estimated from the local density over
// at most this distance, metres.
const MAX_DEPTH_BELOW: f32 = 1500.0;
// Golden ratio conjugate: animates the blue noise per frame.
const GOLDEN: f32 = 0.618034;
// Steps never shorter than this, metres.
const MIN_STEP: f32 = 15.0;
// Fine step as a share of the distance from the eye.
const FINE_STEP_PER_METRE: f32 = 0.01;
// Empty fine samples in a row before the march goes back to coarse probes.
const EMPTY_RUN: u32 = 6u;
// Optical depth shown as white by the depth debug views (log scale).
const DEBUG_DEPTH_WHITE: f32 = 64.0;

fn debug_depth(tau: f32) -> f32 {
    return log2(1.0 + tau) / log2(1.0 + DEBUG_DEPTH_WHITE);
}

struct Light {
    direction: vec3<f32>,
    // Irradiance arriving at the layer (lux), zero if dark.
    color: vec3<f32>,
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

// Sky radiance (not pre-exposed). The atmosphere writes its cubemap with z
// flipped (cubemaps are left-handed).
fn sky_radiance(direction: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(sky_map, sky_sampler, vec3(direction.xy, -direction.z), 0.0).rgb;
}

// Irradiance of the clear sky on a horizontal surface: the zenith and two
// rings (20° and 50° elevation, four samples each) standing for the bands
// 65-90°, 0-35° and 35-65°, weighted by each band's projected solid angle
// (0.562, 1.034 / 4 and 1.546 / 4 of pi's total).
fn sky_irradiance() -> vec3<f32> {
    var irradiance = sky_radiance(vec3(0.0, 1.0, 0.0)) * 0.562;
    for (var i = 0u; i < 4u; i++) {
        let azimuth = f32(i) * 0.5 * PI + 0.25 * PI;
        let around = vec2(cos(azimuth), sin(azimuth));
        let low = vec3(around.x * 0.940, 0.342, around.y * 0.940);
        let high = vec3(around.x * 0.643, 0.766, around.y * 0.643);
        irradiance += sky_radiance(low) * 0.2585 + sky_radiance(high) * 0.3865;
    }
    return irradiance;
}

// Optical depth from `p` towards a light, through the layer.
fn light_depth(p: vec3<f32>, to_light: vec3<f32>) -> f32 {
    var depth = 0.0;
    var t = 0.0;
    var step = LIGHT_FIRST_STEP;
    for (var i = 0u; i < clouds.light_steps; i++) {
        let q = p + to_light * (t + 0.5 * step);
        if (height_at(q) > clouds.top) {
            break;
        }
        var sample: Sample;
        // Detail only matters close to the sample.
        if (i < 2u) {
            sample = density_at(q, step);
        } else {
            sample = coarse_density(q, step);
        }
        depth += sample.density * clouds.extinction * step;
        t += step;
        step *= 2.0;
    }
    return depth;
}

struct MarchOutput {
    @location(0) light: vec4<f32>,
    @location(1) depth: vec2<f32>,
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> MarchOutput {
    let trace_pixel = vec2<u32>(in.position.xy);
    // A different point of the pixel every frame (R2 sequence): the
    // temporal resolve turns these into an antialiased edge.
    let subpixel = fract(vec2(0.5) + f32(clouds.frame % 256u) * vec2(0.7548777, 0.5698403)) - 0.5;
    let uv = (floor(in.position.xy) + 0.5 + subpixel) / cloud_view.trace_size;
    let full_pixel = min(vec2<u32>(uv * cloud_view.target_size), vec2<u32>(cloud_view.target_size) - 1u);
    let depth = textureLoad(depth_texture, full_pixel, 0);
    let eye = view.world_position;

    // View ray from the unjittered matrices: the clouds stay still under
    // TAA's jitter.
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let near = cloud_view.world_from_clip * vec4(ndc, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w - eye);
    var limit = MAX_DISTANCE;
    if (depth > 0.0) {
        let hit = view.world_from_clip * vec4(ndc, depth, 1.0);
        limit = min(limit, length(hit.xyz / hit.w - eye));
    }

    var out: MarchOutput;
    out.light = vec4(0.0, 0.0, 0.0, 1.0);
    out.depth = vec2(limit, limit);
    let segment = layer_segment(eye, ray, limit);
    if (segment.x >= segment.y) {
        return out;
    }

    // Lights at the layer: each directional light after the atmosphere,
    // evaluated where the ray enters the layer.
    let entry = eye + ray * segment.x;
    var light_list: array<Light, MAX_LIGHTS>;
    let light_count = min(lights.n_directional_lights, MAX_LIGHTS);
    var ground_direct = vec3(0.0);
    // The brightest light at the layer, for the sun-depth debug view.
    var key_light = 0u;
    var key_brightness = 0.0;
    for (var i = 0u; i < light_count; i++) {
        let light = &lights.directional_lights[i];
        let to_light = (*light).direction_to_light.xyz;
        var color = (*light).color.rgb;
        if (any(color > vec3(0.0))) {
            let disc = (*light).sun_disk_angular_size;
            ground_direct += color * atmosphere_transmittance(eye, to_light, disc) * max(to_light.y, 0.0);
            color *= atmosphere_transmittance(entry, to_light, disc);
        }
        light_list[i] = Light(to_light, color);
        let brightness = dot(color, vec3(0.2126, 0.7152, 0.0722));
        if (brightness > key_brightness) {
            key_light = i;
            key_brightness = brightness;
        }
    }
    // Sky light on the top of the layer (the sky above it is clear), with
    // the night floor; ground bounce from below. The ground's light is the
    // clear-sky global reduced by cover (Kasten & Czeplak: 1 - 0.75 C^3.4).
    let clear_sky = sky_irradiance();
    let sky_above = clear_sky + vec3(PI * clouds.ambient_floor);
    let clear_global = clear_sky + ground_direct;
    let cover = clouds.cover;
    let ground_below = clouds.ground_albedo * clear_global * (1.0 - 0.75 * pow(cover, 3.4)) / PI;

    // Adaptive march: coarse probes of the cheap density cross empty
    // space; on a hit the march steps back to the last empty probe and goes
    // on in fine steps that grow with distance (the pixel's footprint grows
    // the same way), until a run of empty samples hands it back.
    let length_in = segment.y - segment.x;
    let steps = max(clouds.steps, 1u);
    let coarse_step = max(length_in / f32(steps), MIN_STEP);
    let noise = textureLoad(blue_noise, trace_pixel % vec2<u32>(textureDimensions(blue_noise)), 0).r;
    let jitter = fract(noise + f32(clouds.frame % 64u) * GOLDEN);

    // Angle one trace pixel spans (clip_from_view[1][1] is 1 / tan(fov / 2)):
    // the noise mips follow the pixel's footprint across the ray, which is
    // much smaller than the step along it.
    let pixel_angle = 2.0 / (view.clip_from_view[1][1] * cloud_view.trace_size.y);

    var transmittance = 1.0;
    var light = vec3(0.0);
    // Debug views: the direct and ambient shares, the iterations, the
    // optical depth along the ray and towards the key light.
    var direct_light = vec3(0.0);
    var iterations = 0u;
    var view_depth = 0.0;
    var key_depth = 0.0;
    var weighted_distance = 0.0;
    var weight_sum = 0.0;
    var t = segment.x + jitter * coarse_step;
    var last_empty = segment.x;
    var fine = false;
    var empty_run = 0u;
    for (var i = 0u; i < steps * 2u && t < segment.y; i++) {
        iterations = i + 1u;
        let p = eye + ray * t;
        if (!fine) {
            if (coarse_density(p, t * pixel_angle).density <= 0.0) {
                last_empty = t;
                t += coarse_step;
                continue;
            }
            fine = true;
            empty_run = 0u;
            let fine_step = clamp(t * FINE_STEP_PER_METRE, MIN_STEP, coarse_step);
            t = max(last_empty, segment.x) + jitter * fine_step;
            continue;
        }
        let ds = clamp(t * FINE_STEP_PER_METRE, MIN_STEP, coarse_step);
        let sample = density_at(p, t * pixel_angle);
        if (sample.density <= 0.0) {
            empty_run += 1u;
            if (empty_run >= EMPTY_RUN) {
                fine = false;
                last_empty = t;
            }
            t += ds;
            continue;
        }
        empty_run = 0u;
        let sigma = sample.density * clouds.extinction;
        let h = height_at(p);
        let above = max(clouds.top - h, 0.0);
        let below = min(max(h - clouds.base, 0.0), MAX_DEPTH_BELOW);
        var source = vec3(0.0);
        var towards_key = 0.0;
        for (var l = 0u; l < light_count; l++) {
            let lt = light_list[l];
            if (all(lt.color <= vec3(0.0))) {
                continue;
            }
            let towards = light_depth(p, lt.direction);
            if (l == key_light) {
                towards_key = towards;
            }
            // Optical depth away from the light: the local density over
            // the rest of the layer behind the sample.
            let mu = max(abs(lt.direction.y), 0.15);
            let away = sigma * min(select(above, below, lt.direction.y >= 0.0) / mu, MAX_DEPTH_BELOW);
            let cos_theta = dot(ray, lt.direction);
            source += lt.color * (cloud_phase(cos_theta) * beer_powder(towards, cos_theta)
                + diffusion(towards, away));
        }
        let direct_source = source;
        // Sky light enters from above, bounced light from below; both
        // diffuse through the local column.
        let tau_above = sigma * min(above, MAX_DEPTH_BELOW);
        let tau_below = sigma * below;
        source += sky_above * diffusion(tau_above, tau_below);
        source += PI * ground_below * diffusion(tau_below, tau_above);

        let step_transmittance = exp(-sigma * ds);
        let absorbed = transmittance * (1.0 - step_transmittance);
        light += source * absorbed;
        direct_light += direct_source * absorbed;
        key_depth += towards_key * absorbed;
        view_depth += sigma * ds;
        weighted_distance += t * absorbed;
        weight_sum += absorbed;
        transmittance *= step_transmittance;
        // Past this the rest of the cloud is opaque for all purposes;
        // keeping the 1% would still show the sun disc through it.
        if (transmittance < 0.01) {
            transmittance = 0.0;
            break;
        }
        t += ds;
    }

    out.light = vec4(light * view.exposure, transmittance);
    switch clouds.debug_view {
        case VIEW_TRANSMITTANCE: {
            out.light = vec4(vec3(transmittance), 0.0);
        }
        case VIEW_SUN_DEPTH: {
            out.light = vec4(vec3(debug_depth(key_depth / max(weight_sum, 1e-6))), 0.0);
        }
        case VIEW_DIRECT: {
            out.light = vec4(direct_light * view.exposure, transmittance);
        }
        case VIEW_AMBIENT: {
            out.light = vec4((light - direct_light) * view.exposure, transmittance);
        }
        case VIEW_STEPS: {
            out.light = vec4(vec3(f32(iterations) / f32(steps * 2u)), 0.0);
        }
        case VIEW_VIEW_DEPTH: {
            out.light = vec4(vec3(debug_depth(view_depth)), 0.0);
        }
        default: {}
    }
    let cloud_distance = select(limit, weighted_distance / max(weight_sum, 1e-6), weight_sum > 1e-6);
    out.depth = vec2(cloud_distance, limit);
    return out;
}
