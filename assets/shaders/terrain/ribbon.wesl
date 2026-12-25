/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Road ribbons (`world::terrain::ribbons`): what runs along a road, blended
// over the ground under it.
//
// - Asphalt: the bands the wheels have polished dark and smooth in each
//   lane, the oil dripped between them, and cracks.
// - A track: its two ruts, darker and damper in their floors, with the
//   paler earth they threw up beside them, and shaded as the hollows
//   they are.
//
// UV: x metres from the centre line, y metres along the road. A ribbon
// fades out at its edges, at its ends in the distance, and is nothing but
// its marks: where there is no mark it is clear.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;

struct RibbonParams {
    // x: the kind (0 main road, 1 street, 2 track). y: half the ribbon's
    // width, metres. z: the distance at which it has faded out, metres.
    shape: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> ribbon: RibbonParams;

// The wheels of a lane run this far either side of its middle, metres.
const WHEEL_TRACK: f32 = 0.78;
// The ruts of a track lie this far from its centre line, metres
// (`world::map::roads::WHEEL_OFFSET`).
const RUT_OFFSET: f32 = 0.725;
// Depth of a rut and height of the earth beside it, metres.
const RUT_DEPTH: f32 = 0.05;
const BERM_HEIGHT: f32 = 0.02;

fn hash2(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<u32>(bitcast<u32>(i32(floor(p.x))), bitcast<u32>(i32(floor(p.y))));
    var h = q.x * 1664525u + q.y * 1013904223u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    let a = h ^ (h >> 16u);
    let b = (a * 747796405u + 2891336453u);
    return vec2<f32>(f32(a & 0xffffu), f32(b >> 16u)) / 65536.0;
}

// Smooth value noise in [0, 1].
fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i).x;
    let b = hash2(i + vec2(1.0, 0.0)).x;
    let c = hash2(i + vec2(0.0, 1.0)).x;
    let d = hash2(i + vec2(1.0, 1.0)).x;
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// The height of a track's surface across its ruts, metres, at `across`
// metres from the centre line.
fn rut_profile(across: f32) -> f32 {
    let d = abs(abs(across) - RUT_OFFSET);
    let floor_ = 1.0 - smoothstep(0.08, 0.3, d);
    let berm = smoothstep(0.22, 0.36, d) * (1.0 - smoothstep(0.36, 0.55, d));
    return BERM_HEIGHT * berm - RUT_DEPTH * floor_;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let world = in.world_position.xyz;
    let across = in.uv.x;
    let along = in.uv.y;
    let kind = ribbon.shape.x;
    let half = ribbon.shape.y;
    let distance = length(view.world_position - world);
    var N = normalize(in.world_normal);

    // Gone at its edges and in the distance.
    let fade = (1.0 - smoothstep(half - 0.3, half, abs(across)))
        * (1.0 - smoothstep(0.6 * ribbon.shape.z, 0.95 * ribbon.shape.z, distance));

    var albedo = vec3<f32>(0.0);
    var alpha = 0.0;
    var roughness = 0.8;

    if kind < 1.5 {
        // Asphalt. Each lane's middle lies half way to the edge.
        let lane = 0.5 * (half + 0.2);
        let from_lane = abs(abs(across) - lane);
        let wander = 0.12 * (value_noise(vec2<f32>(along / 6.0, 3.0)) - 0.5);

        // Wheel bands: polished darker and smoother, worn through in places.
        let band = 1.0 - smoothstep(0.1, 0.4, abs(from_lane - WHEEL_TRACK) + wander);
        let worn = mix(0.55, 1.0, value_noise(vec2<f32>(along / 17.0, 11.0)));
        let polish = 0.24 * band * worn;

        // Oil between the wheels, in blotches along the lane.
        let blotch = smoothstep(0.5, 0.8, value_noise(vec2<f32>(along / 2.3, across * 1.5) + 31.0))
            * smoothstep(0.35, 0.7, value_noise(vec2<f32>(along / 23.0, 7.0)));
        let oil = 0.4 * blotch * (1.0 - smoothstep(0.1, 0.5, from_lane));

        // Cracks: the level lines of a slow noise, where a second noise
        // says the road has broken; a street has more of them.
        let field = value_noise(world.xz / 1.9) + 0.35 * value_noise(world.xz / 0.43);
        let line_ = 1.0 - smoothstep(0.0, 0.02, abs(field - 0.68));
        let broken = smoothstep(mix(0.6, 0.45, kind), 0.8, value_noise(world.xz / 13.0 + 53.0));
        // Too fine to show beyond a few tens of metres.
        let crack = 0.7 * line_ * broken * (1.0 - smoothstep(25.0, 60.0, distance));

        alpha = max(max(polish, oil), crack);
        let total = max(polish + oil + crack, 1e-4);
        albedo = (polish * vec3<f32>(0.035, 0.035, 0.036)
            + oil * vec3<f32>(0.018, 0.017, 0.016)
            + crack * vec3<f32>(0.012, 0.011, 0.010)) / total;
        roughness = (polish * 0.55 + oil * 0.35 + crack * 0.95) / total;
    } else {
        // A track's ruts.
        let d = abs(abs(across) - RUT_OFFSET);
        let lumps = value_noise(vec2<f32>(along / 1.3, across * 2.0));
        let floor_ = (1.0 - smoothstep(0.08, 0.3, d)) * mix(0.6, 1.0, lumps);
        let berm = smoothstep(0.22, 0.36, d) * (1.0 - smoothstep(0.36, 0.55, d))
            * mix(0.4, 1.0, value_noise(vec2<f32>(along / 2.1, 5.0 + sign(across))));
        let dark = 0.42 * floor_;
        let pale = 0.22 * berm;
        alpha = max(dark, pale);
        let total = max(dark + pale, 1e-4);
        albedo = (dark * vec3<f32>(0.045, 0.036, 0.028) + pale * vec3<f32>(0.19, 0.16, 0.12)) / total;
        roughness = (dark * 0.7 + pale * 0.95) / total;

        // Shade the hollow: the slope of the profile across the road, about
        // the direction in which U grows.
        let slope = (rut_profile(across + 0.02) - rut_profile(across - 0.02)) / 0.04;
        let dpx = dpdx(world);
        let dpy = dpdy(world);
        let dvx = dpdx(in.uv.y);
        let dvy = dpdy(in.uv.y);
        let u_dir = normalize(dpx * dvy - dpy * dvx + vec3<f32>(1e-6, 0.0, 0.0));
        // The cross product's sign depends on the view; set it by U itself.
        let u_sign = sign(dot(u_dir, dpx) * dpdx(in.uv.x) + dot(u_dir, dpy) * dpdy(in.uv.x));
        N = normalize(N - u_dir * u_sign * slope);
    }

    alpha *= fade;
    if alpha < 0.004 {
        discard;
    }

    var pbr = pbr_types::pbr_input_new();
    pbr.material.base_color = vec4<f32>(albedo, alpha);
    pbr.material.perceptual_roughness = clamp(roughness, 0.05, 1.0);
    pbr.material.metallic = 0.0;
    pbr.material.flags = pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_BLEND;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = normalize(in.world_normal);
    pbr.N = N;
    pbr.V = pbr_functions::calculate_view(in.world_position, false);
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;

    var color = pbr_functions::apply_pbr_lighting(pbr);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, color);
    return color;
}
