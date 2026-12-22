/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Plants: bark and leaves, lit by Bevy's PBR functions like every other
// surface.
//
// - Bark is the scan as it is: albedo, normal, and a pack of ambient
//   occlusion, roughness and height.
// - Leaves are cards cut to shape by the opacity of the leaf atlas (the
//   pack's blue channel) and seen from both sides. Each side is shaded
//   with its own normal, and a share of the light that falls on the far
//   side comes through (Bevy's second diffuse lobe), most where the blade
//   is thin: a crown lit from behind glows.
// - The cut keeps a leaf's size as it shrinks on screen: the smaller mips
//   average the outline away, so the opacity is raised with the mip level.
// - The vertex colour carries what the tree generator worked out: in red
//   the share of the sky's light that reaches the spot through the crown,
//   which dims the ambient light (the sun's own shadows come from the
//   shadow maps), and in green a random number per leaf card, which sets
//   the cards a little apart in brightness.
// - Levels of detail hand over through Bevy's visibility ranges: a dither
//   pattern, applied here and in the prepass.
// - The wind moves every vertex (`wind.wesl`), in the main pass, the
//   depth pass and the shadow passes alike.
// - Rain soaks the bark dark and leaves a film that makes the leaves
//   glint (`water.wesl`).
// - Normal maps are OpenGL (green up the image). The tangent frame comes
//   from the screen-space derivatives of position and UV, so it is right
//   on any mesh and on both sides of a card.

import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::fade::range_fade;
import super::wind::{WindVertex, plant_motion};
import super::water::{surface_water, wet_bark_albedo, wet_bark_roughness, wet_leaf_albedo, wet_leaf_roughness};
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;

struct PlantParams {
    // rgb: linear multiplier on the albedo.
    colour: vec4<f32>,
    // x: 1 for leaves, 0 for bark. y: the share of light through a leaf.
    // z: multiplier on the roughness. w: the opacity below which a leaf is
    // cut away.
    surface: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> plant: PlantParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var albedo_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var plant_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var normal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var pack_map: texture_2d<f32>;

// Opacity gained per mip level, to hold a leaf's covered area.
const COVERAGE_PER_MIP: f32 = 0.22;
// No highlight sharper than thin, moving leaves can hold.
const LEAF_MIN_ROUGHNESS: f32 = 0.4;
// Thickness of a leaf for the transmitted lobe's shadow lookup, metres.
const LEAF_THICKNESS: f32 = 0.001;
// What still reaches a spot that sees no sky through its crown: light the
// leaves pass on among themselves.
const CROWN_FLOOR: f32 = 0.18;
// How far apart in brightness the leaf cards of a crown lie.
const CARD_VARIATION: f32 = 0.24;

// A vertex as `tools/gen_trees` writes it (`world::vegetation::render`,
// `attributes`).
struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // r: sky seen through the crown. g: a random number per leaf card.
    @location(3) color: vec4<f32>,
    // Height share, place along the limb, flutter weight, limb phase.
    @location(4) wind: vec4<f32>,
    // Where the limb leaves the trunk, and its stiffness.
    @location(5) pivot: vec4<f32>,
    // The leaf's base, and its rank (-1 on wood).
    @location(6) leaf: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // x: sky seen through the crown. y: the leaf card's random number.
    @location(3) shade: vec2<f32>,
    @location(4) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(5) @interpolate(flat) visibility_range_dither: i32,
}

// A vertex in the world: where it rests, what the wind needs to move it,
// and the plant's foot.
struct Placed {
    rest: vec3<f32>,
    wind: WindVertex,
    origin: vec4<f32>,
    // The leaf is not on the plant (`world::vegetation::season`).
    shed: bool,
}

