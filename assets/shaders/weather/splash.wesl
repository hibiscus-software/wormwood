/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Rain splashes: where a drop lands it throws up a small crown of water
// that stands for a tenth of a second or two.
//
// Like the streaks (`rain.wesl`) a splash has no state. Each instance
// lives over and over, a new place every life: its place is a hash of the
// instance and the life's number, wrapped into a square around the eye, on
// the terrain or on whatever the cover depth shows above it (a roof, a
// crate). It is an upright quad turned to the eye that widens and rises,
// then falls back and fades; the crown is drawn in the fragment shader.
// It is lit like the drops.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::super::grass::hash::{pcg3d, unit};
import super::rain_frame::{rain, cover_height, ground_height};
import super::rain_light::drop_radiance;

// Edge of the square of splashes around the eye, metres.
const SPLASH_BOX: f32 = 14.0;
// How long a splash stands, seconds (shortest and longest).
const LIFE: vec2<f32> = vec2<f32>(0.12, 0.22);
// Radius and height of the crown at its largest, in drop diameters.
const CROWN_RADIUS: f32 = 14.0;
const CROWN_HEIGHT: f32 = 24.0;
// Opacity of a splash against that of a streak.
const SPLASH_OPACITY: f32 = 3.0;
// A splash narrower than this many pixels is not drawn.
const SMALLEST_PIXELS: f32 = 0.35;
// Splashes sit this far above the surface, metres.
const LIFT: f32 = 0.004;

struct SplashOutput {
    @builtin(position) position: vec4<f32>,
    // x: across, -1 to 1. y: up, 0 to 1.
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) alpha: f32,
    @location(2) to_eye: vec3<f32>,
    // How far through its life the splash is, 0 to 1.
    @location(3) @interpolate(flat) age: f32,
}

fn corner(vertex: u32) -> vec2<f32> {
    // Two triangles: (-1,0) (1,0) (1,1) and (-1,0) (1,1) (-1,1).
    let x = select(-1.0, 1.0, vertex == 1u || vertex == 2u || vertex == 4u);
    let y = select(0.0, 1.0, vertex == 2u || vertex == 4u || vertex == 5u);
    return vec2<f32>(x, y);
}

fn hidden() -> SplashOutput {
    var out: SplashOutput;
    // Behind the far plane (reverse-Z): clipped.
    out.position = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    return out;
}

@vertex
fn vertex(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
) -> SplashOutput {
    if (instance >= rain.splash_count) {
        return hidden();
    }
    let eye = view.world_position;
    let h = pcg3d(vec3<u32>(instance, 0x51a5u, 0u));
    let life = mix(LIFE.x, LIFE.y, unit(h.x));
    let lives = rain.wind.time / life + unit(h.y);
    let number = floor(lives);
    let age = lives - number;

    // A new place every life, fixed in the world while it lasts.
    let h2 = pcg3d(vec3<u32>(instance, u32(number) & 0xffffu, 0x9e37u));
    let rel = vec2<f32>(unit(h2.x), unit(h2.y)) - eye.xz / SPLASH_BOX;
    let f = rel - floor(rel);
    let xz = eye.xz + (f - 0.5) * SPLASH_BOX;
    let base = vec3<f32>(xz.x, max(ground_height(xz), cover_height(xz)) + LIFT, xz.y);

    let to_eye = eye - base;
    let distance = length(to_eye);
    let pixel = rain.camera_motion.w * distance;
    let size = rain.drop.x * (0.7 + 0.6 * unit(h2.z));
    // The crown spreads quickly and keeps spreading; it rises, then falls.
    var radius = size * CROWN_RADIUS * (0.35 + 0.65 * sqrt(age));
    var height = size * CROWN_HEIGHT * sqrt(age) * (1.0 - 0.7 * age);
    if (radius < SMALLEST_PIXELS * pixel) {
        return hidden();
    }
    // Never thinner than a pixel; fainter instead.
    var alpha = rain.drop.z * SPLASH_OPACITY;
    alpha *= min(2.0 * radius / pixel, 1.0) * min(height / pixel, 1.0);
    radius = max(radius, 0.5 * pixel);
    height = max(height, pixel);

    let edge = max(abs(f.x - 0.5), abs(f.y - 0.5));
    alpha *= 1.0 - smoothstep(0.42, 0.5, edge);
    alpha *= (1.0 - age) * (1.0 - age);
    alpha *= exp(-rain.drop.w * distance);
    if (alpha <= 0.001) {
        return hidden();
    }

    // Upright, turned to the eye.
    var side = vec3<f32>(to_eye.z, 0.0, -to_eye.x);
    let side_length = length(side);
    if (side_length < 1e-6) {
        side = vec3<f32>(1.0, 0.0, 0.0);
    } else {
        side = side / side_length;
    }
    let c = corner(vertex);
    let position = base + side * (c.x * radius) + vec3<f32>(0.0, c.y * height, 0.0);

    var out: SplashOutput;
    out.position = position_world_to_clip(position);
    out.uv = c;
    out.alpha = alpha;
    out.to_eye = to_eye;
    out.age = age;
    return out;
}

@fragment
fn fragment(in: SplashOutput) -> @location(0) vec4<f32> {
    let x = abs(in.uv.x);
    let y = in.uv.y;
    // The crown: a wall that leans outwards, thinning to its rim, over a
    // low mound of water where the drop went in.
    let lean = 0.3 + 0.55 * y;
    let wall = exp(-pow((x - lean) / 0.17, 2.0)) * smoothstep(0.0, 0.1, y) * (1.0 - y * y);
    let mound = exp(-(x * x / 0.1 + y * y / 0.04)) * (1.0 - in.age);
    let alpha = in.alpha * saturate(0.85 * wall + mound);
    // Premultiplied: the blend is splash + scene * (1 - alpha).
    return vec4<f32>(drop_radiance(in.to_eye) * view.exposure * alpha, alpha);
}
