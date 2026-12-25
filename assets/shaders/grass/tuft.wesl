/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Meadow tufts, main pass: the tuft's vertex from `tuft_recipe.wesl`, the
// surface from the meadow's sheets, lit by Bevy's PBR functions with
// diffuse transmission, as the blades are.
//
// Colour. The sheets are a summer meadow. What is grass or stem takes the
// blades' palette for the season and the ground it stands on (the dead
// share of the ground map, and how far the year has dried), keeping the
// photograph's light and dark; what the pack marks as petal keeps its own
// colour. The root is darker, and wet straw darker still.

import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::tuft_bindings::{params, frame, sheet_colour, sheet_normal, sheet_pack, sheet_sampler};
import super::tuft_recipe::{tuft_vertex, faded, CLASS_TALL, CLASS_FLOWER};
import super::canopy::{LIVING_MEAN, DEAD_MEAN};

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) slot: vec3<f32>,
    @location(1) corner: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) terrain_normal: vec3<f32>,
    @location(4) uv: vec2<f32>,
    // up, distance, tint, dead
    @location(5) look: vec4<f32>,
    @location(6) @interpolate(flat) layer: u32,
    @location(7) @interpolate(flat) sort: u32,
    @location(8) @interpolate(flat) fade: f32,
    @location(9) @interpolate(flat) instance_index: u32,
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let v = tuft_vertex(in.slot, in.corner, in.instance_index, false);
    var out: VertexOutput;
    out.position = position_world_to_clip(v.position);
    out.world_position = vec4<f32>(v.position, 1.0);
    out.normal = v.normal;
    out.tangent = v.tangent;
    out.terrain_normal = v.terrain_normal;
    out.uv = v.uv;
    out.look = vec4<f32>(v.up, v.distance, v.tint, v.dead);
    out.layer = v.layer;
    out.sort = v.sort;
    out.fade = v.fade;
    out.instance_index = in.instance_index;
    return out;
}

// The cut (`material::ALPHA_CUTOFF`).
const ALPHA_CUTOFF: f32 = 0.4;
// The luminance the sheets' green parts have, for carrying their light
// and dark over to the palette.
const SHEET_GREEN: f32 = 0.11;
// Share of the terrain normal in a card's normal up close.
const SWARD_NORMAL: f32 = 0.3;

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let texel = textureSample(sheet_colour, sheet_sampler, in.uv, in.layer);
    if texel.a < ALPHA_CUTOFF || faded(in.position.xy, in.fade) {
        discard;
    }
    let pack = textureSample(sheet_pack, sheet_sampler, in.uv, in.layer);
    let petal = pack.r;
    let up = in.look.x;
    let distance = in.look.y;
    let tint = in.look.z;

    // How much of the tuft's grass is straw: the ground's dead share, the
    // more the further the year has dried; the tall seeding grass is the
    // first to go.
    let dried = params.season.w;
    var dead = clamp(in.look.w * (0.4 + 0.8 * dried) + 0.5 * tint, 0.0, 1.0);
    if in.sort == CLASS_TALL {
        dead = max(dead, 0.92 * smoothstep(0.2, 0.7, dried));
    } else if in.sort == CLASS_FLOWER {
        dead = max(dead, 0.6 * smoothstep(0.5, 1.0, dried));
    }
    let living = LIVING_MEAN * vec3<f32>(1.0 + 0.55 * tint, 1.0 + 0.35 * tint, 1.0 + 0.15 * tint);
    let straw = DEAD_MEAN * (1.0 + 0.5 * tint);
    let palette = mix(living, straw, dead);
    let detail = clamp(luminance(texel.rgb) / SHEET_GREEN, 0.45, 1.9);
    var albedo = mix(palette * detail, texel.rgb, petal);

    // Wet straw darkens; living leaves and petals shed the water.
    let film = frame.water.y;
    let soaked = max(film, 0.6 * frame.water.x);
    albedo *= mix(1.0, mix(0.94, 0.76, dead * (1.0 - petal)), soaked);

    let V = pbr_functions::calculate_view(in.world_position, false);
    var face = normalize(in.normal);
    var handed = in.tangent.w;
    if !is_front {
        face = -face;
        handed = -handed;
    }
    let tangent = normalize(in.tangent.xyz);
    let bitangent = cross(face, tangent) * handed;
    let nm = textureSample(sheet_normal, sheet_sampler, in.uv, in.layer).rg * 2.0 - 1.0;
    var N = normalize(face + (tangent * nm.x + bitangent * nm.y) * 0.6);
    // Far tufts shade like the sward they stand in.
    let terrain_n = normalize(in.terrain_normal);
    let far = smoothstep(12.0, 90.0, distance);
    N = normalize(mix(N, terrain_n, mix(SWARD_NORMAL, 0.85, far)));
    N = normalize(N + V * max(0.0, 0.2 - dot(N, V)));

    // Dark at the root, where the sward shades it.
    let occlusion = mix(0.45, 1.0, pack.g);
    var roughness = mix(0.8, 0.55, film);
    roughness = max(roughness, mix(0.45, 0.7, far));
    let transmission = pack.b * mix(0.45, 0.2, dead * (1.0 - petal));

    var pbr = pbr_types::pbr_input_new();
    pbr.material.base_color = vec4<f32>(min(albedo / (1.0 - transmission), vec3<f32>(0.95)), 1.0);
    pbr.material.perceptual_roughness = clamp(roughness, 0.2, 1.0);
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(0.3);
    pbr.material.diffuse_transmission = transmission;
    pbr.material.thickness = 0.002;
    pbr.diffuse_occlusion = vec3<f32>(occlusion);
    pbr.specular_occlusion = occlusion;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    // Shadow lookups offset along the terrain normal, as the blades'.
    pbr.world_normal = terrain_n;
    pbr.N = N;
    pbr.V = V;
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;

    var color = pbr_functions::apply_pbr_lighting(pbr);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, color);
    return color;
}
