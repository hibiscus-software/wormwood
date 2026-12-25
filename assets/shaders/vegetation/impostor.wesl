/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Plant impostors: the far level of detail. One upright card per plant
// that turns about the trunk to face the viewer and shows the plant as
// `tools/bake_impostors` drew it from that side.
//
// - The bake holds views from all round, side by side. The card shows the
//   two nearest the viewer's direction (in the plant's own frame, so a
//   turned plant shows its turned self) and goes over from one to the
//   other between them.
// - The views carry albedo, a normal and the share of sky light that
//   reaches each spot, so the card is lit like the plant it stands for:
//   by the sun from the right side, darker inside the crown, with light
//   coming through the leaves from behind.
// - Leaf and bark keep their colour multipliers apart (the bake stores how
//   much of a pixel is leaf), so the season's colour needs no new bake.
// - In a shadow pass the "viewer" is the light, so the shadow has the
//   plant's outline as the sun sees it.
//
// The far wood (`FAR_WOOD`, `world::vegetation::render::far`) is the same
// cards, a cell's worth to a mesh. What a single card takes from its
// instance and its material, a far card carries in its vertices: the
// plant's foot, the space its views show, its turn, and the layer of the
// arrays its views and colours are in. Everything after that is this
// file's one path.

import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;

import super::fade::range_fade;
import super::wind::{plant_wind, trunk_sway};
import super::water::{surface_water, wet_bark_albedo, wet_bark_roughness, wet_leaf_albedo, wet_leaf_roughness};

struct ImpostorParams {
    // rgb: linear multiplier on the albedo of leaves. w: the share of
    // light that passes through a leaf.
    leaf_colour: vec4<f32>,
    // rgb: the same for bark. w: the share of the leaves that are on the
    // plant (`world::vegetation::season`).
    bark_colour: vec4<f32>,
    // What a view shows, metres from the plant's foot: x half its width,
    // y its lower edge, z its upper edge. w: the opacity below which a
    // pixel is cut away.
    extent: vec4<f32>,
    // x: views round the trunk. y, z: columns and rows they are laid out
    // in.
    grid: vec4<f32>,
}

// The far wood's material has the same block: of it the cards read the
// grid and the cut-off, and in `grid.w` the distance at which they end.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> impostor: ImpostorParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var impostor_sampler: sampler;

@if(!FAR_WOOD)
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var albedo_map: texture_2d<f32>;
@if(!FAR_WOOD)
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var normal_map: texture_2d<f32>;
@if(!FAR_WOOD)
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var pack_map: texture_2d<f32>;

// The far wood: a layer per plant, and each layer's colours.
@if(FAR_WOOD)
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var albedo_map: texture_2d_array<f32>;
@if(FAR_WOOD)
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var normal_map: texture_2d_array<f32>;
@if(FAR_WOOD)
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var pack_map: texture_2d_array<f32>;

struct FarPlant {
    // As `ImpostorParams`.
    leaf_colour: vec4<f32>,
    bark_colour: vec4<f32>,
}

@if(FAR_WOOD)
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var<storage, read> far_plants: array<FarPlant>;

const TAU: f32 = 6.2831853;
// As for leaves (`plant.wesl`).
const COVERAGE_PER_MIP: f32 = 0.22;
const CROWN_FLOOR: f32 = 0.18;
const LEAF_THICKNESS: f32 = 0.001;
const ROUGHNESS: f32 = 0.6;
// A card has no leaves to shadow one another: the inside of the crown,
// where little sky reaches, is darkened to this share in all light.
const CROWN_SHADE: f32 = 0.45;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    // x: -1 or 1 across the card. y: 0 at its foot, 1 at its top. In the
    // far wood: the plant's foot in the cell's space, the same at all four
    // corners (which corner it is, `uv` says).
    @location(0) corner: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // The far wood: what the plant's views show (as `ImpostorParams`'
    // extent, its scale applied) and in w its layer; its own +X axis in
    // the world, XZ.
    @if(FAR_WOOD)
    @location(2) extent: vec4<f32>,
    @if(FAR_WOOD)
    @location(3) axis: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) uv: vec2<f32>,
    // The two views shown and how far over to the second.
    @location(2) @interpolate(flat) views: vec3<f32>,
    // The plant's own +X axis in the world, XZ.
    @location(3) @interpolate(flat) axis: vec2<f32>,
    @location(4) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(5) @interpolate(flat) visibility_range_dither: i32,
    // The plant's layer in the far wood; 0 on a single card.
    @location(6) @interpolate(flat) layer: u32,
}

