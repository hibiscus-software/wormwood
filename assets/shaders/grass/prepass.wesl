/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Grass, prepass and shadow pass: the same blade as the main pass (depth),
// plus the blade as it was last frame for TAA motion vectors. Bevy's
// default prepass fragment shader turns the two positions into the motion
// vector.

import bevy_pbr::prepass::io::VertexOutput;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::blade::blade_vertex;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) slot: vec3<f32>,
    @location(1) along: vec2<f32>,
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let v = blade_vertex(in.slot, in.along, in.instance_index, false);
    var out: VertexOutput;
    out.world_position = vec4<f32>(v.position, 1.0);
    out.position = position_world_to_clip(v.position);

    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }

    @if(VERTEX_UVS_A)
    out.uv = in.along;

    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = v.normal;

    @if(MOTION_VECTOR_PREPASS) {
        let before = blade_vertex(in.slot, in.along, in.instance_index, true);
        out.previous_world_position = vec4<f32>(before.position, 1.0);
    }

    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;

    return out;
}
