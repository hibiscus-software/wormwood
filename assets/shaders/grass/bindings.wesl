/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Grass material bindings (`world::grass::render::material`), shared by the
// main pass and the prepass / shadow pass.

import super::super::wind::field::WindField;

struct GrassParams {
    patch_origin: vec2<f32>,
    map_origin: vec2<f32>,
    map_inv_size: f32,
    heightfield_side: u32,
    heightfield_spacing: f32,
    slots: u32,
    seed: u32,
    near: f32,
    far: f32,
}

// Rewritten every frame. `camera.xyz` is the main camera's position, used
// for thinning in every pass so the blades that cast shadows are the
// blades that are drawn; `camera.w` is the angle one of its pixels spans.
// `body` is the player's feet (xyz) and push radius (w), now and last
// frame; a radius of zero pushes nothing. `water` is the water on the
// surfaces (`world::terrain::SurfaceWater`): x the soak of the ground, y
// the film on the blades, both 0 to 1.
struct GrassFrame {
    camera: vec4<f32>,
    wind: WindField,
    body: vec4<f32>,
    previous_body: vec4<f32>,
    water: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: GrassParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> frame: GrassFrame;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var heightfield: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var ground_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var ground_map_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var gusts: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var gust_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var blade_albedo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var blade_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var blade_dry: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var blade_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(11) var blade_pack: texture_2d<f32>;
