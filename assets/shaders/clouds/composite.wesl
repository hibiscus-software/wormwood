/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Cloud composite: the traced clouds over the scene. The blend state
// computes scene * transmittance + light.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import super::types::{CloudFrame, CloudView};

@group(1) @binding(0) var<uniform> clouds: CloudFrame;
@group(1) @binding(1) var<uniform> cloud_view: CloudView;
@group(1) @binding(2) var cloud_light: texture_2d<f32>;
@group(1) @binding(3) var cloud_depth: texture_2d<f32>;
@group(1) @binding(4) var linear_sampler: sampler;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return textureSampleLevel(cloud_light, linear_sampler, in.uv, 0.0);
}
