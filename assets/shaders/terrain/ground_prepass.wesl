/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Ground, prepass: Bevy's default prepass fragment, and one thing more.
//
// Temporal anti-aliasing trusts the history of a pixel that has not moved
// and blends in only a sliver of each new frame, which is right for the
// ground and wrong for the water standing on it: the rings of the rain
// and the ripples of the wind move on a surface that does not, and would
// be averaged away within a second. Water that is being disturbed
// therefore reports a motion vector of a fiftieth of a pixel, too small
// to shift anything and enough to keep its history short.

import bevy_pbr::prepass::bindings as prepass_bindings;
import bevy_pbr::prepass::io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::mesh_view_bindings::view;
import super::ground::{ground, puddle_map, ground_map_sampler, PUDDLE_RELIEF};

// The token motion of disturbed water, pixels.
const WATER_MOTION: f32 = 0.02;

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;

@if(NORMAL_PREPASS)
    out.normal = vec4(in.world_normal * 0.5 + vec3(0.5), 1.0);

@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;

@if(MOTION_VECTOR_PREPASS) {
    let clip_position_t = view.unjittered_clip_from_world * in.world_position;
    let clip_position = clip_position_t.xy / clip_position_t.w;
    let previous_clip_position_t = prepass_bindings::previous_view_uniforms.unjittered_clip_from_world * in.previous_world_position;
    let previous_clip_position = previous_clip_position_t.xy / previous_clip_position_t.w;
    out.motion_vector = (clip_position - previous_clip_position) * vec2(0.5, -0.5);

    let level = ground.water.z;
    let disturbed = ground.water.w > 0.0 || ground.wind.z > 1.0;
    if level > 0.0 && disturbed {
        let map_uv = (in.world_position.xz - ground.map_origin) * ground.map_inv_size;
        let bed = textureSampleLevel(puddle_map, ground_map_sampler, map_uv, 0.0).r;
        // The highest the relief of the surface lets the water reach.
        if level > bed - 0.5 * PUDDLE_RELIEF {
            out.motion_vector += vec2<f32>(WATER_MOTION) / view.viewport.zw;
        }
    }
}

    return out;
}
