/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Celestial background, drawn at infinity (depth 0) so the atmosphere pass
// treats it as sky: it outputs inscatter + this * transmittance. Values are
// radiance in cd/m^2 times the view exposure, like every other lit surface.

import bevy_pbr::render::mesh_view_bindings::view;
import super::celestial_types::SkyParams;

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

    var radiance = sun_radiance(dir, pixel);
    // The moon covers the sun during an eclipse.
    radiance = mix(radiance, moon_radiance(moon, albedo, encoded_normal, dir), moon.coverage);

    let color = min(radiance * above * view.exposure, vec3<f32>(MAX_OUTPUT));
    return vec4<f32>(color, 1.0);
}
