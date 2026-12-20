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

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.direction);
    // Angular size of one pixel.
    let pixel = length(fwidth(dir));
    // The ground hides everything below the horizon.
    let above = clamp(dir.y / max(pixel, 1e-7) + 0.5, 0.0, 1.0);

    var radiance = sun_radiance(dir, pixel);

    let color = min(radiance * above * view.exposure, vec3<f32>(MAX_OUTPUT));
    return vec4<f32>(color, 1.0);
}