// A leaf's lot, 0 to 1, from where it grows: the same at every level of
// detail. Leaves whose lot is above the density have come down.
fn leaf_lot(base: vec3<f32>) -> f32 {
    return fract(sin(dot(base, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
}

// Where a vertex of a shed leaf goes: outside the view, so the leaf has
// no area.
const NOWHERE: vec4<f32> = vec4<f32>(2.0, 2.0, 2.0, 1.0);

fn place(in: Vertex) -> Placed {
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    var out: Placed;
    out.rest = (world_from_local * vec4<f32>(in.position, 1.0)).xyz;
    out.origin = world_from_local[3];
    out.wind.position = out.rest;
    out.wind.normal = mesh_functions::mesh_normal_local_to_world(in.normal, in.instance_index);
    out.wind.root = world_from_local[3].xyz;
    out.wind.scale = length(world_from_local[1].xyz);
    out.wind.local_height = in.position.y;
    out.wind.wind = in.wind;
    out.wind.pivot = (world_from_local * vec4<f32>(in.pivot.xyz, 1.0)).xyz;
    out.wind.stiffness = in.pivot.w;
    out.wind.leaf = in.leaf;
    out.shed = in.leaf.w >= 0.0 && leaf_lot(in.leaf.xyz) > plant.colour.w;
    return out;
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let p = place(in);
    let world = p.rest + plant_motion(p.wind, false);
    var out: VertexOutput;
    out.world_position = vec4<f32>(world, 1.0);
    out.position = position_world_to_clip(world);
    if p.shed {
        out.position = NOWHERE;
    }
    out.world_normal = p.wind.normal;
    out.uv = in.uv;
    out.shade = in.color.rg;
    out.instance_index = in.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        in.instance_index, p.origin);
    return out;
}

// A leaf texel's opacity, corrected for the mip it is read at. Call where
// derivatives are defined (before any discard).
fn leaf_opacity(opacity: f32, uv: vec2<f32>) -> f32 {
    let texels = uv * vec2<f32>(textureDimensions(pack_map));
    let footprint = max(length(dpdx(texels)), length(dpdy(texels)));
    let mip = max(log2(max(footprint, 1e-6)), 0.0);
    return opacity * (1.0 + COVERAGE_PER_MIP * mip);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let leaf = plant.surface.x > 0.5;
    let uv = in.uv;
    let texel = textureSample(albedo_map, plant_sampler, uv).rgb;
    let nt = textureSample(normal_map, plant_sampler, uv).rg * 2.0 - 1.0;
    let pack = textureSample(pack_map, plant_sampler, uv).rgb;

    // Tangent frame from the derivatives (before the cut, which would
    // leave them undefined).
    let world = in.world_position.xyz;
    let dp1 = dpdx(world);
    let dp2 = dpdy(world);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);

    // The hand-over between levels of detail.
    @if(VISIBILITY_RANGE_DITHER)
    range_fade(in.position, in.visibility_range_dither);

    if leaf && leaf_opacity(pack.b, uv) < plant.surface.w {
        discard;
    }

    // The side that faces the viewer.
    var face = normalize(in.world_normal);
    if leaf && !is_front {
        face = -face;
    }
    let dp2perp = cross(dp2, face);
    let dp1perp = cross(face, dp1);
    let T = dp2perp * duv1.x + dp1perp * duv2.x;
    let B = dp2perp * duv1.y + dp1perp * duv2.y;
    let scale = inverseSqrt(max(max(dot(T, T), dot(B, B)), 1e-20));
    let nz = sqrt(max(1.0 - dot(nt, nt), 0.0));
    // B runs down the image; the map's green runs up it.
    var N = normalize(T * (scale * nt.x) - B * (scale * nt.y) + face * nz);

    let sky = in.shade.x;
    let card = in.shade.y;

    var albedo = texel * plant.colour.rgb;
    var roughness = 1.0;
    var occlusion = mix(CROWN_FLOOR, 1.0, sky);
    var transmission = 0.0;
    let water = surface_water(face);
    if leaf {
        albedo = wet_leaf_albedo(albedo * (1.0 + CARD_VARIATION * (card - 0.5)), water);
        roughness = wet_leaf_roughness(max(pack.r * plant.surface.z, LEAF_MIN_ROUGHNESS), water);
        // Veins and the midrib let less through than the blade.
        transmission = plant.surface.y * mix(1.0, 0.55, pack.g);
        // Keep the normal on the viewer's side, so no leaf turns black.
        let V0 = pbr_functions::calculate_view(in.world_position, false);
        N = normalize(N + V0 * max(0.0, 0.15 - dot(N, V0)));
    } else {
        occlusion *= pack.r;
        albedo = wet_bark_albedo(albedo, water);
        roughness = wet_bark_roughness(pack.g * plant.surface.z, water);
    }

    var pbr = pbr_types::pbr_input_new();
    // Bevy takes the transmitted share out of the front diffuse; a leaf
    // reflects about as much as it transmits, so keep the front at the
    // scan's albedo.
    pbr.material.base_color = vec4<f32>(min(albedo / (1.0 - transmission), vec3<f32>(0.95)), 1.0);
    pbr.material.perceptual_roughness = clamp(roughness, 0.05, 1.0);
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(0.5);
    pbr.material.diffuse_transmission = transmission;
    pbr.material.thickness = LEAF_THICKNESS;
    pbr.diffuse_occlusion = vec3<f32>(occlusion);
    pbr.specular_occlusion = occlusion;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = face;
    pbr.N = N;
    pbr.V = pbr_functions::calculate_view(in.world_position, false);
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;

    var color = pbr_functions::apply_pbr_lighting(pbr);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, color);
    return color;
}
