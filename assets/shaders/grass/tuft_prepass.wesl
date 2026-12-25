/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Meadow tufts, prepass and shadow pass: the same vertex as the main pass
// (depth), the vertex as it was last frame (motion vectors), and the same
// cut: the sheets' alpha and the fade's dither.

import bevy_pbr::prepass::bindings as prepass_bindings;
import bevy_pbr::prepass::io::FragmentOutput;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::tuft_bindings::{sheet_colour, sheet_sampler};
import super::tuft_recipe::{tuft_vertex, faded};

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) slot: vec3<f32>,
    @location(1) corner: vec2<f32>,
}

struct TuftPrepass {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: u32,
    @location(2) @interpolate(flat) fade: f32,
    @location(3) world_normal: vec3<f32>,
    @location(4) world_position: vec4<f32>,
    @location(5) previous_world_position: vec4<f32>,
    @location(6) unclipped_depth: f32,
}

@vertex
fn vertex(in: Vertex) -> TuftPrepass {
    var with_previous = false;
    @if(MOTION_VECTOR_PREPASS)
    with_previous = true;
    let v = tuft_vertex(in.slot, in.corner, in.instance_index, with_previous);
    var out: TuftPrepass;
    out.world_position = vec4<f32>(v.position, 1.0);
    out.previous_world_position = vec4<f32>(v.previous_position, 1.0);
    out.position = position_world_to_clip(v.position);
    out.unclipped_depth = out.position.z;

    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.position.z = min(out.position.z, 1.0);

    out.uv = v.uv;
    out.layer = v.layer;
    out.fade = v.fade;
    out.world_normal = v.normal;
    return out;
}

const ALPHA_CUTOFF: f32 = 0.4;

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: TuftPrepass) -> FragmentOutput {
    let alpha = textureSample(sheet_colour, sheet_sampler, in.uv, in.layer).a;
    if alpha < ALPHA_CUTOFF || faded(in.position.xy, in.fade) {
        discard;
    }
    var out: FragmentOutput;

    @if(NORMAL_PREPASS)
    out.normal = vec4(normalize(in.world_normal) * 0.5 + vec3(0.5), 1.0);

    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;

    @if(MOTION_VECTOR_PREPASS) {
        let clip_position_t = view.unjittered_clip_from_world * in.world_position;
        let clip_position = clip_position_t.xy / clip_position_t.w;
        let previous_clip_position_t = prepass_bindings::previous_view_uniforms.unjittered_clip_from_world * in.previous_world_position;
        let previous_clip_position = previous_clip_position_t.xy / previous_clip_position_t.w;
        out.motion_vector = (clip_position - previous_clip_position) * vec2(0.5, -0.5);
    }

    return out;
}

@if(!PREPASS_FRAGMENT)
@fragment
fn fragment(in: TuftPrepass) {
    let alpha = textureSample(sheet_colour, sheet_sampler, in.uv, in.layer).a;
    if alpha < ALPHA_CUTOFF || faded(in.position.xy, in.fade) {
        discard;
    }
}
