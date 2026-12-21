/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Bindings every pass that evaluates the cloud medium shares (group 1,
// bindings 0 to 4). Each pass declares its own bindings from 5 on.

import super::types::CloudFrame;

@group(1) @binding(0) var<uniform> clouds: CloudFrame;
@group(1) @binding(1) var shape_noise: texture_3d<f32>;
@group(1) @binding(2) var detail_noise: texture_3d<f32>;
@group(1) @binding(3) var noise_sampler: sampler;
@group(1) @binding(4) var weather_map: texture_2d<f32>;
