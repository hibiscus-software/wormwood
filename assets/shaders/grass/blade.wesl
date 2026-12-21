/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Builds one vertex of one blade: the recipe, then the shape. The main
// pass and the prepass / shadow pass both call `blade_vertex`, so their
// positions agree exactly.
//
// Shape: a quadratic Bezier from the root through a control point above it
// to the tip, which leans out along the blade's facing. The width runs
// across the blade, perpendicular to the lean, and tapers to a point.

import bevy_pbr::render::mesh_functions::get_world_from_local;
import super::bindings::{params, frame, heightfield, ground_map, ground_map_sampler};
import super::recipe::{blade_root, make_blade, terrain_at, Blade, PATCH_SIZE, KIND_LEAF};

struct BladeVertex {
    // World position of this vertex.
    position: vec3<f32>,
    // Face normal (one side; the fragment shader turns it towards the
    // viewer), the unit width axis and the unit direction along the blade.
    normal: vec3<f32>,
    width_axis: vec3<f32>,
    tangent: vec3<f32>,
    terrain_normal: vec3<f32>,
    // 0 at the root, 1 at the tip; -1 to 1 across.
    t: f32,
    side: f32,
    // Shading inputs (see `Blade`).
    kind: u32,
    dead: f32,
    tint: f32,
    dry_tip: f32,
    // Which strip of the blade atlas this blade shows (0 to 5).
    strip: f32,
    // Distance from the main camera to the root.
    distance: f32,
}

// Where the shape's control points sit.
struct Spine {
    root: vec3<f32>,
    control: vec3<f32>,
    tip: vec3<f32>,
}

fn bezier(s: Spine, t: f32) -> vec3<f32> {
    let u = 1.0 - t;
    return u * u * s.root + 2.0 * u * t * s.control + t * t * s.tip;
}

fn bezier_tangent(s: Spine, t: f32) -> vec3<f32> {
    return 2.0 * (1.0 - t) * (s.control - s.root) + 2.0 * t * (s.tip - s.control);
}

// Width at `t` as a share of the root width.
fn taper(kind: u32, t: f32) -> f32 {
    if kind == KIND_LEAF {
        // A broad leaf: narrow stalk, widest past the middle, pointed tip.
        return sin(3.14159265 * mix(0.12, 1.0, t)) * 1.25;
    }
    // Grass: nearly parallel, then drawn to a point.
    return 1.0 - t * t;
}

// The blade's spine at rest.
fn rest_spine(b: Blade, root: vec3<f32>, facing: vec3<f32>, height: f32) -> Spine {
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let rise = height * sqrt(max(1.0 - b.lean * b.lean, 0.0));
    let tip = root + facing * (b.lean * height) + up * rise;
    // A high control point bends the blade over near the tip; a low one
    // curves it from the base.
    let control = root + up * (rise * mix(0.5, 1.05, b.bend)) + facing * (b.lean * height * 0.15);
    return Spine(root, control, tip);
}

// `slot` is the vertex attribute (slot u, slot v, slot index), `along` is
// (t, side). `previous` evaluates the blade as it was last frame (motion
// vectors).
fn blade_vertex(slot: vec3<f32>, along: vec2<f32>, instance_index: u32, previous: bool) -> BladeVertex {
    let model = get_world_from_local(instance_index);
    let corner = model[3].xz;
    let cell_patch = vec2<u32>(round((corner - params.patch_origin) / PATCH_SIZE));
    let index = u32(slot.z);

    let root = blade_root(cell_patch, slot.xy, index, params.slots, params.patch_origin, params.seed);
    let map_uv = (root.xz - params.map_origin) * params.map_inv_size;
    let cell = textureSampleLevel(ground_map, ground_map_sampler, map_uv, 0.0);
    let b = make_blade(root, cell.r, cell.b, cell.a);

    let ground = terrain_at(
        heightfield,
        params.heightfield_side,
        params.heightfield_spacing,
        params.patch_origin,
        root.xz,
    );
    let base = vec3<f32>(root.xz.x, ground.height, root.xz.y);
    let distance = length(frame.camera.xyz - base);

    // Hidden blades (bare ground, out of range) collapse to their root.
    var size = select(0.0, 1.0, b.presence > 0.0);
    size *= 1.0 - smoothstep(params.far * 0.9, params.far, distance);

    let facing = vec3<f32>(cos(b.facing), 0.0, sin(b.facing));
    let width_axis = vec3<f32>(-facing.z, 0.0, facing.x);
    let spine = rest_spine(b, base, facing, b.height * size);

    let t = along.x;
    let side = along.y;
    let tangent = normalize(bezier_tangent(spine, max(t, 0.02)) + vec3<f32>(0.0, 1e-5, 0.0));
    let width = b.width * size * taper(b.kind, t);
    let position = bezier(spine, t) + width_axis * (side * 0.5 * width);

    var out: BladeVertex;
    out.position = position;
    out.normal = normalize(cross(width_axis, tangent));
    out.width_axis = width_axis;
    out.tangent = tangent;
    out.terrain_normal = ground.normal;
    out.t = t;
    out.side = side;
    out.kind = b.kind;
    out.dead = b.dead;
    out.tint = b.tint;
    out.dry_tip = b.dry_tip;
    out.strip = f32(root.hash.z % 6u);
    out.distance = distance;
    return out;
}
