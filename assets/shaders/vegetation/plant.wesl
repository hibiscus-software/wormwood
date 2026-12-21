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
// - Normal maps are OpenGL (green up the image). The tangent frame comes
//   from the screen-space derivatives of position and UV, so it is right
//   on any mesh and on both sides of a card.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_bindings::mesh;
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
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);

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

    var sky = 1.0;
    var card = 0.5;
@if(VERTEX_COLORS) {
    sky = in.color.r;
    card = in.color.g;
}

    var albedo = texel * plant.colour.rgb;
    var roughness = 1.0;
    var occlusion = mix(CROWN_FLOOR, 1.0, sky);
    var transmission = 0.0;
    if leaf {
        albedo *= 1.0 + CARD_VARIATION * (card - 0.5);
        roughness = max(pack.r * plant.surface.z, LEAF_MIN_ROUGHNESS);
        // Veins and the midrib let less through than the blade.
        transmission = plant.surface.y * mix(1.0, 0.55, pack.g);
        // Keep the normal on the viewer's side, so no leaf turns black.
        let V0 = pbr_functions::calculate_view(in.world_position, false);
        N = normalize(N + V0 * max(0.0, 0.15 - dot(N, V0)));
    } else {
        occlusion *= pack.r;
        roughness = pack.g * plant.surface.z;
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
