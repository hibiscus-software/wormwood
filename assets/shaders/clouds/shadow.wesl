/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Cloud shadow map of one light, one fragment per texel.
//
// Each texel stands for a line parallel to the light (Bevy projects the map
// along the light's axis). The output is the clouds' transmittance along
// that line through the layer, exp(-tau), from the full density (texels are
// a few metres, so the detail noise shows as ragged edges). The line enters
// the layer where it rises through the base and leaves through the top; the
// far side of the planet's curvature is ignored, and very long grazing
// paths are cut short. Storm cells shade through the layer under their
// towers and, above it, through their anvils (`storm.wesl`). `shadow_blur.wesl` then softens the map to the
// light's penumbra.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import super::bindings::clouds;
import super::medium::{below, density_at, height_at};
import super::storm::storm_shade;

// Field order matches `sky::clouds::shadows::ShadowLight`.
struct ShadowLight {
    origin: vec3<f32>,
    enabled: u32,
    axis_x: vec3<f32>,
    texel: f32,
    axis_y: vec3<f32>,
    steps: u32,
    to_light: vec3<f32>,
    penumbra: f32,
    uv_from_world: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> shadow: ShadowLight;

// Longest stretch of the layer traced along a line, metres.
const MAX_PATH: f32 = 20000.0;
// Smallest footprint the density is read at, metres.
const DETAIL_FOOTPRINT: f32 = 10.0;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    // Inverse of Bevy's lookup, uv = local.xy * (-0.5, 0.5) + 0.5.
    let local = vec2(1.0 - 2.0 * in.uv.x, 2.0 * in.uv.y - 1.0);
    let origin = shadow.origin + shadow.axis_x * local.x + shadow.axis_y * local.y;
    let direction = shadow.to_light;

    let under_top = below(origin, direction, clouds.top);
    let under_base = below(origin, direction, clouds.base);
    if (under_top.x > under_top.y) {
        return vec4(1.0);
    }
    var start = under_top.x;
    if (under_base.x <= under_base.y) {
        start = under_base.y;
    }
    let end = min(under_top.y, start + MAX_PATH);
    if (end <= start) {
        return vec4(1.0);
    }

    let steps = max(shadow.steps, 1u);
    let ds = (end - start) / f32(steps);
    // The noise is read at the texel's size, not the step's: neighbouring
    // texels sample neighbouring points, so the map stays smooth across
    // texels while keeping the edges' detail. From DETAIL_FOOTPRINT up the
    // medium skips its curl and near-octave lookups.
    let footprint = max(shadow.texel, DETAIL_FOOTPRINT);
    var depth = 0.0;
    for (var i = 0u; i < steps; i++) {
        let p = origin + direction * (start + (f32(i) + 0.5) * ds);
        depth += density_at(p, footprint).density;
    }
    // An anvil above the layer dims the light before it gets there.
    let leaves = origin + direction * end;
    let anvils = storm_shade(leaves, height_at(leaves), direction);
    let transmittance = exp(-depth * clouds.extinction * ds - anvils);
    return vec4(transmittance, 0.0, 0.0, 1.0);
}
