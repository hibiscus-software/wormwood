/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The sky under the clouds (`sky::ambient`): the environment map's source,
// written from the atmosphere's clear-sky cubemap. Above the horizon each
// direction sees the clear sky through the gaps and the cloud base where
// there is cloud: (1 - c) clear + c base, with c the cover seen at that
// elevation (gaps close towards the horizon). Below the horizon the clear
// sky's haze is dimmed by the cloudy global fraction. The base radiance and
// its level (Kasten & Czeplak) come from the constants row.

import bevy_pbr::render::utils::sample_cube_dir;
import super::ambient_types::{TEXEL_CLOUD_BASE, TEXEL_COVER, seen_cover};

@group(0) @binding(0) var clear_sky: texture_2d_array<f32>;
@group(0) @binding(1) var sky_constants: texture_2d<f32>;
@group(0) @binding(2) var output: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(output);
    if (id.x >= size.x || id.y >= size.y || id.z >= 6u) {
        return;
    }
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size);
    var direction = sample_cube_dir(uv, id.z);
    // Cubemaps are left-handed; the atmosphere flips z the same way.
    direction.z = -direction.z;
    let clear = textureLoad(clear_sky, id.xy, id.z, 0).rgb;
    let cover = textureLoad(sky_constants, vec2(TEXEL_COVER, 0u), 0);
    var radiance: vec3<f32>;
    if (direction.y > 0.0) {
        let base = textureLoad(sky_constants, vec2(TEXEL_CLOUD_BASE, 0u), 0).rgb;
        let c = seen_cover(cover.x, direction.y);
        radiance = mix(clear, base, c);
    } else {
        radiance = clear * cover.y;
    }
    textureStore(output, id.xy, id.z, vec4(radiance, 1.0));
}
