/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Prepass vertex stage for the celestial background. Depth is written at
// infinity (0 in reverse Z). Positions are passed as directions (w = 0) so
// the stock prepass fragment shader produces rotation-only motion vectors,
// which is what TAA needs for something infinitely far away.

import bevy_pbr::prepass::io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::view;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
}

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    out.position = view.clip_from_world * vec4<f32>(vertex.position, 0.0);
    out.position.z = 0.0;
    out.world_position = vec4<f32>(vertex.position, 0.0);
@if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = vec4<f32>(vertex.position, 0.0);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = -normalize(vertex.position);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex.instance_index;
    return out;
}