struct Card {
    world: vec3<f32>,
    // The same corner last frame: only the wind has moved it.
    previous: vec3<f32>,
    views: vec3<f32>,
    axis: vec2<f32>,
    origin: vec4<f32>,
    layer: u32,
}

// The plant a card stands for, and which of the card's corners this is.
struct Plant {
    // Its foot in the world.
    origin: vec3<f32>,
    // Its own +X axis in the world, level.
    axis_x: vec3<f32>,
    scale: f32,
    // What its views show, metres from the foot before `scale`: x half
    // the width, y the lower and z the upper edge.
    extent: vec3<f32>,
    layer: u32,
    // x: -1 or 1 across the card. y: 0 at its foot, 1 at its top.
    corner: vec2<f32>,
}

// A single card's plant is its instance and its material; a far card's is
// in its vertices.
fn plant_of(in: Vertex) -> Plant {
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    var plant: Plant;
    @if(!FAR_WOOD) {
        plant.origin = world_from_local[3].xyz;
        plant.scale = length(world_from_local[1].xyz);
        // Plants stand upright: the frame is a turn about Y.
        plant.axis_x = normalize(vec3<f32>(world_from_local[0].x, 0.0, world_from_local[0].z));
        plant.extent = impostor.extent.xyz;
        plant.layer = 0u;
        plant.corner = in.corner.xy;
    }
    @if(FAR_WOOD) {
        plant.origin = (world_from_local * vec4<f32>(in.corner, 1.0)).xyz;
        plant.scale = 1.0;
        plant.axis_x = normalize(vec3<f32>(in.axis.x, 0.0, in.axis.y));
        plant.extent = in.extent.xyz;
        plant.layer = u32(in.extent.w + 0.5);
        plant.corner = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y);
        // Past where the cards end the card shrinks to its foot.
        if distance(view.world_position, plant.origin) > impostor.grid.w
            && view.clip_from_view[3][3] != 1.0 {
            plant.extent = vec3<f32>(0.0, 0.0, 1e-3);
        }
    }
    return plant;
}

// Where a corner of the card stands, and which views it shows.
fn card(plant: Plant) -> Card {
    let origin = plant.origin;
    let scale = plant.scale;
    let extent = plant.extent;
    let corner = plant.corner;
    let axis_x = plant.axis_x;
    let axis_z = vec3<f32>(-axis_x.z, 0.0, axis_x.x);

    // Towards the viewer, level. A view without perspective (a shadow
    // cascade) looks the same way everywhere.
    var towards = view.world_position - origin;
    if view.clip_from_view[3][3] == 1.0 {
        towards = view.world_from_view[2].xyz;
    }
    var level = vec3<f32>(0.0, 0.0, 1.0);
    if dot(towards.xz, towards.xz) > 1e-8 {
        level = normalize(vec3<f32>(towards.x, 0.0, towards.z));
    }
    let right = vec3<f32>(level.z, 0.0, -level.x);

    // The viewer's direction as a turn about the plant's own axis.
    let turn = atan2(dot(level, axis_x), dot(level, axis_z)) / TAU;
    let count = impostor.grid.x;
    let place = fract(turn + 1.0) * count;
    let first = floor(place) % count;

    var out: Card;
    out.views = vec3<f32>(first, (first + 1.0) % count, place - floor(place));
    out.axis = axis_x.xz;
    out.origin = vec4<f32>(origin, 1.0);
    out.layer = plant.layer;
    let height = mix(extent.y, extent.z, corner.y);
    let rest = origin + right * (corner.x * extent.x * scale)
        + vec3<f32>(0.0, height * scale, 0.0);
    // The trunk's sway, as on the meshes: the card leans with the wind.
    let tall = max(extent.z * scale, 0.3);
    let share = height / max(extent.z, 1e-3);
    out.world = rest + trunk_sway(plant_wind(origin, tall, false), tall, share);
    out.previous = rest + trunk_sway(plant_wind(origin, tall, true), tall, share);
    return out;
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    let c = card(plant_of(in));
    var out: VertexOutput;
    out.world_position = vec4<f32>(c.world, 1.0);
    out.position = position_world_to_clip(c.world);
    out.uv = in.uv;
    out.views = c.views;
    out.axis = c.axis;
    out.instance_index = in.instance_index;
    out.layer = c.layer;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        in.instance_index, c.origin);
    return out;
}

