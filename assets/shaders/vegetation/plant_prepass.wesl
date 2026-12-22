/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Plants, prepass and shadows: the same vertices as the main pass, moved by
// the same wind (and by last frame's, for the motion vectors), with the
// leaves cut to the same outline.

import bevy_pbr::prepass::io::FragmentOutput;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::pbr_prepass_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::plant::{plant, pack_map, plant_sampler, leaf_opacity, Vertex, place, NOWHERE};
import super::fade::range_fade;
import super::wind::plant_motion;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(3) previous_world_position: vec4<f32>,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(4) unclipped_depth: f32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(5) @interpolate(flat) visibility_range_dither: i32,
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let p = place(in);
    let world = p.rest + plant_motion(p.wind, false);
    var out: VertexOutput;
    out.world_position = vec4<f32>(world, 1.0);
    out.position = position_world_to_clip(world);
    out.world_normal = p.wind.normal;
    out.uv = in.uv;

    @if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = vec4<f32>(p.rest + plant_motion(p.wind, true), 1.0);

    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }

    if p.shed {
        out.position = NOWHERE;
    }

    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        in.instance_index, p.origin);

    return out;
}

@if(MAY_DISCARD)
fn cut(in: VertexOutput) {
    let opacity = textureSample(pack_map, plant_sampler, in.uv).b;
    if leaf_opacity(opacity, in.uv) < plant.surface.w {
        discard;
    }
}

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(MAY_DISCARD)
    cut(in);
@if(VISIBILITY_RANGE_DITHER)
    range_fade(in.position, in.visibility_range_dither);

    var out: FragmentOutput;

@if(NORMAL_PREPASS) {
    var normal = normalize(in.world_normal);
    if plant.surface.x > 0.5 && !is_front {
        normal = -normal;
    }
    out.normal = vec4(normal * 0.5 + vec3(0.5), 1.0);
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
@if(MAY_DISCARD)
    cut(in);
@if(VISIBILITY_RANGE_DITHER)
    range_fade(in.position, in.visibility_range_dither);
}
