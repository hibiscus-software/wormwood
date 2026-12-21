/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Grass, main pass: blades built in the vertex shader (`blade.wesl`) and
// lit by Bevy's PBR functions, with diffuse transmission so backlit blades
// glow.
//
// Colour comes from the shared palette (`canopy.wesl`) with per-blade and
// per-clump jitter, a dry tip on some living blades, and detail from the
// photographed blade strips (Poly Haven Grass Medium 01), applied as a
// ratio to the strip's mean so the palette sets the colour and the photo
// sets the texture. The root is darker (light does not reach the base of
// the sward). Normals are rounded across the blade, and turn towards the
// terrain normal with distance so far grass shades like a surface.

import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::bindings::{params, frame, blade_albedo, blade_dry, blade_normal, blade_pack, blade_sampler};
import super::blade::{blade_vertex, BladeVertex};
import super::canopy::{LIVING_MEAN, DEAD_MEAN};
import super::recipe::KIND_STALK;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) slot: vec3<f32>,
    @location(1) along: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) width_axis: vec3<f32>,
    @location(3) tangent: vec3<f32>,
    @location(4) terrain_normal: vec3<f32>,
    // t, side, distance
    @location(5) along: vec3<f32>,
    // dead, tint, dry tip, strip
    @location(6) @interpolate(flat) look: vec4<f32>,
    @location(7) @interpolate(flat) kind: u32,
    @location(8) @interpolate(flat) instance_index: u32,
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let v = blade_vertex(in.slot, in.along, in.instance_index, false);
    var out: VertexOutput;
    out.position = position_world_to_clip(v.position);
    out.world_position = vec4<f32>(v.position, 1.0);
    out.normal = v.normal;
    out.width_axis = v.width_axis;
    out.tangent = v.tangent;
    out.terrain_normal = v.terrain_normal;
    out.along = vec3<f32>(v.t, v.side, v.distance);
    out.look = vec4<f32>(v.dead, v.tint, v.dry_tip, v.strip);
    out.kind = v.kind;
    out.instance_index = in.instance_index;
    return out;
}