// The three maps at atlas coordinates `uv`; in the far wood, of the
// plant in `layer`.
fn read_albedo(uv: vec2<f32>, layer: u32) -> vec4<f32> {
    @if(FAR_WOOD)
    return textureSample(albedo_map, impostor_sampler, uv, layer);
    @if(!FAR_WOOD)
    return textureSample(albedo_map, impostor_sampler, uv);
}

fn read_normal(uv: vec2<f32>, layer: u32) -> vec4<f32> {
    @if(FAR_WOOD)
    return textureSample(normal_map, impostor_sampler, uv, layer);
    @if(!FAR_WOOD)
    return textureSample(normal_map, impostor_sampler, uv);
}

fn read_pack(uv: vec2<f32>, layer: u32) -> vec4<f32> {
    @if(FAR_WOOD)
    return textureSample(pack_map, impostor_sampler, uv, layer);
    @if(!FAR_WOOD)
    return textureSample(pack_map, impostor_sampler, uv);
}

// The plant's colours (`ImpostorParams`): the material's, or in the far
// wood its layer's.
fn leaf_colour(layer: u32) -> vec4<f32> {
    @if(FAR_WOOD)
    return far_plants[layer].leaf_colour;
    @if(!FAR_WOOD)
    return impostor.leaf_colour;
}

fn bark_colour(layer: u32) -> vec4<f32> {
    @if(FAR_WOOD)
    return far_plants[layer].bark_colour;
    @if(!FAR_WOOD)
    return impostor.bark_colour;
}

// Atlas coordinates of `uv` in view `index`.
fn view_uv(uv: vec2<f32>, index: f32) -> vec2<f32> {
    let columns = impostor.grid.y;
    let cell = vec2<f32>(index % columns, floor(index / columns));
    return (cell + uv) / impostor.grid.yz;
}

// A view's stored normal (right, up; towards the viewer rebuilt) in the
// world.
fn view_normal(stored: vec2<f32>, index: f32, axis: vec2<f32>) -> vec3<f32> {
    let n = stored * 2.0 - 1.0;
    let nz = sqrt(max(1.0 - dot(n, n), 0.0));
    let turn = index / impostor.grid.x * TAU;
    let s = sin(turn);
    let c = cos(turn);
    // The plant's axes in the world, then the view's in the plant.
    let axis_x = vec3<f32>(axis.x, 0.0, axis.y);
    let axis_z = vec3<f32>(-axis.y, 0.0, axis.x);
    let towards = axis_x * s + axis_z * c;
    let right = axis_x * c - axis_z * s;
    return right * n.x + vec3<f32>(0.0, n.y, 0.0) + towards * nz;
}

// How far over to the second view: held at each view, quick in between,
// so two outlines show together only briefly.
fn crossing(blend: f32) -> f32 {
    return smoothstep(0.3, 0.7, blend);
}

// Opacity of the card at `uv`, corrected for the mip it is read at. Call
// where derivatives are defined.
fn card_opacity(uv: vec2<f32>, views: vec3<f32>, layer: u32) -> f32 {
    let first = read_pack(view_uv(uv, views.x), layer).b;
    let second = read_pack(view_uv(uv, views.y), layer).b;
    let texels = uv / impostor.grid.yz * vec2<f32>(textureDimensions(pack_map));
    let footprint = max(length(dpdx(texels)), length(dpdy(texels)));
    let mip = max(log2(max(footprint, 1e-6)), 0.0);
    return mix(first, second, crossing(views.z)) * (1.0 + COVERAGE_PER_MIP * mip);
}

