/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The tuft recipe and the tuft's vertex. Mirror of
// `world::grass::tufts::recipe` (the Rust side is what the tests run):
// keep every constant and formula in step with it.
//
// `tuft_vertex` is called by the main pass and by the prepass / shadow
// pass, so their positions agree exactly.

import bevy_pbr::render::mesh_functions::get_world_from_local;
import super::hash::{pcg3d, unit};
import super::recipe::{place_slot, terrain_at};
import super::tuft_bindings::{params, frame, heightfield, ground_map, field, gusts, gust_sampler, pieces};
import super::super::wind::field::{gust_noise, gust_speed};

const TUFT_PATCH: f32 = 16.0;
const JITTER: f32 = 0.7;
const LEAST_COVER: f32 = 0.3;
const GROUP_CELL: f32 = 3.0;
const GROUP_SHARE: f32 = 0.28;
const STRAY_SHARE: f32 = 0.05;
const FIELD_TEXEL: f32 = 2.0;

const CLASS_TALL: u32 = 0u;
const CLASS_FLOWER: u32 = 1u;
const CLASS_LEAFY: u32 = 2u;

// The pieces, in the order of the buffer.
const KIND_LEAFY_GRASS: u32 = 0u;
const KIND_FINE_GRASS: u32 = 1u;
const KIND_BENT_GRASS: u32 = 2u;
const KIND_DRY_STEMS: u32 = 3u;
const KIND_SEED_STEMS: u32 = 4u;
const KIND_YELLOW_FLOWERS: u32 = 5u;
const KIND_TALL_WHOLE: u32 = 8u;
const KIND_TALL_LEFT: u32 = 9u;
const KIND_TALL_RIGHT: u32 = 10u;
const PIECES: u32 = 11u;

// Mirror of `world::grass::tufts::settings`.
const THIN_FROM: f32 = 0.2;
const THIN_LEAST: vec3<f32> = vec3<f32>(0.25, 0.4, 0.6);
const FADE_BAND: f32 = 0.15;
const REED_SCALE: f32 = 1.8;

// How large the model's pieces stand: tall, flowers, leafy.
const CLASS_SCALE: vec3<f32> = vec3<f32>(0.65, 0.55, 0.45);
// How stiffly each class stands against the wind, against a blade's 1:
// seeding stems and reed lean a quarter of their height in a 6 m/s
// breeze where a blade lies half over.
const CLASS_STIFFNESS: vec3<f32> = vec3<f32>(1.6, 1.3, 1.0);

struct TuftVertex {
    position: vec3<f32>,
    previous_position: vec3<f32>,
    normal: vec3<f32>,
    // xyz the tangent, w its handedness.
    tangent: vec4<f32>,
    terrain_normal: vec3<f32>,
    uv: vec2<f32>,
    layer: u32,
    kind: u32,
    sort: u32,
    // How far through its class's fade band the tuft is, 0 to 1.
    fade: f32,
    // -0.5 to 0.5; the dead share of the grass at the root.
    tint: f32,
    dead: f32,
    // 0 at the ground, 1 at the piece's top.
    up: f32,
    distance: f32,
}

fn seed_word(seed: u32) -> u32 {
    return seed * 0x9e3779b9u;
}

fn gone(at: vec2<f32>) -> TuftVertex {
    var out: TuftVertex;
    out.position = vec3<f32>(at.x, 0.0, at.y);
    out.previous_position = out.position;
    out.normal = vec3<f32>(0.0, 1.0, 0.0);
    out.tangent = vec4<f32>(1.0, 0.0, 0.0, 1.0);
    out.terrain_normal = vec3<f32>(0.0, 1.0, 0.0);
    out.fade = 1.0;
    return out;
}

// The share of a class's stand left at a distance.
fn thin(sort: u32, distance: f32) -> f32 {
    let t = clamp((distance / params.range[sort] - THIN_FROM) / (1.0 - THIN_FROM), 0.0, 1.0);
    return 1.0 - (1.0 - THIN_LEAST[sort]) * t;
}

// Speed (m/s) at which a tuft of stiffness 1 leans its top out by its
// whole height, and the furthest it leans, as the blades.
const WIND_FULL_LEAN: f32 = 9.0;
const MAX_LEAN: f32 = 0.8;
const FLUTTER: f32 = 0.05;

