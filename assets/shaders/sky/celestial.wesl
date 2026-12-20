/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Celestial background, drawn at infinity (depth 0) so the atmosphere pass
// treats it as sky: it outputs inscatter + this * transmittance. Values are
// radiance in cd/m^2 times the view exposure, like every other lit surface.

import bevy_pbr::render::mesh_view_bindings::view;
import super::celestial_types::{SkyParams, FLAG_STAR_TEXTURE};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sky: SkyParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var moon_albedo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var moon_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var stars: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var stars_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var moon_normal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var moon_normal_sampler: sampler;

const PI: f32 = 3.14159265358979;

// Largest pre-exposed value written, below the f16 limit with bloom headroom.
const MAX_OUTPUT: f32 = 32768.0;

// Power-law limb darkening exponents for R, G, B (fit to Neckel & Labs 1994
// at roughly 680, 550 and 450 nm).
const LIMB_ALPHA: vec3<f32> = vec3<f32>(0.397, 0.503, 0.652);

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) direction: vec3<f32>,
}

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    // A direction (w = 0) ignores the camera position: the sphere is always
    // centred on the eye and infinitely far away.
    out.clip_position = view.clip_from_world * vec4<f32>(vertex.position, 0.0);
    out.clip_position.z = 0.0;
    out.direction = vertex.position;
    return out;
}

// Coverage of a disc of angular radius `radius` at angular distance `angle`,
// antialiased over one pixel.
fn disc_coverage(angle: f32, radius: f32, pixel: f32) -> f32 {
    return clamp((radius - angle) / max(pixel, 1e-7) + 0.5, 0.0, 1.0);
}

fn sun_radiance(dir: vec3<f32>, pixel: f32) -> vec3<f32> {
    let cos_angle = dot(dir, sky.sun_direction);
    let angle = acos(clamp(cos_angle, -1.0, 1.0));
    let radius = sky.sun_angular_radius;
    let coverage = disc_coverage(angle, radius, pixel);
    if coverage <= 0.0 {
        return vec3<f32>(0.0);
    }
    // mu = cosine of the angle between the line of sight and the surface
    // normal of the solar sphere.
    let r = min(angle / radius, 1.0);
    let mu = sqrt(max(1.0 - r * r, 0.0));
    // Centre radiance such that the disc integrates to the solar
    // illuminance: E = L0 * pi * radius^2 * 2 / (alpha + 2).
    let solid_angle = PI * radius * radius;
    let centre = sky.sun_illuminance / solid_angle * (LIMB_ALPHA + 2.0) * 0.5;
    return centre * pow(vec3<f32>(max(mu, 1e-4)), LIMB_ALPHA) * coverage;
}

// ---------------------------------------------------------------- stars --

// Illuminance of a magnitude-0 star above the atmosphere, lux.
const MAG0_LUX: f32 = 2.54e-6;
// Procedural stars: one per cell of a cube-sphere grid.
const STAR_CELLS: f32 = 160.0;
const STAR_CELL_COUNT: f32 = 153600.0; // 6 faces * 160^2
const LOG2_10: f32 = 3.321928;

fn hash3(p: vec3<u32>) -> vec3<f32> {
    // PCG3D (Jarzynski & Olano 2020).
    var v = p * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v) * (1.0 / 4294967295.0);
}

// Linear RGB of a star with colour index B-V, unit luminance.
fn star_color(b_minus_v: f32) -> vec3<f32> {
    // Ballesteros (2012) temperature, then a blackbody fit in sRGB.
    let t = 46.0 * (1.0 / (0.92 * b_minus_v + 1.7) + 1.0 / (0.92 * b_minus_v + 0.62));
    var srgb: vec3<f32>;
    if t <= 66.0 {
        srgb.r = 1.0;
        srgb.g = clamp(0.3900816 * log(t) - 0.6318414, 0.0, 1.0);
    } else {
        srgb.r = clamp(1.292936 * pow(t - 60.0, -0.1332047), 0.0, 1.0);
        srgb.g = clamp(1.1298909 * pow(t - 60.0, -0.0755148), 0.0, 1.0);
    }
    if t >= 66.0 {
        srgb.b = 1.0;
    } else if t <= 19.0 {
        srgb.b = 0.0;
    } else {
        srgb.b = clamp(0.5432068 * log(t - 10.0) - 1.1962541, 0.0, 1.0);
    }
    let linear = pow(srgb, vec3<f32>(2.2));
    return linear / max(dot(linear, vec3<f32>(0.2126, 0.7152, 0.0722)), 1e-4);
}