fn lot(cell: vec2<f32>) -> f32 {
    return fract(sin(dot(cell, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

// Whether the leaves drawn at `uv` have come down. The card loses about
// the share of its leaf pixels the plant has lost of its leaves, in gaps
// the size of a branch (single lost pixels show as a speckle of sky), the
// same ones from every side.
fn shed(uv: vec2<f32>, views: vec3<f32>, layer: u32) -> bool {
    let density = bark_colour(layer).w;
    if density >= 1.0 {
        return false;
    }
    let leaf = mix(
        read_pack(view_uv(uv, views.x), layer).g,
        read_pack(view_uv(uv, views.y), layer).g,
        crossing(views.z),
    );
    // Smooth noise, about a dozen cells across the crown.
    let at = uv * vec2<f32>(14.0, 28.0);
    let cell = floor(at);
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), at - cell);
    let noise = mix(
        mix(lot(cell), lot(cell + vec2<f32>(1.0, 0.0)), f.x),
        mix(lot(cell + vec2<f32>(0.0, 1.0)), lot(cell + vec2<f32>(1.0, 1.0)), f.x),
        f.y,
    );
    // The noise gathers round 0.5: the threshold that leaves `density` of
    // it below.
    let threshold = 0.5 + 0.66 * (density - 0.5);
    return leaf > 0.5 && (density <= 0.0 || noise > threshold);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let w = crossing(in.views.z);
    let uv0 = view_uv(in.uv, in.views.x);
    let uv1 = view_uv(in.uv, in.views.y);
    let texel = mix(
        read_albedo(uv0, in.layer).rgb,
        read_albedo(uv1, in.layer).rgb,
        w,
    );
    let pack = mix(
        read_pack(uv0, in.layer).rgb,
        read_pack(uv1, in.layer).rgb,
        w,
    );
    let n0 = view_normal(read_normal(uv0, in.layer).rg, in.views.x, in.axis);
    let n1 = view_normal(read_normal(uv1, in.layer).rg, in.views.y, in.axis);
    let opacity = card_opacity(in.uv, in.views, in.layer);
    let leaves = leaf_colour(in.layer);
    let wood = bark_colour(in.layer);

    @if(VISIBILITY_RANGE_DITHER)
    range_fade(in.position, in.visibility_range_dither);
    if opacity < impostor.extent.w || shed(in.uv, in.views, in.layer) {
        discard;
    }

    let V = pbr_functions::calculate_view(in.world_position, false);
    var N = normalize(mix(n0, n1, w));
    // Keep the normal on the viewer's side.
    N = normalize(N + V * max(0.0, 0.15 - dot(N, V)));

    let leaf = pack.g;
    // Wet as the meshes are (`water.wesl`), by how much of the pixel is
    // leaf.
    let water = surface_water(N);
    let albedo = texel * mix(
        wet_bark_albedo(wood.rgb, water),
        wet_leaf_albedo(leaves.rgb, water),
        leaf,
    );
    let roughness = mix(wet_bark_roughness(ROUGHNESS, water), wet_leaf_roughness(ROUGHNESS, water), leaf);
    let transmission = leaves.w * leaf;
    let occlusion = mix(CROWN_FLOOR, 1.0, pack.r);
    let shade = mix(CROWN_SHADE, 1.0, smoothstep(0.15, 0.85, pack.r));

    var pbr = pbr_types::pbr_input_new();
    pbr.material.base_color = vec4<f32>(min(shade * albedo / (1.0 - transmission), vec3<f32>(0.95)), 1.0);
    pbr.material.perceptual_roughness = roughness;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(0.5);
    pbr.material.diffuse_transmission = transmission;
    pbr.material.thickness = LEAF_THICKNESS;
    pbr.diffuse_occlusion = vec3<f32>(occlusion);
    pbr.specular_occlusion = occlusion;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = N;
    pbr.N = N;
    pbr.V = V;
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;

    var color = pbr_functions::apply_pbr_lighting(pbr);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, color);
    return color;
}
