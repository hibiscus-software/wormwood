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
//
// Wind moves the tip and the control point, never the root, and keeps
// their distances from the root, so blades bend instead of stretching or
// sliding. Everything scales with the local wind speed from the gust field:
//
// - lean: grows with the square of the speed (drag) over the blade's
//   stiffness and saturates softly, so a gale presses the blades flat;
// - rolling waves: the gust field's fine layer, travelling with the wind,
//   deepens and eases the lean in a breeze, and the gust fronts sweep
//   across as broad waves of deeper lean;
// - flutter: each blade sways at its own phase. A slow sway in light wind
//   gives way to a fast, small tremble in strong wind. Two oscillators of
//   fixed rate are cross-faded by speed, because changing one oscillator's
//   rate would make its phase jump.
//
// In calm air the blades are nearly still.

import bevy_pbr::render::mesh_functions::get_world_from_local;
import super::bindings::{params, frame, heightfield, ground_map, ground_map_sampler, gusts, gust_sampler};
import super::super::wind::field::{gust_noise, gust_speed};
import super::recipe::{place_blade, pull_to_clump, make_blade, terrain_at, Blade, PATCH_SIZE, KIND_LEAF, MAX_PULL};
import super::lod::{density_fraction, presence, widen};

struct BladeVertex {
    // World position of this vertex, now and (when asked for) last frame.
    position: vec3<f32>,
    previous_position: vec3<f32>,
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

// How far a blade of stiffness 1 sags under a full film of water, as a
// share of the way from its own lean to lying flat.
const WET_DROOP: f32 = 0.2;

// The blade's spine at rest. Water on the blade weighs it down: it leans
// further and bends from lower, the limp ones most.
fn rest_spine(b: Blade, root: vec3<f32>, facing: vec3<f32>, height: f32) -> Spine {
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let droop = min(WET_DROOP * frame.water.y / max(b.stiffness, 0.4), 0.6);
    let lean = mix(b.lean, MAX_LEAN, droop);
    let rise = height * sqrt(max(1.0 - lean * lean, 0.0));
    let tip = root + facing * (lean * height) + up * rise;
    // A high control point bends the blade over near the tip; a low one
    // curves it from the base.
    let bend = b.bend * (1.0 - droop);
    let control = root + up * (rise * mix(0.5, 1.05, bend)) + facing * (lean * height * 0.15);
    return Spine(root, control, tip);
}

// Narrowest blade root, in pixels of the main camera.
const MIN_PIXELS: f32 = 1.0;

// Speed (m/s) at which a blade of stiffness 1 leans its tip out by its
// whole height (before the soft limit).
const WIND_FULL_LEAN: f32 = 9.0;
// Furthest lean, as a share of the height: pressed flat.
const MAX_LEAN: f32 = 0.93;
// Rolling waves: lean change across the fine layer in a breeze.
const WAVE: f32 = 0.18;
// Flutter: sway as a share of the height; slow sway and fast tremble rates
// in Hz (each blade picks its own within the range).
const FLUTTER: f32 = 0.06;
const SWAY_RATE: vec2<f32> = vec2<f32>(0.6, 1.3);
const TREMBLE_RATE: vec2<f32> = vec2<f32>(2.8, 4.8);
// Phase waves in the flutter: metres per cycle along the wind.
const FLUTTER_WAVELENGTH: f32 = 3.0;

// Horizontal tip displacement from the wind, as a share of the blade's
// height.
fn wind_push(b: Blade, xz: vec2<f32>, previous: bool) -> vec2<f32> {
    let wind = frame.wind;
    let offset = select(wind.gust_offset, wind.previous_gust_offset, previous);
    let time = select(wind.time, wind.previous_time, previous);
    let noise = gust_noise(gusts, gust_sampler, wind, xz, offset);
    let speed = gust_speed(wind, noise);
    let stiffness = max(b.stiffness, 0.2);
    // 0 in calm air, 1 from a light breeze up.
    let moving = smoothstep(0.3, 2.0, speed);
    // 0 below a fresh breeze, 1 in a gale.
    let strong = smoothstep(4.0, 11.0, speed);

    // Drag: steady lean downwind, soft-limited so strong wind presses the
    // blades flat without a kink.
    let lean = speed / WIND_FULL_LEAN;
    let drag = lean * lean / stiffness;
    let pressed = MAX_LEAN * (1.0 - exp(-drag / MAX_LEAN));

    // Rolling waves from the fine layer, strongest in a breeze; flattened
    // blades have little room left to roll.
    let wave = WAVE * (noise.y - 0.5) * 2.0 * moving * min(speed / 4.0, 1.0)
        * (1.0 - 0.7 * strong) / stiffness;
    let push = clamp(pressed + wave, 0.0, MAX_LEAN);

    // Flutter about that lean, phase travelling with the wind: slow sway
    // fading into fast tremble as the wind rises.
    let along = dot(xz, wind.direction) / FLUTTER_WAVELENGTH;
    let pick = fract(b.phase * 7.31);
    let sway_phase = 6.2831853 * (b.phase + mix(SWAY_RATE.x, SWAY_RATE.y, pick) * time - along);
    let tremble_phase = 6.2831853 * (b.phase * 3.7 + mix(TREMBLE_RATE.x, TREMBLE_RATE.y, pick) * time - along);
    let strength = FLUTTER * (0.4 + noise.y) * moving * min(speed / 3.0, 2.0) / stiffness;
    let swing = mix(sin(sway_phase), 0.6 * sin(tremble_phase), strong) * strength;
    let sway = mix(cos(sway_phase * 1.37 + 1.1), 0.5 * cos(tremble_phase * 1.21 + 0.4), strong)
        * strength * 0.35;

    let across = vec2<f32>(-wind.direction.y, wind.direction.x);
    return wind.direction * (push + swing) + across * sway;
}

// Horizontal tip displacement away from the player's feet, as a share of
// the blade's height: full inside a third of the radius, none outside it,
// and none once the feet are well off the ground (jumping, flying).
fn body_push(xz: vec2<f32>, ground_height: f32, body: vec4<f32>) -> vec2<f32> {
    if body.w <= 0.0 {
        return vec2<f32>(0.0);
    }
    let away = xz - body.xz;
    let reach = length(away);
    let near = 1.0 - smoothstep(body.w * 0.3, body.w, reach);
    let low = 1.0 - smoothstep(0.15, 0.6, abs(body.y - ground_height));
    return away / max(reach, 1e-3) * (0.9 * near * low);
}

// Moves `point` horizontally by `push` (metres) and puts it back at its
// distance from the root, above the root.
fn bend_point(root: vec3<f32>, point: vec3<f32>, push: vec2<f32>) -> vec3<f32> {
    let reach = length(point - root);
    var moved = point + vec3<f32>(push.x, 0.0, push.y) - root;
    moved.y = max(moved.y, reach * 0.08);
    return root + normalize(moved + vec3<f32>(0.0, 1e-6, 0.0)) * reach;
}

fn wind_spine(rest: Spine, push: vec2<f32>, height: f32) -> Spine {
    let tip = bend_point(rest.root, rest.tip, push * height);
    let control = bend_point(rest.root, rest.control, push * height * 0.55);
    return Spine(rest.root, control, tip);
}

// `slot` is the vertex attribute (slot u, slot v, slot index), `along` is
// (t, side). `with_previous` also places the vertex as it was last frame
// (motion vectors); only the wind differs, so the recipe runs once.
fn blade_vertex(slot: vec3<f32>, along: vec2<f32>, instance_index: u32, with_previous: bool) -> BladeVertex {
    let model = get_world_from_local(instance_index);
    let corner = model[3].xz;
    let cell_patch = vec2<u32>(round((corner - params.patch_origin) / PATCH_SIZE));
    let index = u32(slot.z);
    let rank = (f32(index) + 0.5) / f32(params.slots);

    let placed = place_blade(cell_patch, slot.xy, index, params.slots, params.patch_origin, params.seed);

    // Most slots of a far patch are thinned out. The clump pull moves a
    // root by at most MAX_PULL and height only adds distance, so this is a
    // lower bound on the distance: if the blade is gone even there, skip
    // the rest of the recipe and collapse it.
    let nearest = max(length(frame.camera.xz - placed.xz) - MAX_PULL, 0.0);
    if presence(rank, density_fraction(nearest, params.near, params.far)) <= 0.0 {
        var gone: BladeVertex;
        gone.position = vec3<f32>(placed.xz.x, 0.0, placed.xz.y);
        gone.previous_position = gone.position;
        gone.normal = vec3<f32>(0.0, 1.0, 0.0);
        gone.width_axis = vec3<f32>(1.0, 0.0, 0.0);
        gone.tangent = vec3<f32>(0.0, 1.0, 0.0);
        gone.terrain_normal = vec3<f32>(0.0, 1.0, 0.0);
        return gone;
    }

    let root = pull_to_clump(placed, params.seed);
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

    // Thinning with distance: a blade is drawn while the share of slots
    // drawn there exceeds its rank, growing in over a band so nothing pops.
    // The survivors widen to keep the cover.
    let fraction = density_fraction(distance, params.near, params.far);

    // Hidden blades (bare ground, thinned out) collapse to their root.
    let size = select(0.0, 1.0, b.presence > 0.0) * presence(rank, fraction);

    let facing = vec3<f32>(cos(b.facing), 0.0, sin(b.facing));
    let width_axis = vec3<f32>(-facing.z, 0.0, facing.x);
    let height = b.height * size;
    let rest = rest_spine(b, base, facing, height);
    let pushed = body_push(root.xz, ground.height, frame.body);
    let spine = wind_spine(rest, wind_push(b, root.xz, false) + pushed, height);

    let t = along.x;
    let side = along.y;
    let tangent = normalize(bezier_tangent(spine, max(t, 0.02)) + vec3<f32>(0.0, 1e-5, 0.0));
    // Never thinner than about a pixel at the root: sub-pixel blades alias
    // and crawl as they sway, and TAA cannot settle them.
    let min_width = MIN_PIXELS * distance * frame.camera.w;
    let width = max(b.width * widen(fraction), min_width) * size * taper(b.kind, t);
    let across = width_axis * (side * 0.5 * width);

    var out: BladeVertex;
    out.position = bezier(spine, t) + across;
    out.previous_position = out.position;
    if with_previous {
        let pushed_before = body_push(root.xz, ground.height, frame.previous_body);
        let before = wind_spine(rest, wind_push(b, root.xz, true) + pushed_before, height);
        out.previous_position = bezier(before, t) + across;
    }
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