// Strips in the blade atlas, side by side.
const STRIPS: f32 = 6.0;
// Mip level holding the atlas mean (96 x 1024 down to 1 x 1).
const MEAN_MIP: f32 = 10.0;
// How far the normal leans across the blade at its edges.
const ROUNDING: f32 = 0.55;
// Share of the terrain normal in the blade normal up close.
const SWARD_NORMAL: f32 = 0.4;

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn blade_colour(dead: f32, tint: f32, dry_tip: f32, t: f32) -> vec3<f32> {
    // Living: olive to dull green, warmer when tint is high.
    let living = LIVING_MEAN * vec3<f32>(1.0 + 0.55 * tint, 1.0 + 0.35 * tint, 1.0 + 0.15 * tint);
    // Dead: straw to ochre, greyer and darker when tint is low.
    var straw = DEAD_MEAN * (1.0 + 0.5 * tint);
    straw = mix(straw, vec3<f32>(luminance(straw)) * vec3<f32>(1.0, 0.9, 0.78), clamp(0.2 - tint * 1.6, 0.0, 0.8));
    var colour = mix(living, straw, dead);
    // Dry tips on living blades.
    let dry = smoothstep(1.0 - 0.6 * dry_tip, 1.0, t) * step(0.001, dry_tip);
    colour = mix(colour, DEAD_MEAN * 1.05, dry);
    return colour;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = in.along.x;
    let side = in.along.y;
    let distance = in.along.z;
    let dead = in.look.x;
    let tint = in.look.y;
    let dry_tip = in.look.z;
    let strip = in.look.w;

    let V = pbr_functions::calculate_view(in.world_position, false);

    // Face normal towards the viewer, then rounded across the blade. Where
    // a blade turns edge-on the flip would jump, so there the normal goes
    // over to the sward's (terrain) normal, which both sides share.
    var face = normalize(in.normal);
    let edge_on = 1.0 - smoothstep(0.0, 0.35, abs(dot(face, V)));
    if dot(face, V) < 0.0 {
        face = -face;
    }
    let terrain_n = normalize(in.terrain_normal);
    let axis = normalize(in.width_axis);
    let tangent = normalize(in.tangent);
    var N = normalize(face + axis * (side * ROUNDING));

    // Photo detail: the strip, relative to its mean.
    let uv = vec2<f32>((strip + 0.5 + side * 0.4) / STRIPS, t);
    let detail_living = textureSample(blade_albedo, blade_sampler, uv).rgb;
    let detail_dry = textureSample(blade_dry, blade_sampler, uv).rgb;
    let mean_living = textureSampleLevel(blade_albedo, blade_sampler, uv, MEAN_MIP).rgb;
    let mean_dry = textureSampleLevel(blade_dry, blade_sampler, uv, MEAN_MIP).rgb;
    let detail = mix(
        luminance(detail_living) / max(luminance(mean_living), 1e-3),
        luminance(detail_dry) / max(luminance(mean_dry), 1e-3),
        dead,
    );
    var albedo = blade_colour(dead, tint, dry_tip, t) * clamp(detail, 0.6, 1.5);

    // Surface normal detail from the strip (tangent space: x across, y along).
    let nm = textureSample(blade_normal, blade_sampler, uv).rg * 2.0 - 1.0;
    N = normalize(N + (axis * nm.x + tangent * nm.y) * 0.5);

    // Lean the normal towards the surface the sward forms: a single blade
    // is a vertical sliver, but light falls on the sward as on a rough
    // surface. Far grass shades fully like the surface it covers.
    let far = smoothstep(8.0, 60.0, distance);
    let sward = max(mix(SWARD_NORMAL, 1.0, far), edge_on * 0.85);
    N = normalize(mix(N, terrain_n, sward));
    // Keep the normal on the viewer's side, so no sliver turns black.
    N = normalize(N + V * max(0.0, 0.2 - dot(N, V)));

    // Darker towards the root: the base of the sward gets little light.
    let pack = textureSample(blade_pack, blade_sampler, uv);
    let occlusion = mix(0.5, 1.0, smoothstep(0.0, 0.8, t)) * mix(1.0, pack.g, 0.4);

    // Wet straw darkens (it soaks the water up); living blades shed it.
    let film = frame.water.y;
    let soaked = max(film, 0.6 * frame.water.x);
    albedo *= mix(1.0, mix(0.94, 0.74, dead), soaked);

    // Living blades have a waxy cuticle with a soft sheen; dry ones are
    // matt. A film of water makes both shine.
    var roughness = mix(0.5, 0.75, dead) * mix(0.8, 1.2, pack.r);
    roughness *= mix(1.0, 0.65, film);
    // Thin, moving geometry turns sharp highlights into sparkle: no
    // highlight narrower than the blades can hold, rougher with distance.
    roughness = max(roughness, mix(0.4, 0.7, far) - 0.07 * film);
    var transmission = mix(0.45, 0.15, dead);
    if in.kind == KIND_STALK {
        transmission *= 0.5;
    }

    var pbr = pbr_types::pbr_input_new();
    // Bevy takes the transmitted share out of the front diffuse; a leaf
    // reflects about as much as it transmits, so keep the front at the
    // palette albedo.
    pbr.material.base_color = vec4<f32>(min(albedo / (1.0 - transmission), vec3<f32>(0.9)), 1.0);
    pbr.material.perceptual_roughness = clamp(roughness, 0.2, 1.0);
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(0.35);
    pbr.material.diffuse_transmission = transmission;
    pbr.material.thickness = 0.002;
    pbr.diffuse_occlusion = vec3<f32>(occlusion);
    pbr.specular_occlusion = occlusion;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    // Shadow lookups offset along the terrain normal: offsetting along a
    // swaying blade's own face makes it shadow itself on and off.
    pbr.world_normal = terrain_n;
    pbr.N = N;
    pbr.V = V;
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;

    var color = pbr_functions::apply_pbr_lighting(pbr);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, color);
    return color;
}