// Horizontal displacement of the top of a tuft, as a share of its height.
fn wind_push(stiffness: f32, phase: f32, xz: vec2<f32>, previous: bool) -> vec2<f32> {
    let wind = frame.wind;
    let offset = select(wind.gust_offset, wind.previous_gust_offset, previous);
    let time = select(wind.time, wind.previous_time, previous);
    let noise = gust_noise(gusts, gust_sampler, wind, xz, offset);
    let speed = gust_speed(wind, noise);
    let moving = smoothstep(0.3, 2.0, speed);
    let strong = smoothstep(4.0, 11.0, speed);
    let lean = speed / WIND_FULL_LEAN;
    let pressed = MAX_LEAN * (1.0 - exp(-lean * lean / stiffness / MAX_LEAN));
    let wave = 0.12 * (noise.y - 0.5) * 2.0 * moving * min(speed / 4.0, 1.0) / stiffness;
    let along = dot(xz, wind.direction) / 3.0;
    let rate = mix(0.5, 1.1, fract(phase * 7.31));
    let sway = 6.2831853 * (phase + rate * time - along);
    let tremble = 6.2831853 * (phase * 3.7 + rate * 3.4 * time - along);
    let strength = FLUTTER * (0.4 + noise.y) * moving * min(speed / 3.0, 2.0) / stiffness;
    let swing = mix(sin(sway), 0.6 * sin(tremble), strong) * strength;
    let side = mix(cos(sway * 1.37 + 1.1), 0.5 * cos(tremble * 1.21 + 0.4), strong) * strength * 0.4;
    let across = vec2<f32>(-wind.direction.y, wind.direction.x);
    return wind.direction * (clamp(pressed + wave, 0.0, MAX_LEAN) + swing) + across * side;
}

// A point `up` of the way to the top of a tuft `height` tall, bent by a
// push at the top: it goes over further the higher it is, and comes down
// as it goes over, so stems lean and do not stretch.
fn bend(local: vec3<f32>, up: f32, height: f32, push: vec2<f32>) -> vec3<f32> {
    let over = push * (up * up * height);
    let reach = min(length(push) * up, 0.95);
    let down = local.y * (1.0 - sqrt(1.0 - reach * reach));
    return local + vec3<f32>(over.x, -down, over.y);
}

