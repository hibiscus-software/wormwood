/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Tuft material bindings (`world::grass::tufts::material`), shared by the
// main pass and the prepass / shadow pass. The per-frame buffer is the
// blades' (`bindings.wesl`).

import super::bindings::GrassFrame;

struct TuftParams {
    origin: vec2<f32>,
    ground_texels_per_metre: f32,
    ground_side: u32,
    heightfield_side: u32,
    heightfield_spacing: f32,
    field_side: u32,
    seed: u32,
    // Slots to a patch: tall, flowers, leafy.
    slots: vec4<u32>,
    // How far each class is drawn, metres.
    range: vec4<f32>,
    // Bloom of the yellow, the white and blue and the poppies; w how far
    // the year's grass has dried.
    season: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: TuftParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> frame: GrassFrame;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var heightfield: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var ground_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var field: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var gusts: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var gust_sampler: sampler;
// The pieces (`world::grass::tufts::pieces`): two vec4 to a piece, then
// three to a vertex.
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var<storage, read> pieces: array<vec4<f32>>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var sheet_colour: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var sheet_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var sheet_normal: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(11) var sheet_pack: texture_2d_array<f32>;
