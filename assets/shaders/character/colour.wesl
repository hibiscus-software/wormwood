/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Character colour parameters on Bevy's standard material
// (`src/character/materials/colour.rs`). Everything but the base colour is
// the standard material's own; this is Bevy's `pbr.wesl` fragment with one
// step added before the lighting.
//
// - Skin tint: a linear factor on the body's skin that brings a shared body
//   to a head's skin tone. The mask (R) keeps it off palms, soles and nails.
// - Iris: the colour map's iris is grey; its colour runs from `iris_inner`
//   at the pupil's edge to `iris_outer` at the rim, and stops just outside
//   the rim over the same width the converter took the colour out
//   (`grey_iris` in `tools/metahuman/blender/convert.py`).

import bevy_pbr::render::pbr_functions::alpha_discard;
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::decal::clustered::apply_decals;
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing};
import bevy_pbr::render::pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT;

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct ColourParams {
    // rgb: the skin tint. w: 1 where the material takes it.
    tint: vec4<f32>,
    // rgb: iris colour at the pupil's edge. w: 1 where the material is an eye.
    iris_inner: vec4<f32>,
    // rgb: iris colour at the rim.
    iris_outer: vec4<f32>,
    // x: the pupil's radius, y: the iris's, from the middle of the colour
    // map, in texture units.
    iris: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> colour: ColourParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var tint_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var tint_mask_sampler: sampler;

// The share of the iris's width over which its colour fades out past the
// rim (the converter's).
const IRIS_FEATHER: f32 = 0.06;

fn coloured(base: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    var out = base;
    if colour.tint.w > 0.5 {
        let kept = textureSample(tint_mask, tint_mask_sampler, uv).r;
        out *= mix(colour.tint.rgb, vec3(1.0), kept);
    }
    if colour.iris_inner.w > 0.5 {
        let radius = distance(uv, vec2(0.5));
        let across = smoothstep(colour.iris.x, colour.iris.y, radius);
        let iris = mix(colour.iris_inner.rgb, colour.iris_outer.rgb, across);
        let rim = colour.iris.y * (1.0 + IRIS_FEATHER);
        let share = clamp((rim - radius) / (colour.iris.y * IRIS_FEATHER), 0.0, 1.0);
        out *= mix(vec3(1.0), iris, share);
    }
    return out;
}

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var in = vertex_output;

@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

    var pbr_input = pbr_input_from_standard_material(in, is_front);

@if(VERTEX_UVS_A) {
    let base = pbr_input.material.base_color;
    pbr_input.material.base_color = vec4(coloured(base.rgb, in.uv), base.a);
}

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    apply_decals(&pbr_input);

    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
