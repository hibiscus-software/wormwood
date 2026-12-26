/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The far terrain's rings in the prepass: the same vertices as `far.wesl`
// stands them, and the same places left out, so the depth, the normals
// and the motion vectors are the far land's. The land does not move: a
// vertex was last frame where it is now.

import bevy_pbr::prepass::io::FragmentOutput;
import bevy_pbr::render::forward_io::Vertex;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::pbr_prepass_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::far::{ring_vertex, left_out};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) @interpolate(flat) level: u32,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(3) unclipped_depth: f32,
    @if(MOTION_VECTOR_PREPASS)
    @location(5) previous_world_position: vec4<f32>,
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let ring = ring_vertex(in);
    var out: VertexOutput;
    out.world_position = ring.world;
    out.position = position_world_to_clip(ring.world.xyz);
    out.level = ring.level;

    @if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = ring.world;

    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }
    return out;
}

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    if left_out(in.level, in.world_position.xz) {
        discard;
    }
    var out: FragmentOutput;

@if(NORMAL_PREPASS)
    out.normal = vec4(0.5, 1.0, 0.5, 1.0);

@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;

@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = pbr_prepass_functions::calculate_motion_vector(in.world_position, in.previous_world_position);

    return out;
}
@else
@fragment
fn fragment(in: VertexOutput) {
    if left_out(in.level, in.world_position.xz) {
        discard;
    }
}
