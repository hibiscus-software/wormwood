/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The height fog's medium, shared by its passes (`sky::fog::render`): two
// exponential layers (mist and haze) over a base height, their exact optical
// depth along a straight path, the view ray of a pixel and the segment
// boundaries the passes march. Every fog pass binds the medium at group 1,
// binding 0.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_ndc_to_world;

// Field order matches `sky::fog::render::HeightFog`.
struct HeightFog {
    mist: vec4<f32>,
    haze: vec4<f32>,
    base_height: f32,
    albedo: f32,
    anisotropy: f32,
    ground_albedo: f32,
    ambient_floor: f32,
    shadow_distance: f32,
    near_steps: u32,
    far_steps: u32,
    ambient_steps: u32,
    direct_weight: f32,
    aerial_max_distance: f32,
    aerial_slices: f32,
}

// Field order matches `sky::fog::render::FogView`: the main camera's
// unjittered matrices now and last frame.
struct FogView {
    world_from_clip: mat4x4<f32>,
    previous_clip_from_world: mat4x4<f32>,
    target_size: vec2<f32>,
    history_valid: u32,
}

@group(1) @binding(0) var<uniform> fog: HeightFog;

const PI: f32 = 3.14159265358979;
const FRAC_1_4PI: f32 = 0.0795774715459477;
// Sky rays stop here (the layers are negligible far above the ground).
const MAX_DISTANCE: f32 = 20000.0;
// Rays below the horizon that hit nothing end on a ground plane this far
// below the base height (beyond the terrain, the atmosphere draws ground).
const FLOOR_BELOW_BASE: f32 = 20.0;
// Sky light reaching into the mist is attenuated by this fraction of the
// vertical optical depth above (diffusion keeps most of it).
const AMBIENT_EXTINCTION: f32 = 0.5;

// Extinction (1/m) of one layer at height y.
fn layer_density(layer: vec4<f32>, y: f32) -> f32 {
    return layer.x * exp(-(y - fog.base_height) / layer.y);
}

// Optical depth of one layer along a straight path of length t from height
// ya to height yb. Exact: the density is exponential in height, and height
// is linear along the path. Heights stay above the floor plane, so the
// exponentials cannot overflow.
fn layer_depth(layer: vec4<f32>, ya: f32, yb: f32, t: f32) -> f32 {
    let x = (yb - ya) / layer.y;
    let ea = exp(-(ya - fog.base_height) / layer.y);
    if (abs(x) < 1e-2) {
        // (1 - e^-x) / x, without the cancellation.
        return layer.x * ea * t * (1.0 - x * (0.5 - x / 6.0));
    }
    let eb = exp(-(yb - fog.base_height) / layer.y);
    return layer.x * t * (ea - eb) / x;
}

fn optical_depth(ya: f32, yb: f32, t: f32) -> f32 {
    return layer_depth(fog.mist, ya, yb, t) + layer_depth(fog.haze, ya, yb, t);
}

// Vertical optical depth from height y to the top of the layers.
fn column_above(y: f32) -> f32 {
    return layer_density(fog.mist, y) * fog.mist.y + layer_density(fog.haze, y) * fog.haze.y;
}

fn henyey_greenstein(cos_theta: f32, g: f32) -> f32 {
    let denom = 1.0 + g * g - 2.0 * g * cos_theta;
    return FRAC_1_4PI * (1.0 - g * g) / (denom * sqrt(denom));
}

// The view ray through a pixel (NDC) with the scene's depth there: its
// direction and length (the scene, or for sky pixels 20 km or the floor
// plane), and the eye's height kept above the floor plane.
struct FogRay {
    direction: vec3<f32>,
    length: f32,
    eye_y: f32,
}

fn fog_ray(ndc: vec2<f32>, depth: f32) -> FogRay {
    let eye = view.world_position;
    var ray: FogRay;
    if (depth > 0.0) {
        let end = position_ndc_to_world(vec3(ndc, depth));
        ray.length = length(end - eye);
        ray.direction = (end - eye) / max(ray.length, 1e-4);
    } else {
        // Sky: reverse-Z puts the near plane at 1.
        ray.direction = normalize(position_ndc_to_world(vec3(ndc, 1.0)) - eye);
        ray.length = MAX_DISTANCE;
        let floor_height = fog.base_height - FLOOR_BELOW_BASE;
        if (ray.direction.y < 0.0) {
            ray.length = min(ray.length, max(eye.y - floor_height, 0.0) / -ray.direction.y);
        }
    }
    ray.eye_y = max(eye.y, fog.base_height - FLOOR_BELOW_BASE);
    return ray;
}

// End of segment `step` (1-based) of `near + far` segments over a ray of
// length `length`: quadratic inside `near_end` (dense near the eye),
// geometric beyond.
fn segment_end(step: u32, near: u32, far: u32, near_end: f32, length: f32) -> f32 {
    if (step <= near) {
        let x = f32(step) / f32(near);
        return near_end * x * x;
    }
    let x = f32(step - near) / f32(far);
    return near_end * pow(length / max(near_end, 1e-3), x);
}
