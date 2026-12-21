/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The blade recipe, evaluated per vertex while drawing. Mirror of
// `world::grass::generation::recipe` (the Rust side is what the tests run):
// keep every constant and formula in step with it.
//
// 1. `place_blade` then `pull_to_clump` (Rust: `blade_root`): the slot is
//    placed in its patch (per-patch symmetry and
//    offset), jittered, then pulled towards its clump (nearest point of a
//    jittered 0.3 m grid).
// 2. The caller reads the ground map at the root.
// 3. `make_blade`: every other attribute, from the blade's hashes, its
//    clump's and the ground.

import super::hash::{pcg3d, unit, unit3, units};

const PATCH_SIZE: f32 = 4.0;
const CLUMP_CELL: f32 = 0.3;
const CLUMP_PULL: f32 = 0.35;
const JITTER: f32 = 0.6;
const STALK_SHARE: f32 = 0.05;
const LEAF_SHARE: f32 = 0.03;
const COVERAGE_EDGE: f32 = 0.12;
// Farthest the clump pull moves a root (the nearest clump point is never
// more than 1.5 cells away).
const MAX_PULL: f32 = CLUMP_PULL * CLUMP_CELL * 1.5;

const KIND_GRASS: u32 = 0u;
const KIND_STALK: u32 = 1u;
const KIND_LEAF: u32 = 2u;

struct Root {
    xz: vec2<f32>,
    // Unit direction from the clump centre (zero at the centre).
    splay: vec2<f32>,
    hash: vec3<u32>,
    clump: vec3<u32>,
}

struct Blade {
    xz: vec2<f32>,
    kind: u32,
    height: f32,
    width: f32,
    lean: f32,
    facing: f32,
    bend: f32,
    stiffness: f32,
    phase: f32,
    dead: f32,
    tint: f32,
    dry_tip: f32,
    presence: f32,
}

fn seed_word(seed: u32) -> u32 {
    return seed * 0x9e3779b9u;
}

fn place_slot(slot: vec2<f32>, symmetry: u32, offset: vec2<f32>) -> vec2<f32> {
    var p = slot;
    if (symmetry & 4u) != 0u {
        p = p.yx;
    }
    if (symmetry & 1u) != 0u {
        p.x = 1.0 - p.x;
    }
    if (symmetry & 2u) != 0u {
        p.y = 1.0 - p.y;
    }
    return fract(p + offset);
}

// A slot placed in its patch and jittered, before the clump pull.
struct Placed {
    xz: vec2<f32>,
    hash: vec3<u32>,
}

fn place_blade(
    cell_patch: vec2<u32>,
    slot: vec2<f32>,
    index: u32,
    slots: u32,
    origin: vec2<f32>,
    seed: u32,
) -> Placed {
    let ph = pcg3d(vec3<u32>(cell_patch.x, cell_patch.y, seed_word(seed) ^ 0xa5a50001u));
    let placed = place_slot(slot, ph.x & 7u, vec2<f32>(unit(ph.y), unit(ph.z)));
    let hash = pcg3d(vec3<u32>(cell_patch.x, cell_patch.y, index ^ seed_word(seed)));
    let spacing = PATCH_SIZE / sqrt(f32(slots));
    let jitter = (vec2<f32>(unit(hash.x), unit(hash.y)) - 0.5) * JITTER * spacing;
    return Placed(origin + (vec2<f32>(cell_patch) + placed) * PATCH_SIZE + jitter, hash);
}

// The clump pull (Rust: the second half of `blade_root`).
fn pull_to_clump(placed: Placed, seed: u32) -> Root {
    let xz = placed.xz;
    let hash = placed.hash;

    let cell = vec2<i32>(floor(xz / CLUMP_CELL));
    var best_d = 3.0e38;
    var centre = vec2<f32>(0.0);
    var clump = vec3<u32>(0u);
    for (var dz = -1; dz <= 1; dz++) {
        for (var dx = -1; dx <= 1; dx++) {
            let c = cell + vec2<i32>(dx, dz);
            let h = pcg3d(vec3<u32>(bitcast<u32>(c.x), bitcast<u32>(c.y), seed_word(seed) ^ 0x5a5a0002u));
            let point = (vec2<f32>(c) + 0.15 + 0.7 * vec2<f32>(unit(h.x), unit(h.y))) * CLUMP_CELL;
            let d = dot(point - xz, point - xz);
            if d < best_d {
                best_d = d;
                centre = point;
                clump = pcg3d(h);
            }
        }
    }
    let pulled = mix(xz, centre, CLUMP_PULL * unit(hash.z));
    let away = pulled - centre;
    var splay = vec2<f32>(0.0);
    if dot(away, away) > 1e-8 {
        splay = normalize(away);
    }
    return Root(pulled, splay, hash, clump);
}

