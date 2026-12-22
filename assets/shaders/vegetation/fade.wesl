/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The hand-over between a plant's levels of detail. Bevy fades a level in
// or out by cutting pixels away in a fixed 4 x 4 pattern
// (`pbr_functions::visibility_range_dither`), which shows as a dot screen
// on every plant in the band. Here the same pattern starts at a different
// pixel each frame (`world::vegetation::wind` picks where), so over 16
// frames every pixel takes every place in it and temporal anti-aliasing
// adds them up to a smooth blend. With anti-aliasing off the shift stays
// at zero and this is Bevy's fade.

import bevy_pbr::render::mesh_view_bindings::view;

import super::wind::fade_shift;

// As Bevy's `DITHER_THRESHOLD_MAP`.
const THRESHOLDS: vec4<u32> = vec4(
    0x0a020800,
    0x060e040c,
    0x09010b03,
    0x050d070f
);

// Cuts the fragment away if its level of detail is faded out here.
// `dither` is `mesh_functions::get_visibility_range_dither_level`.
fn range_fade(frag_coord: vec4<f32>, dither: i32) {
    if dither == 0 {
        return;
    }
    if dither <= -16 || dither >= 16 {
        discard;
    }
    var pixel = vec2<u32>(floor(frag_coord.xy));
    // A shadow map is not anti-aliased over time: its pattern stays put.
    if view.clip_from_view[3][3] != 1.0 {
        pixel += fade_shift();
    }
    let coords = pixel % 4u;
    let threshold = i32((THRESHOLDS[coords.y] >> (coords.x * 8u)) & 0xffu);
    if (dither >= 0 && dither + threshold >= 16) || (dither < 0 && 1 + dither + threshold <= 0) {
        discard;
    }
}
