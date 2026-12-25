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
// light (sun, moon) through a short light march spread in a cone, and from
// the sky and the ground through the diffusion term. A light's diffuse
// share is fed by the flux that enters the cloud (`entering_flux`), so a
// deck dims with the sun's elevation while faces turned to the sun stay
// bright. Integration is energy-conserving per
// step: L += T S (1 - e^(-sigma ds)), T *= e^(-sigma ds).
//
// Storm cells (`storm.wesl`) stand on the layer and rise far above it:
// the ray is marched a second time over the stretch above the layer's top
// that passes through a cell's tower or anvil, in the order the two
// stretches lie along it.
//
// Lightning (`weather::storm::lightning`) glows inside the cloud: each
// flash lit this frame is a source the cloud diffuses, bright round it
// and fading over kilometres. It lights the rain under the base as a
// light in clear air.
//
// Below the base, showers are a thin grey medium lit by the light under
// the clouds: the shower around the eye, which ends a little way off, and
// further out the shafts under the cells, which veil what is behind them
// and trail back from their cloud.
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
    CloudView, MAX_DISTANCE, VIEW_OFF, VIEW_TRANSMITTANCE, VIEW_SUN_DEPTH, VIEW_DIRECT,
    VIEW_AMBIENT, VIEW_STEPS, VIEW_VIEW_DEPTH,
};
import super::bindings::clouds;
import package::shaders::sky::ambient_types::{
    TEXEL_SKY_MEAN, TEXEL_SKY_IRRADIANCE, TEXEL_LIGHT_AT_EYE,
};
import super::medium::{
    PI, layer_segment, height_at, coarse_density, density_at, cloud_phase, beer_powder,
    diffusion, Sample, below, rain_shaft, local_shower_path, SHAFT_NEAR,
};
import super::storm::{storm_reach, storm_shade, storm_rain};

@group(1) @binding(5) var<uniform> cloud_view: CloudView;
@group(1) @binding(6) var depth_texture: texture_depth_2d;
@group(1) @binding(7) var blue_noise: texture_2d<f32>;
@group(1) @binding(8) var sky_constants: texture_2d<f32>;

// Most directional lights considered (sun and moon).
const MAX_LIGHTS: u32 = 2u;
// First light-march step, metres; each next one doubles.
const LIGHT_FIRST_STEP: f32 = 40.0;
// Optical depth below a sample is estimated from the local density over
// at most this distance, metres.
const MAX_DEPTH_BELOW: f32 = 1500.0;
// Golden ratio conjugate: animates the blue noise per frame.
const GOLDEN: f32 = 0.618034;
// Coarse probes never shorter than this, metres.
const MIN_STEP: f32 = 15.0;
// Fine steps never shorter than this, metres: near the eye the near detail
// octave (about 3 m voxels) needs steps of a few metres.
const MIN_FINE_STEP: f32 = 4.0;
// Fine step as a share of the distance from the eye.
const FINE_STEP_PER_METRE: f32 = 0.012;
// Empty fine samples in a row before the march goes back to coarse probes.
const EMPTY_RUN: u32 = 6u;
// Samples along the ray below the base for the rain shafts, and how far
// out they go, metres.
const SHAFT_STEPS: u32 = 20u;
const SHAFT_FAR: f32 = 25000.0;
// Single-scattering albedo of rain (clear water drops) and how much of
// the light under the clouds reaches the inside of a shaft's core, which
// stands under the thickest cloud.
const SHAFT_ALBEDO: f32 = 0.95;
const SHAFT_CORE_LIGHT: f32 = 0.3;
// The same for the shower around the eye.
const SHAFT_LOCAL_LIGHT: f32 = 0.8;
// The same inside the rain of a storm cell, under the whole depth of it.
const SHAFT_STORM_LIGHT: f32 = 0.1;
// Share of the ground's light under the open deck that there is under a
// storm cell to light its base (`weather::storm::cells::passage`).
const STORM_GROUND_LIGHT: f32 = 0.25;
// A storm sample sees the sky through at most this much cloud, metres.
const MAX_STORM_DEPTH: f32 = 6000.0;
// Lightning inside a cloud: the light of a flash diffuses outwards (as
// 1 / r from its middle, `weather::storm::lightning::light`) and leaks
// out of the cloud on the way: FLASH_REACH is the distance the glow falls
// by e over, metres.
const FLASH_REACH: f32 = 3000.0;
// Colour of the glow: white with a little blue (luminance 1).
const FLASH_COLOR: vec3<f32> = vec3<f32>(0.92, 0.96, 1.12);
// Optical depth shown as white by the depth debug views (log scale).
const DEBUG_DEPTH_WHITE: f32 = 64.0;