// Direction of point (u, v) in [-1, 1]^2 on cube face `axis` with `sign`.
fn cube_direction(axis: u32, sign: f32, uv: vec2<f32>) -> vec3<f32> {
    var d: vec3<f32>;
    if axis == 0u {
        d = vec3<f32>(sign, uv.x, uv.y);
    } else if axis == 1u {
        d = vec3<f32>(uv.y, sign, uv.x);
    } else {
        d = vec3<f32>(uv.x, uv.y, sign);
    }
    return normalize(d);
}

// Magnitude-calibrated random starfield. Cumulative counts over the sky
// follow log10 N(<m) = 0.48 m + 0.68 (about 3600 stars brighter than m 6),
// down to m 9.4. Each star is a pixel-sized Gaussian that integrates to its
// illuminance, so its brightness does not depend on resolution.
fn procedural_stars(eq: vec3<f32>, pixel: f32) -> vec3<f32> {
    let a = abs(eq);
    var axis = 2u;
    var major = eq.z;
    var uv = vec2<f32>(eq.x, eq.y) / a.z;
    if a.x >= a.y && a.x >= a.z {
        axis = 0u;
        major = eq.x;
        uv = vec2<f32>(eq.y, eq.z) / a.x;
    } else if a.y >= a.z {
        axis = 1u;
        major = eq.y;
        uv = vec2<f32>(eq.z, eq.x) / a.y;
    }
    let sign = select(-1.0, 1.0, major >= 0.0);
    let face = axis * 2u + select(0u, 1u, major >= 0.0);
    let cell = floor((uv * 0.5 + 0.5) * STAR_CELLS);
    let sigma = max(pixel * 0.6, 1e-6);
    var radiance = vec3<f32>(0.0);
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let c = cell + vec2<f32>(f32(dx), f32(dy));
            if any(c < vec2<f32>(0.0)) || any(c >= vec2<f32>(STAR_CELLS)) {
                continue;
            }
            let key = vec3<u32>(u32(c.x), u32(c.y), face * 7919u + 17u);
            let h = hash3(key);
            // Stars sit away from cell edges, so cutting the search at cube
            // face edges loses nothing visible.
            let star_uv = (c + 0.25 + 0.5 * h.xy) / STAR_CELLS * 2.0 - 1.0;
            let star = cube_direction(axis, sign, star_uv);
            let rank = max(h.z, 1e-7) * STAR_CELL_COUNT;
            let magnitude = (log2(rank) / LOG2_10 - 0.68) / 0.48;
            let lux = MAG0_LUX * exp2(-0.4 * magnitude * LOG2_10);
            let d = length(cross(eq, star));
            let weight = exp(-d * d / (2.0 * sigma * sigma)) / (2.0 * PI * sigma * sigma);
            let colour = hash3(key + vec3<u32>(0u, 0u, 104729u)).x;
            radiance += star_color(-0.25 + 1.9 * pow(colour, 1.4)) * lux * weight;
        }
    }
    return radiance;
}

// Equirectangular star map coordinates: centred on RA 0h, RA increasing to
// the left, north up.
fn star_map_uv(eq: vec3<f32>) -> vec2<f32> {
    let right_ascension = atan2(eq.y, eq.x);
    let declination = asin(clamp(eq.z, -1.0, 1.0));
    return vec2<f32>(0.5 - right_ascension / (2.0 * PI), 0.5 - declination / PI);
}

// ----------------------------------------------------------------- moon --

struct MoonSample {
    uv: vec2<f32>,
    // Surface normal of the lunar sphere at this pixel.
    normal: vec3<f32>,
    coverage: f32,
}

