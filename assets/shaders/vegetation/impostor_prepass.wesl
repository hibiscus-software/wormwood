/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Plant impostors, prepass and shadow pass: the same card as the main
// pass, cut to the same outline. In a shadow pass the card faces the
// light.

import bevy_pbr::prepass::io::FragmentOutput;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::pbr_prepass_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::fade::range_fade;
import super::impostor::{impostor, plant_of, card, card_opacity, shed, Vertex};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) views: vec3<f32>,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(3) unclipped_depth: f32,
    @if(MOTION_VECTOR_PREPASS)
    @location(5) previous_world_position: vec4<f32>,
    @if(VISIBILITY_RANGE_DITHER)
    @location(4) @interpolate(flat) visibility_range_dither: i32,
    // The plant's layer in the far wood; 0 on a single card.
    @location(6) @interpolate(flat) layer: u32,
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let c = card(plant_of(in));
    var out: VertexOutput;
    out.world_position = vec4<f32>(c.world, 1.0);
    out.position = position_world_to_clip(c.world);
    out.uv = in.uv;
    out.views = c.views;
    out.layer = c.layer;

    @if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = vec4<f32>(c.previous, 1.0);

    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }

    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        in.instance_index, c.origin);

    return out;
}

fn cut(in: VertexOutput) {
    let opacity = card_opacity(in.uv, in.views, in.layer);
    @if(VISIBILITY_RANGE_DITHER)
    range_fade(in.position, in.visibility_range_dither);
    if opacity < impostor.extent.w || shed(in.uv, in.views, in.layer) {
        discard;
    }
}

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    cut(in);

    var out: FragmentOutput;

    // The card's own face: it stands in for the plant only from far off.
@if(NORMAL_PREPASS) {
    let towards = normalize(view.world_position - in.world_position.xyz);
    out.normal = vec4(towards * 0.5 + vec3(0.5), 1.0);
}

@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;

@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = pbr_prepass_functions::calculate_motion_vector(in.world_position, in.previous_world_position);

    return out;
}
@else
@fragment
fn fragment(in: VertexOutput) {
    cut(in);
}
