/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The grass palette, shared by the blades and by the ground under them.
//
// Blade colours are drawn around these means (linear albedo), and the ground
// takes on the canopy's mean where the grass fades out with distance, so the
// thinning never shows as a change of colour. Values are measured-range
// albedos: living autumn grass about 0.08 to 0.12, dry straw about 0.2 to
// 0.3.

// Dull olive green of living autumn blades (sRGB about 96, 98, 52).
const LIVING_MEAN: vec3<f32> = vec3<f32>(0.117, 0.122, 0.034);
// Straw and grey-brown of dead blades (sRGB about 150, 132, 96).
const DEAD_MEAN: vec3<f32> = vec3<f32>(0.305, 0.231, 0.117);
// A canopy seen from above is darker than a single blade: blades shade the
// ones below them and the soil between them.
const CANOPY_SHADE: f32 = 0.72;

// Mean albedo of the blades at a place, from the ground map texel (alpha is
// the dead share).
fn blade_mean(dead: f32) -> vec3<f32> {
    return mix(LIVING_MEAN, DEAD_MEAN, clamp(dead, 0.0, 1.0));
}

// The colour the grass canopy reads as from a distance.
fn canopy_albedo(cell: vec4<f32>) -> vec3<f32> {
    return blade_mean(cell.a) * CANOPY_SHADE;
}