// Lunar surface point under the pixel. Selenographic longitude 0 faces the
// observer; east (+90°) is `cross(north, towards observer)`. The albedo map is
// equirectangular with longitude 0 at its centre and north up.
fn moon_sample(dir: vec3<f32>, pixel: f32) -> MoonSample {
    let to_moon = sky.moon_direction;
    let cos_angle = dot(dir, to_moon);
    let angle = acos(clamp(cos_angle, -1.0, 1.0));
    let radius = sky.moon_angular_radius;
    let r = min(angle / radius, 0.9999);
    let tangent = dir - to_moon * cos_angle;
    let tangent_length = length(tangent);
    var offset = vec3<f32>(0.0);
    if tangent_length > 1e-9 {
        offset = tangent / tangent_length * r;
    }
    let normal = offset - to_moon * sqrt(1.0 - r * r);
    let x_axis = -to_moon;
    let z_axis = sky.moon_north;
    let y_axis = cross(z_axis, x_axis);
    let longitude = atan2(dot(normal, y_axis), dot(normal, x_axis));
    let latitude = asin(clamp(dot(normal, z_axis), -1.0, 1.0));
    var out: MoonSample;
    out.uv = vec2<f32>(0.5 + longitude / (2.0 * PI), 0.5 - latitude / PI);
    out.normal = normal;
    out.coverage = disc_coverage(angle, radius, pixel);
    return out;
}

// Applies the LOLA relief: the map stores the surface normal in the local
// east/north/up frame of the lunar sphere.
fn relief_normal(sphere_normal: vec3<f32>, encoded: vec2<f32>) -> vec3<f32> {
    let tangent = encoded * 2.0 - 1.0;
    let up = sqrt(max(1.0 - dot(tangent, tangent), 0.0));
    var east = cross(sky.moon_north, sphere_normal);
    let east_length = length(east);
    if east_length < 1e-5 {
        return sphere_normal;
    }
    east = east / east_length;
    let north = cross(sphere_normal, east);
    return normalize(east * tangent.x + north * tangent.y + sphere_normal * up);
}

fn moon_radiance(
    sample: MoonSample,
    albedo: vec3<f32>,
    encoded_normal: vec2<f32>,
    dir: vec3<f32>,
) -> vec3<f32> {
    // Lommel-Seeliger: the lunar regolith has almost no limb darkening, so
    // a full moon looks flat and the terminator stays sharp. The relief
    // normal makes slopes catch or lose the light near the terminator, and
    // lets peaks just past it stay lit.
    let normal = relief_normal(sample.normal, encoded_normal);
    let mu0 = dot(normal, sky.sun_direction);
    let mu = max(dot(normal, -dir), 1e-4);
    let sphere_mu0 = dot(sample.normal, sky.sun_direction);
    var sunlit = 0.0;
    if mu0 > 0.0 && sphere_mu0 > -0.05 {
        sunlit = mu0 / (mu0 + mu);
    }
    // Earthshine arrives from the observer's direction (Lambertian).
    return albedo * (sky.moon_radiance_scale * sunlit + sky.earthshine * mu);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.direction);
    // Angular size of one pixel.
    let pixel = length(fwidth(dir));
    // The ground hides everything below the horizon.
    let above = clamp(dir.y / max(pixel, 1e-7) + 0.5, 0.0, 1.0);

    // Sampled unconditionally so implicit derivatives stay in uniform
    // control flow.
    let moon = moon_sample(dir, pixel);
    let albedo = textureSample(moon_albedo, moon_sampler, moon.uv).rgb;
    let encoded_normal = textureSample(moon_normal_map, moon_normal_sampler, moon.uv).rg;

    // Stars, in the equatorial frame (turning with sidereal time). The map
    // uses explicit gradients with the RA wrap removed, so there is no mip
    // seam where RA jumps from 12h to -12h.
    let eq = normalize(sky.equatorial_from_world * dir);
    let star_uv = star_map_uv(eq);
    var star_ddx = dpdx(star_uv);
    var star_ddy = dpdy(star_uv);
    star_ddx.x -= round(star_ddx.x);
    star_ddy.x -= round(star_ddy.x);
    let star_map = textureSampleGrad(stars, stars_sampler, star_uv, star_ddx, star_ddy).rgb;
    var star_light: vec3<f32>;
    if (sky.flags & FLAG_STAR_TEXTURE) != 0u {
        star_light = star_map * sky.star_map_scale;
    } else {
        star_light = procedural_stars(eq, pixel);
    }

    var radiance = sun_radiance(dir, pixel) + star_light * sky.star_brightness;
    // The moon covers the sun and stars.
    radiance = mix(radiance, moon_radiance(moon, albedo, encoded_normal, dir), moon.coverage);

    let color = min(radiance * above * view.exposure, vec3<f32>(MAX_OUTPUT));
    return vec4<f32>(color, 1.0);
}