fn debug_depth(tau: f32) -> f32 {
    return log2(1.0 + tau) / log2(1.0 + DEBUG_DEPTH_WHITE);
}

// Source of the flashes' light at a point inside cloud, cd/m².
fn flash_in_cloud(p: vec3<f32>) -> vec3<f32> {
    var glow = 0.0;
    for (var i = 0u; i < clouds.flash_count; i++) {
        let flash = clouds.flashes[i];
        let d = distance(p, flash.at.xyz);
        let size = flash.at.w;
        glow += flash.light.x * exp(-d / FLASH_REACH) * size / sqrt(d * d + size * size);
    }
    return FLASH_COLOR * glow;
}

// The same at a point in the rain under the clouds: the light that got
// out of the cloud, in clear air (as 1 / r²), scattered evenly.
fn flash_in_rain(p: vec3<f32>) -> vec3<f32> {
    var glow = 0.0;
    for (var i = 0u; i < clouds.flash_count; i++) {
        let flash = clouds.flashes[i];
        let offset = p - flash.at.xyz;
        let size2 = flash.at.w * flash.at.w;
        glow += flash.light.y * size2 / (dot(offset, offset) + size2);
    }
    return FLASH_COLOR * glow;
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

// Per-frame sky light (`sky::ambient`), not pre-exposed.
fn sky_constant(texel: u32) -> vec3<f32> {
    return textureLoad(sky_constants, vec2(texel, 0u), 0).rgb;
}

// Where the light samples sit across the cone around the light direction
// (Schneider 2015, slide 83), as offsets per unit distance: the first on
// the axis, the last (the far one) close to it. Density beside the straight
// line softens the shadowing.
const CONE_KERNEL: array<vec3<f32>, 6> = array<vec3<f32>, 6>(
    vec3<f32>(0.0, 0.0, 0.0),
    vec3<f32>(0.5, -0.3, 0.4),
    vec3<f32>(-0.6, 0.2, 0.5),
    vec3<f32>(0.2, 0.7, -0.5),
    vec3<f32>(-0.4, -0.6, -0.5),
    vec3<f32>(0.1, 0.2, -0.2),
);
// Half-width of the cone, per unit distance.
const CONE_SPREAD: f32 = 0.25;
// Lowest sine of a light's elevation used for the flux onto the layer.
const MIN_ELEVATION_SINE: f32 = 0.05;

struct LightPath {
    // Optical depth from the sample towards the light.
    depth: f32,
    // How open the sample is towards the light, from the density one step
    // sunward against the density here: 1 with nothing sunward (the lit
    // skin of the cloud), 0 inside it, -1 where much denser cloud lies
    // sunward (a face turned away).
    facing: f32,
}

// Marches from `p` (density `here`) towards a light, through the layer.
fn light_path(p: vec3<f32>, to_light: vec3<f32>, here: f32) -> LightPath {
    var path = LightPath(0.0, 1.0);
    var t = 0.0;
    var step = LIGHT_FIRST_STEP;
    for (var i = 0u; i < clouds.light_steps; i++) {
        let mid = t + 0.5 * step;
        let q = p + (to_light + CONE_KERNEL[i % 6u] * CONE_SPREAD) * mid;
        if (height_at(q) > max(clouds.top, clouds.storm_top)) {
            break;
        }
        var sample: Sample;
        // Detail only matters close to the sample: from the second step
        // (80 m) on, the detail volume's mip is nearly flat.
        if (i < 1u) {
            sample = density_at(q, step);
            path.facing = clamp((here - sample.density) / max(max(here, sample.density), 1e-4), -1.0, 1.0);
        } else {
            sample = coarse_density(q, step);
        }
        path.depth += sample.density * clouds.extinction * step;
        t += step;
        step *= 2.0;
    }
    // An anvil high above shades what is under it.
    if (clouds.storm_count > 0u) {
        let q = p + to_light * t;
        path.depth += storm_shade(q, height_at(q), to_light);
    }
    return path;
}

// The flux that feeds the diffuse light at a sample, per unit of the
// light's irradiance. Deep in the cloud it is what entered through the
// layer's face, the sine of the light's elevation; in the lit skin the beam
// itself arrives; a face turned away gets less than the layer's share.
fn entering_flux(facing: f32, to_light: vec3<f32>) -> f32 {
    let slab = max(abs(to_light.y), MIN_ELEVATION_SINE);
    return select(slab * (1.0 + facing), mix(slab, 1.0, facing), facing >= 0.0);
}

// The stretch of the ray above the layer's top that can hold storm cloud,
// within [0, limit]. x > y when there is none.
fn storm_segment(origin: vec3<f32>, dir: vec3<f32>, limit: f32) -> vec2<f32> {
    let none = vec2(1.0, 0.0);
    if (clouds.storm_count == 0u || clouds.storm_top <= clouds.top) {
        return none;
    }
    let under_storm = below(origin, dir, clouds.storm_top);
    if (under_storm.x > under_storm.y) {
        return none;
    }
    var start = max(under_storm.x, 0.0);
    var to = min(under_storm.y, limit);
    let under_top = below(origin, dir, clouds.top);
    if (under_top.x <= under_top.y) {
        if (height_at(origin) <= clouds.top) {
            // From where the ray leaves the layer upwards.
            start = max(start, under_top.y);
        } else {
            // Down to where it enters the layer.
            to = min(to, max(under_top.x, 0.0));
        }
    }
    if (start >= to) {
        return none;
    }
    return storm_reach(origin, dir, start, to);
}

struct MarchOutput {
    @location(0) light: vec4<f32>,
    @location(1) depth: vec2<f32>,
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> MarchOutput {
    let trace_pixel = vec2<u32>(in.position.xy);
    // Every frame traces the same ray, through the middle of the pixel. (A
    // different point of the pixel each frame moved the whole sky by that
    // much each frame: the resolve's clip let it through, and it showed as
    // a shake.)
    let uv = (floor(in.position.xy) + 0.5) / cloud_view.trace_size;
    let eye = view.world_position;

    // View ray from the unjittered matrices: the clouds stay still under
    // TAA's jitter. The matrix is the eye's own (`CloudView`): a point of
    // the near plane less the eye, both in world metres, is good to about
    // a pixel a kilometre from the origin, and the sky hopped with every
    // breath.
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let near = cloud_view.ray_from_clip * vec4(ndc, 1.0, 1.0);
    let ray = normalize(near.xyz / near.w);
    // A ray that climbs is marched as sky whatever stands in it: a tree, a
    // roof, a far hill. The scene's depth along a tree's edge is different
    // every frame under TAA's jitter, and a march that ended at the tree
    // in one frame and at the sky in the next left holes in the cloud
    // beside the leaves, with the bright clear sky in them. The composite
    // keeps the cloud off the pixels of the thing itself.
    //
    // A ray that falls ends at the ground: the farthest thing in the
    // pixel's footprint (reversed depth: the least), from a fixed 3 x 3 of
    // its texels.
    var limit = MAX_DISTANCE;
    if (ray.y <= 0.0) {
        let texels = cloud_view.target_size / cloud_view.trace_size;
        let last_texel = vec2<i32>(cloud_view.target_size) - 1;
        var depth = 1.0;
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                let at = (floor(in.position.xy) + 0.5 + vec2<f32>(f32(dx), f32(dy)) / 3.0) * texels;
                depth = min(depth, textureLoad(depth_texture, clamp(vec2<i32>(at), vec2(0), last_texel), 0));
            }
        }
        if (depth > 0.0) {
            let hit = view.world_from_clip * vec4(ndc, depth, 1.0);
            limit = min(limit, length(hit.xyz / hit.w - eye));
        }
    }

    var out: MarchOutput;
    out.light = vec4(0.0, 0.0, 0.0, 1.0);
    out.depth = vec2(limit, limit);
    let segment = layer_segment(eye, ray, limit);
    let towers = storm_segment(eye, ray, limit);
    let shafts = (clouds.rain_extinction > 0.0 || clouds.rain_local > 0.0 || clouds.storm_count > 0u)
        && clouds.debug_view == VIEW_OFF && height_at(eye) < clouds.base;
    if (segment.x >= segment.y && towers.x >= towers.y && !shafts) {
        return out;
    }

    // Lights at the layer: each directional light after the atmosphere,
    // evaluated where the ray enters the layer.
    let entry = eye + ray * min(segment.x, MAX_DISTANCE);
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
            ground_direct += sky_constant(TEXEL_LIGHT_AT_EYE + i) * max(to_light.y, 0.0);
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
    let clear_sky = sky_constant(TEXEL_SKY_IRRADIANCE);
    let sky_above = clear_sky + vec3(PI * clouds.ambient_floor);
    let clear_global = clear_sky + ground_direct;
    let cover = clouds.cover;
    let ground_below = clouds.ground_albedo * clear_global * (1.0 - 0.75 * pow(cover, 3.4)) / PI;

    // Adaptive march: coarse probes of the cheap density cross empty
    // space; on a hit the march steps back to the last empty probe and goes
    // on in fine steps that grow with distance (the pixel's footprint grows
    // the same way), until a run of empty samples hands it back.
    let steps = max(clouds.steps, 1u);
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
    // Rain shafts: the stretch of the ray under the base, from where the
    // shafts start to the cloud, the ground or the scene.
    if (shafts) {
        var end = min(limit, SHAFT_FAR);
        let under_base = below(eye, ray, clouds.base);
        end = min(end, under_base.y);
        let under_ground = below(eye, ray, 0.0);
        if (under_ground.x <= under_ground.y && under_ground.x > 0.0) {
            end = min(end, under_ground.x);
        }
        // Drops throw light on forwards, so a veil of rain shows the sky
        // behind it: the mean radiance of the sky under the clouds.
        let under_clouds = sky_constant(TEXEL_SKY_MEAN) + vec3(clouds.ambient_floor);
        // The shower around the eye, in front of everything else.
        if (end > 0.0) {
            let path = local_shower_path(end);
            let local_transmittance = exp(-clouds.rain_local * path);
            let absorbed = 1.0 - local_transmittance;
            var lit = under_clouds * SHAFT_LOCAL_LIGHT;
            if (clouds.flash_count > 0u && absorbed > 0.0) {
                lit += flash_in_rain(eye + ray * (0.5 * min(end, SHAFT_NEAR.y)));
            }
            light += SHAFT_ALBEDO * lit * absorbed;
            weighted_distance += 0.5 * min(end, SHAFT_NEAR.y) * absorbed;
            weight_sum += absorbed;
            transmittance *= local_transmittance;
        }
        let start = SHAFT_NEAR.x;
        if (end > start) {
            let ds = (end - start) / f32(SHAFT_STEPS);
            for (var i = 0u; i < SHAFT_STEPS; i++) {
                let ts = start + (f32(i) + jitter) * ds;
                let p = eye + ray * ts;
                let distant = smoothstep(SHAFT_NEAR.x, SHAFT_NEAR.y, ts);
                var core = 0.0;
                if (clouds.rain_extinction > 0.0) {
                    core = rain_shaft(p) * distant;
                }
                var storm = 0.0;
                if (clouds.storm_count > 0u) {
                    let fallen = clamp(1.0 - height_at(p) / clouds.base, 0.0, 1.0);
                    storm = storm_rain(p.xz, fallen) * distant;
                }
                let shower = clouds.rain_extinction * core;
                let sigma = shower + storm;
                if (sigma <= 0.0) {
                    continue;
                }
                let lit = (shower * mix(1.0, SHAFT_CORE_LIGHT, core) + storm * SHAFT_STORM_LIGHT) / sigma;
                let step_transmittance = exp(-sigma * ds);
                let absorbed = transmittance * (1.0 - step_transmittance);
                var shaft_light = under_clouds * lit;
                if (clouds.flash_count > 0u) {
                    shaft_light += flash_in_rain(p);
                }
                light += SHAFT_ALBEDO * shaft_light * absorbed;
                weighted_distance += ts * absorbed;
                weight_sum += absorbed;
                transmittance *= step_transmittance;
            }
        }
    }

    // The layer and the storm clouds above it, nearest first.
    var stretches = array<vec2<f32>, 2>(segment, towers);
    if (height_at(eye) > clouds.top) {
        stretches = array<vec2<f32>, 2>(towers, segment);
    }
    for (var stretch = 0u; stretch < 2u; stretch++) {
    let segment = stretches[stretch];
    if (segment.x >= segment.y || transmittance <= 0.0) {
        continue;
    }
    let coarse_step = max((segment.y - segment.x) / f32(steps), MIN_STEP);
    var t = segment.x + jitter * coarse_step;
    var last_empty = segment.x;
    var fine = false;
    var empty_run = 0u;
    for (var i = 0u; i < steps * 2u && t < segment.y; i++) {
        iterations += 1u;
        let p = eye + ray * t;
        if (!fine) {
            if (coarse_density(p, t * pixel_angle).density <= 0.0) {
                last_empty = t;
                t += coarse_step;
                continue;
            }
            fine = true;
            empty_run = 0u;
            let fine_step = clamp(t * FINE_STEP_PER_METRE, MIN_FINE_STEP, coarse_step);
            t = max(last_empty, segment.x) + jitter * fine_step;
            continue;
        }
        let ds = clamp(t * FINE_STEP_PER_METRE, MIN_FINE_STEP, coarse_step);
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
        // Depth of cloud above and below the sample in its own column.
        let above = max(sample.column.y - h, 0.0);
        let below = min(max(h - sample.column.x, 0.0), MAX_DEPTH_BELOW);
        var source = vec3(0.0);
        var towards_key = 0.0;
        for (var l = 0u; l < light_count; l++) {
            let lt = light_list[l];
            if (all(lt.color <= vec3(0.0))) {
                continue;
            }
            let path = light_path(p, lt.direction, sample.density);
            let towards = path.depth;
            if (l == key_light) {
                towards_key = towards;
            }
            // Optical depth away from the light: the local density over
            // the rest of the layer behind the sample.
            let mu = max(abs(lt.direction.y), 0.15);
            let away = sigma * min(select(above, below, lt.direction.y >= 0.0) / mu, MAX_DEPTH_BELOW);
            let cos_theta = dot(ray, lt.direction);
            source += lt.color * (cloud_phase(cos_theta) * beer_powder(towards, cos_theta)
                + diffusion(towards, away) * entering_flux(path.facing, lt.direction));
        }
        let direct_source = source;
        // Sky light enters from above, bounced light from below; both
        // diffuse through the local column.
        // A storm cloud is far deeper than the layer, and open to the sky
        // at its sides; the ground under it is dark.
        let sky_depth = mix(
            min(above, MAX_DEPTH_BELOW),
            min(sample.open, MAX_STORM_DEPTH),
            sample.storm,
        );
        let tau_above = sigma * sky_depth;
        let tau_below = sigma * below;
        source += sky_above * diffusion(tau_above, tau_below);
        source += PI * ground_below * mix(1.0, STORM_GROUND_LIGHT, sample.storm)
            * diffusion(tau_below, tau_above);
        if (clouds.flash_count > 0u) {
            source += flash_in_cloud(p);
        }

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
        // (The view-depth debug view measures the whole column.)
        if (transmittance < 0.01 && clouds.debug_view != VIEW_VIEW_DEPTH) {
            transmittance = 0.0;
            break;
        }
        t += ds;
    }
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
