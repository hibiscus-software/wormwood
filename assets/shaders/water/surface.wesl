/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The surface of the river and the brook (`world::water`).
//
// It is drawn after the opaque scene, in Bevy's transmissive pass, which
// hands it a copy of the scene so far and the depth of the prepass. From
// the two it knows what lies behind every pixel of the surface and how
// much water the eye looks through to see it.
//
// - Colour by depth: the bed shows through water that takes blue out of
//   the light fastest, then green (peat), and sends a little olive-brown
//   back from its own depth. The numbers are in `assets/data/water.ron`.
// - The surface itself is lit by Bevy's PBR functions as water (F0 0.02):
//   the sun's glitter and the sky under the clouds, from the same lights
//   as everything else.
// - At the water's edge the surface fades in over the last centimetres of
//   depth, so no line shows where water meets sand.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_view_bindings::{view, view_transmission_texture, view_transmission_sampler};
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::view_transformations::{depth_ndc_to_view_z, frag_coord_to_uv};
import bevy_pbr::prepass::utils::prepass_depth;

struct WaterParams {
    // xyz: absorption per metre of depth looking straight down. w: the
    // refraction's reach.
    absorption: vec4<f32>,
    // xyz: the water's own colour (albedo). w: depth over which the
    // surface fades in at the edge, metres.
    scatter: vec4<f32>,
    // x: roughness of the still surface.
    surface: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> water: WaterParams;

// Water's index of refraction, and its reflectance head on.
const WATER_INDEX: f32 = 1.33;
const WATER_F0: f32 = 0.02;
// Bevy's `reflectance` that gives that F0 (0.16 r^2).
const WATER_REFLECTANCE: f32 = 0.354;

// What lies behind a pixel of the surface.
struct Behind {
    // How far below the surface the scene behind the pixel lies, metres.
    below: f32,
    // Whether anything is there at all (not the sky).
    solid: bool,
}

// The scene behind the surface at a place on the screen, seen along the
// ray from the eye through `world` on the surface.
fn behind_at(frag_coord: vec4<f32>, world: vec3<f32>, surface_z: f32) -> Behind {
    let depth = prepass_depth(frag_coord, 0u);
    if depth <= 0.0 {
        return Behind(1.0e3, false);
    }
    let scene_z = -depth_ndc_to_view_z(depth);
    // The same ray, carried on to the scene's distance.
    let scene = view.world_position + (world - view.world_position) * (scene_z / surface_z);
    return Behind(world.y - scene.y, true);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let world = in.world_position.xyz;
    let V = pbr_functions::calculate_view(in.world_position, false);
    let N = vec3<f32>(0.0, 1.0, 0.0);
    let surface_z = -depth_ndc_to_view_z(in.position.z);
    let uv = frag_coord_to_uv(in.position.xy);
    let scene = textureSampleLevel(view_transmission_texture, view_transmission_sampler, uv, 0.0).rgb;

    // How deep the water is where the eye looks into it. The ray bends
    // down as it enters, so it meets the bed near the place it went in:
    // no deeper than the water is there (the mesh's own depth), however
    // far away the straight ray would have struck.
    let behind = behind_at(in.position, world, surface_z);
    let local = in.color.a;
    let depth = clamp(behind.below, 0.0, local * 1.3 + 0.15);
    // The water the light passes, against the straight way down.
    let cos_in = clamp(V.y, 0.0, 1.0);
    let sin_out = sqrt(1.0 - cos_in * cos_in) / WATER_INDEX;
    let path = depth / sqrt(1.0 - sin_out * sin_out);
    let through = exp(-water.absorption.xyz * path);

    // The surface: water, lit like everything else.
    let fresnel = WATER_F0 + (1.0 - WATER_F0) * pow(1.0 - cos_in, 5.0);
    var pbr = pbr_types::pbr_input_new();
    // The water's own colour comes up as the bed goes.
    pbr.material.base_color = vec4<f32>(water.scatter.xyz * (1.0 - through), 1.0);
    pbr.material.perceptual_roughness = water.surface.x;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(WATER_REFLECTANCE);
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = N;
    pbr.N = N;
    pbr.V = V;
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;
    var color = pbr_functions::apply_pbr_lighting(pbr);

    // What is behind it, through the water.
    color = vec4<f32>(color.rgb + scene * through * (1.0 - fresnel), 1.0);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, color);

    // The edge: nothing of the surface where there is no depth.
    let edge = smoothstep(0.0, water.scatter.w, behind.below);
    return vec4<f32>(mix(scene, color.rgb, edge), 1.0);
}
