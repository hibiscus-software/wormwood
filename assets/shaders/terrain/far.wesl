/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The land beyond the chunked ground (`world::terrain::far`): nested
// square rings of flat grid that follow the camera, each ring's cells
// twice the size of the ring inside it.
//
// - Heights come from the coarse height raster, here in the vertex shader:
//   a ring is the same flat mesh wherever it is.
// - Each level stands on its own grid (the Rust side snaps it to two of
//   its cells), so a vertex is always at the same place in the world and
//   does not swim as the camera moves.
// - Towards a level's outer edge its vertices move onto the next level's
//   grid, twice as coarse: a vertex that the coarser grid does not have
//   takes the height of the middle of the coarser grid's edge it lies on.
//   On the edge itself the two levels are the same surface, so no crack
//   opens between them.
// - A level is not drawn where the level inside it is, nor where nearer
//   ground is drawn (the map and its apron).
// - Shading: the coarse colour raster and the slope of the coarse heights,
//   lit by Bevy's PBR functions as rough ground: the sun and the moon
//   through the clouds' shadows, and the sky's light. No detail textures.
//   The haze and the fog are laid over it by depth, as over all terrain.

import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::view_transformations::position_world_to_clip;

// As `far::LEVELS`.
const LEVELS: u32 = 6u;

struct FarParams {
    // Per level: xy the world XZ of its middle, z the edge of its cells,
    // metres.
    levels: array<vec4<f32>, 6>,
    // xy: world XZ of the rasters' first sample. z: samples a metre.
    // w: the index of the last sample of a row.
    raster: vec4<f32>,
    // x: the height a sample of 0 stands for, metres. y: metres a step of
    // the sample. z: half a level's side, cells. w: over how many cells
    // from its outer edge a level moves onto the coarser grid.
    heights: vec4<f32>,
    // The square where nearer ground is drawn: xy its -X, -Z corner, zw
    // its +X, +Z corner, world XZ.
    hole: vec4<f32>,
    // x: what a slope of one is stored as in the slope map.
    shade: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> far: FarParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var height_map: texture_2d<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var colour_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var colour_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var slope_map: texture_2d<f32>;

fn sample_height(at: vec2<i32>) -> f32 {
    let last = i32(far.raster.w);
    let texel = clamp(at, vec2<i32>(0), vec2<i32>(last));
    return far.heights.x + far.heights.y * f32(textureLoad(height_map, texel, 0).r);
}

// The height of the land at world XZ: the raster, between its samples.
fn height_at(xz: vec2<f32>) -> f32 {
    let g = clamp((xz - far.raster.xy) * far.raster.z, vec2<f32>(0.0), vec2<f32>(far.raster.w));
    let base = floor(g);
    let f = g - base;
    let at = vec2<i32>(base);
    let north = mix(sample_height(at), sample_height(at + vec2<i32>(1, 0)), f.x);
    let south = mix(sample_height(at + vec2<i32>(0, 1)), sample_height(at + vec2<i32>(1, 1)), f.x);
    return mix(north, south, f.y);
}

// A vertex of a level, where it stands in the world.
//
// `grid` is the vertex's place in its level, in cells from the level's
// middle (whole numbers); `xz` the same in the world.
fn ring_height(level: u32, grid: vec2<f32>, xz: vec2<f32>) -> f32 {
    let cell = far.levels[level].z;
    let fine = height_at(xz);
    // On the coarser grid a vertex at an odd place does not exist: the
    // surface there is the middle of an edge between two that do. Along
    // X or Z for a vertex odd in one, and along the cells' diagonal (from
    // +X, -Z to -X, +Z, as the meshes are cut) for one odd in both.
    let odd = abs(grid - 2.0 * round(grid * 0.5));
    var along = vec2<f32>(odd.x, -odd.y) * cell;
    if odd.x < 0.5 {
        along = vec2<f32>(0.0, odd.y) * cell;
    }
    let coarse = 0.5 * (height_at(xz - along) + height_at(xz + along));
    let from_edge = far.heights.z - max(abs(grid.x), abs(grid.y));
    let moved = 1.0 - clamp((from_edge - 1.0) / (far.heights.w - 1.0), 0.0, 1.0);
    return mix(fine, coarse, moved);
}

struct RingVertex {
    world: vec4<f32>,
    level: u32,
}

fn ring_vertex(vertex_in: Vertex) -> RingVertex {
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);
    let level = min(mesh_functions::get_tag(vertex_in.instance_index), LEVELS - 1u);
    // The mesh is in cells; a stored position may be off a whole number by
    // its packing.
    let grid = round(vertex.position.xz);
    let xz = far.levels[level].xy + grid * far.levels[level].z;
    var out: RingVertex;
    out.world = vec4<f32>(xz.x, ring_height(level, grid, xz), xz.y, 1.0);
    out.level = level;
    return out;
}

// Whether a place is left to nearer ground or to the level inside this
// one.
fn left_out(level: u32, xz: vec2<f32>) -> bool {
    if all(xz > far.hole.xy) && all(xz < far.hole.zw) {
        return true;
    }
    if level == 0u {
        return false;
    }
    let inner = far.levels[level - 1u];
    let reach = far.heights.z * inner.z;
    return all(abs(xz - inner.xy) < vec2<f32>(reach));
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let ring = ring_vertex(vertex_in);
    out.world_position = ring.world;
    out.position = position_world_to_clip(ring.world.xyz);
    out.world_normal = vec3<f32>(0.0, 1.0, 0.0);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index, ring.world);
    return out;
}

fn srgb_to_linear(colour: vec3<f32>) -> vec3<f32> {
    let low = colour / 12.92;
    let high = pow((colour + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, colour <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let world = in.world_position.xyz;
    let level = min(mesh_functions::get_tag(in.instance_index), LEVELS - 1u);
    // Where the rasters are sampled, 0 to 1 over the square. Taken before
    // anything is thrown away, so the mip is known on every pixel.
    let uv = (world.xz - far.raster.xy) * far.raster.z / far.raster.w;
    let albedo = srgb_to_linear(textureSample(colour_map, colour_sampler, uv).rgb);
    let slope = (textureSample(slope_map, colour_sampler, uv).rg * 2.0 - 1.0) / far.shade.x;
    if left_out(level, world.xz) {
        discard;
    }
    let N = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));

    var pbr = pbr_types::pbr_input_new();
    pbr.material.base_color = vec4<f32>(albedo, 1.0);
    pbr.material.perceptual_roughness = 0.95;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(0.35);
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = N;
    pbr.N = N;
    pbr.V = pbr_functions::calculate_view(in.world_position, false);
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;

    var color = pbr_functions::apply_pbr_lighting(pbr);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, color);
    return color;
}