// Ground at the root: coverage, trampled and dead share (ground map R, B, A).
fn make_blade(root: Root, coverage: f32, trampled: f32, ground_dead: f32) -> Blade {
    let h2 = unit3(root.hash);
    let w3 = pcg3d(pcg3d(root.hash));
    let h3 = units(w3);
    let w4 = pcg3d(w3);
    let h4 = units(w4);
    let h5 = unit3(w4);
    let clump = units(root.clump);

    var kind = KIND_GRASS;
    if h2.x < STALK_SHARE {
        kind = KIND_STALK;
    } else if h2.x < STALK_SHARE + LEAF_SHARE {
        kind = KIND_LEAF;
    }

    let dead_share = clamp(0.75 * ground_dead + 0.4 * (clump.y - 0.5), 0.0, 1.0);
    var dead = h4.z < dead_share;
    if kind == KIND_STALK {
        dead = h4.z < max(dead_share, 0.7);
    } else if kind == KIND_LEAF {
        dead = h4.z < dead_share * 0.6;
    }
    let dead_f = select(0.0, 1.0, dead);

    let presence = smoothstep(0.0, COVERAGE_EDGE, coverage - h5.z);
    let shrink = (0.45 + 0.55 * presence) * (1.0 - 0.4 * trampled);

    var height: f32;
    var width: f32;
    var lean: f32;
    var stiffness: f32;
    if kind == KIND_GRASS {
        let size = clump.x + (h2.y - clump.x) * 0.6;
        height = (0.05 + 0.10 * size) * shrink;
        width = (0.004 + 0.004 * h2.z) * mix(1.0, 0.8, dead_f);
        lean = 0.15 + 0.4 * h3.x + 0.15 * dead_f;
        stiffness = 0.45 + 0.4 * h4.x + 0.15 * dead_f;
    } else if kind == KIND_STALK {
        height = (0.18 + 0.12 * h2.y) * shrink;
        width = 0.0015 + 0.001 * h2.z;
        lean = 0.05 + 0.15 * h3.x;
        stiffness = 0.65 + 0.25 * h4.x;
    } else {
        height = (0.04 + 0.06 * h2.y) * shrink;
        width = 0.010 + 0.008 * h2.z;
        lean = 0.5 + 0.3 * h3.x;
        stiffness = 0.8;
    }
    lean = min(lean + 0.6 * trampled, 0.95);

    let twist = (h3.y - 0.5) * 6.28318531;
    var facing = twist;
    if kind != KIND_STALK && any(root.splay != vec2<f32>(0.0)) {
        facing = atan2(root.splay.y, root.splay.x) + twist * 0.4;
    }

    var dry_tip = 0.0;
    if kind == KIND_GRASS && !dead {
        dry_tip = smoothstep(0.3, 1.0, h5.y);
    }

    return Blade(
        root.xz,
        kind,
        height,
        width,
        lean,
        facing,
        0.3 + 0.5 * h3.z,
        stiffness,
        h4.y,
        dead_f,
        0.6 * (h5.x - 0.5) + 0.4 * (clump.z - 0.5),
        dry_tip,
        presence,
    );
}

// Terrain height at world XZ from the R32Float heightfield, with the same
// triangle split as `Heightmap::height_at` (diagonal from (x0, z1) to
// (x1, z0)). Also returns the triangle's normal.
struct Ground {
    height: f32,
    normal: vec3<f32>,
}

fn terrain_at(
    heightfield: texture_2d<f32>,
    side: u32,
    spacing: f32,
    origin: vec2<f32>,
    xz: vec2<f32>,
) -> Ground {
    let last = f32(side - 1u);
    let g = clamp((xz - origin) / spacing, vec2<f32>(0.0), vec2<f32>(last));
    let cell = min(vec2<u32>(floor(g)), vec2<u32>(side - 2u));
    let f = g - vec2<f32>(cell);
    let h00 = textureLoad(heightfield, cell, 0).r;
    let h01 = textureLoad(heightfield, cell + vec2<u32>(1u, 0u), 0).r;
    let h10 = textureLoad(heightfield, cell + vec2<u32>(0u, 1u), 0).r;
    let h11 = textureLoad(heightfield, cell + vec2<u32>(1u, 1u), 0).r;
    var height: f32;
    var dx: f32;
    var dz: f32;
    if f.x + f.y <= 1.0 {
        height = h00 + f.x * (h01 - h00) + f.y * (h10 - h00);
        dx = h01 - h00;
        dz = h10 - h00;
    } else {
        height = h11 + (1.0 - f.x) * (h10 - h11) + (1.0 - f.y) * (h01 - h11);
        dx = h11 - h10;
        dz = h11 - h01;
    }
    let normal = normalize(vec3<f32>(-dx / spacing, 1.0, -dz / spacing));
    return Ground(height, normal);
}