// `slot` is the vertex attribute (slot u, slot v, slot index), `corner` is
// (corner of the piece, class + 4 for one card).
fn tuft_vertex(slot: vec3<f32>, corner: vec2<f32>, instance_index: u32, with_previous: bool) -> TuftVertex {
    let model = get_world_from_local(instance_index);
    let patch_corner = model[3].xz;
    let cell_patch = vec2<u32>(round((patch_corner - params.origin) / TUFT_PATCH));
    let tag = u32(corner.y);
    let sort = tag & 3u;
    let one_card = tag >= 4u;
    let index = u32(slot.z);
    let slots = params.slots[sort];
    let seed = seed_word(params.seed);

    // Where the slot is (Rust: `place`).
    let ph = pcg3d(vec3<u32>(cell_patch.x, cell_patch.y, seed ^ (0xb7e10000u + sort)));
    let placed = place_slot(slot.xy, ph.x & 7u, vec2<f32>(unit(ph.y), unit(ph.z)));
    let hash = pcg3d(vec3<u32>(cell_patch.x, cell_patch.y, (index | (sort << 24u)) ^ seed));
    let spacing = TUFT_PATCH / sqrt(f32(slots));
    let jitter = (vec2<f32>(unit(hash.x), unit(hash.y)) - 0.5) * JITTER * spacing;
    let xz = params.origin + (vec2<f32>(cell_patch) + placed) * TUFT_PATCH + jitter;
    let rank = (f32(index) + 0.5) / f32(slots);

    // Out of range, or thinned away: nothing more to work out.
    let range = params.range[sort];
    let flat_distance = length(frame.camera.xz - xz);
    if flat_distance >= range {
        return gone(xz);
    }

    // What stands there (Rust: `tuft`).
    let ground_last = vec2<f32>(f32(params.ground_side) - 1.0);
    let ground_at = vec2<u32>(clamp((xz - params.origin) * params.ground_texels_per_metre, vec2<f32>(0.0), ground_last));
    let cell = textureLoad(ground_map, ground_at, 0);
    let field_last = vec2<f32>(f32(params.field_side) - 1.0);
    let field_at = vec2<u32>(clamp((xz - params.origin) / FIELD_TEXEL, vec2<f32>(0.0), field_last));
    let shares = textureLoad(field, field_at, 0);
    // A reed bed: the tall grass is reed there, on bare mud and in the
    // shallows too.
    let reed = sort == CLASS_TALL && shares.a >= 0.5;
    if cell.r < LEAST_COVER && !reed {
        return gone(xz);
    }
    let h2 = pcg3d(hash);
    let h3 = pcg3d(h2);
    var share = shares[sort] * thin(sort, flat_distance);
    let group_cell = vec2<i32>(floor(xz / GROUP_CELL));
    let gh = pcg3d(vec3<u32>(bitcast<u32>(group_cell.x), bitcast<u32>(group_cell.y), seed ^ 0xf10e0003u));
    let grouped = unit(gh.x) < GROUP_SHARE;
    if sort == CLASS_FLOWER && !grouped {
        share *= STRAY_SHARE;
    }
    if rank >= share {
        return gone(xz);
    }
    let pick = unit(h2.x);
    var kind: u32;
    if sort == CLASS_TALL {
        kind = KIND_TALL_WHOLE;
        if pick >= 0.7 {
            kind = KIND_TALL_RIGHT;
        } else if pick >= 0.4 {
            kind = KIND_TALL_LEFT;
        }
    } else if sort == CLASS_FLOWER {
        var flower = h2.z % 3u;
        if grouped {
            flower = gh.y % 3u;
        }
        kind = KIND_DRY_STEMS;
        if unit(h2.y) < params.season[flower] {
            kind = KIND_YELLOW_FLOWERS + flower;
        }
    } else {
        let bent = 0.15 + 0.3 * cell.g;
        let p = pick * (0.85 + bent);
        kind = KIND_BENT_GRASS;
        if p < 0.30 {
            kind = KIND_LEAFY_GRASS;
        } else if p < 0.55 {
            kind = KIND_FINE_GRASS;
        } else if p < 0.70 {
            kind = KIND_DRY_STEMS;
        } else if p < 0.85 {
            kind = KIND_SEED_STEMS;
        }
    }
    // Far off the whole reed gives way to one of its halves, which are
    // a third of its triangles.
    if one_card && kind == KIND_TALL_WHOLE {
        kind = select(KIND_TALL_LEFT, KIND_TALL_RIGHT, pick >= 0.2);
    }
    let scale = CLASS_SCALE[sort] * (0.8 + 0.4 * unit(h3.x)) * select(1.0, REED_SCALE, reed);
    let yaw = 6.28318531 * unit(h3.y);
    let phase = unit(h3.z);

    // This corner of the piece, or nothing past the piece's end.
    let piece = pieces[kind * 2u];
    let size = pieces[kind * 2u + 1u];
    let count = u32(select(piece.y, piece.z, one_card));
    let c = u32(corner.x);
    if c >= count {
        return gone(xz);
    }
    let at = PIECES * 2u + (u32(piece.x) + c) * 3u;
    let v0 = pieces[at];
    let v1 = pieces[at + 1u];
    let v2 = pieces[at + 2u];

    let ground = terrain_at(heightfield, params.heightfield_side, params.heightfield_spacing, params.origin, xz);
    let base = vec3<f32>(xz.x, ground.height, xz.y);
    let distance = length(frame.camera.xyz - base);

    let turn = vec2<f32>(cos(yaw), sin(yaw));
    let local = vec3<f32>(
        turn.x * v0.x + turn.y * v0.z,
        v0.y,
        -turn.y * v0.x + turn.x * v0.z,
    ) * scale;
    let height = size.x * scale;
    let up = clamp(local.y / max(height, 1e-3), 0.0, 1.0);
    let stiffness = CLASS_STIFFNESS[sort];

    var out: TuftVertex;
    out.position = base + bend(local, up, height, wind_push(stiffness, phase, xz, false));
    out.previous_position = out.position;
    if with_previous {
        out.previous_position = base + bend(local, up, height, wind_push(stiffness, phase, xz, true));
    }
    out.normal = vec3<f32>(turn.x * v1.x + turn.y * v1.z, v1.y, -turn.y * v1.x + turn.x * v1.z);
    out.tangent = vec4<f32>(turn.x * v2.x + turn.y * v2.z, v2.y, -turn.y * v2.x + turn.x * v2.z, v2.w);
    out.terrain_normal = ground.normal;
    out.uv = vec2<f32>(v0.w, v1.w);
    out.layer = u32(piece.w);
    out.kind = kind;
    out.sort = sort;
    out.fade = smoothstep(1.0 - FADE_BAND, 1.0, flat_distance / range);
    out.tint = unit(h2.z) - 0.5;
    out.dead = cell.a;
    out.up = up;
    out.distance = distance;
    return out;
}

// Whether a pixel of a fading tuft is dropped: an ordered dither over the
// screen (interleaved gradient noise), so the stand thins out and does
// not pop.
fn faded(frag_coord: vec2<f32>, fade: f32) -> bool {
    let noise = fract(52.9829189 * fract(dot(frag_coord, vec2<f32>(0.06711056, 0.00583715))));
    return fade > noise;
}
