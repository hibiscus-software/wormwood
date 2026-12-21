/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Plants, prepass and shadows: Bevy's default prepass fragment, with the
// leaves cut to the same outline as in the main pass.

import bevy_pbr::prepass::io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::pbr_prepass_functions;
import super::plant::{plant, pack_map, plant_sampler, leaf_opacity};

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
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);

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
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
}
