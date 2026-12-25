/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The ground: its PBR sets (the layers of three texture arrays; see
// `world::terrain::ground::textures::SETS`) blended through the ground map
// and the surface maps, lit by Bevy's PBR functions like every other
// surface.
//
// - Every place has a weight for each layer (`layer_weights`); the `SLOTS`
//   heaviest are sampled and the rest dropped, so the cost does not grow
//   with the number of sets.
// - Every set is sampled with hexagonal stochastic tiling (three randomly
//   offset taps on a triangle grid), so the 1.3 m to 4 m scans never show
//   a repeat, from the air or along a straight road.
// - Sets blend by their weights, sharpened with their heights, so mud
//   settles into the hollows of the soil and turf, and gravel into the
//   cracks of asphalt, instead of cross-fading.
// - Parallax occlusion on the heaviest set gives relief at eye level,
//   within `parallax_distance`.
// - The land's own floors (needle sand, leaf litter, field soil, the sand
//   of yards and bars) come from the floor map and take the place of bare
//   soil. Roads come from the road map (`roads_over`): asphalt with a
//   ragged edge and patched stretches, shoulders from gravel through
//   gravelly sand to the verge, tracks as two wheel strips, footpaths as
//   one worn strip that comes and goes.
// - A macro variation of brightness and hue over tens of metres breaks up
//   large areas.
// - Water (`world::terrain::SurfaceWater`, from `weather::wetness`): the
//   soak darkens the ground by how porous each set is, most in the
//   hollows, and the film that stands on soaked ground makes it shine, so
//   it picks up the sky.
// - Puddles: where the water level is above the bed of the puddle map
//   (`ground::puddles`) plus the surface's own relief, the ground is under
//   water. The water is flat and smooth and reflects the sky, shows the
//   ground through its shallows and its own murk where it is deep, carries
//   the rings of the rain (`weather/ripples.wesl`) and ripples in the wind;
//   the rim it wets is mud.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_view_bindings::{view, globals};
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import super::super::grass::canopy::canopy_albedo;
import super::super::weather::ripples::ripple_slope;

// Layers of the texture arrays, and how many of them a pixel samples.
const LAYERS: u32 = 16u;
const SLOTS: u32 = 4u;
const LAYER_TURF: u32 = 0u;
const LAYER_SOIL: u32 = 1u;
const LAYER_MUD: u32 = 2u;
const LAYER_ASPHALT_MAIN: u32 = 3u;
const LAYER_ASPHALT_STREET: u32 = 4u;
const LAYER_TARRED: u32 = 5u;
const LAYER_GRAVEL: u32 = 6u;
const LAYER_SAND: u32 = 7u;
const LAYER_TRACK_DRY: u32 = 8u;
const LAYER_TRACK_WET: u32 = 9u;
const LAYER_PINE_FLOOR: u32 = 10u;
const LAYER_PATH: u32 = 11u;
const LAYER_MIXED_FLOOR: u32 = 12u;
const LAYER_LEAVES: u32 = 13u;
const LAYER_FIELD: u32 = 14u;

// The kinds of road in the road map's R (`world::map::RoadKind`).
const ROAD_NONE: u32 = 0u;
const ROAD_ASPHALT_MAIN: u32 = 1u;
const ROAD_ASPHALT_STREET: u32 = 2u;
const ROAD_DIRT: u32 = 3u;
const ROAD_SAND: u32 = 4u;
const ROAD_FOOTPATH: u32 = 5u;
// The road map's G: its value on the carriageway's edge and its steps a
// metre (`world::map::roads`).
const ROAD_EDGE: f32 = 128.0;
const ROAD_EDGE_STEPS: f32 = 63.5;
// The wheel strips of a track and the worn strip of a footpath, metres
// (`world::map::roads::{CROWN, STRIP_OUTER, PATH_STRIP}`).
const CROWN: vec2<f32> = vec2<f32>(0.42, 0.55);
const STRIP_OUTER: vec2<f32> = vec2<f32>(1.0, 1.2);
const PATH_STRIP: vec2<f32> = vec2<f32>(0.12, 0.38);
// A dirt track turns to mud round this wetness (`roads::TRACK_MUD`).
const TRACK_MUD: f32 = 0.6;
// How far in from the raster's edge the asphalt breaks off, metres.
const RAGGED_EDGE: vec2<f32> = vec2<f32>(0.05, 0.15);

struct GroundParams {
    // Per layer: x metres a repeat covers, y relief in metres, z albedo
    // soaked against dry, w how much of a film of water stands on it.
    layers: array<vec4<f32>, 16>,
    map_origin: vec2<f32>,
    map_inv_size: f32,
    parallax_distance: f32,
    grass_fade_start: f32,
    grass_fade_end: f32,
    // Texels a side of the road map; 0 where there are no surface maps.
    road_texels: f32,
    // x: the soak, 0 (dry) to 1 (soaked). y: the film on top, 0 to 1.
    // z: the level of the standing water, 0 to 1. w: how thickly rain
    // falls on it, 0 to 1.
    water: vec4<f32>,
    // xy: the unit direction the wind blows towards. z: its speed, m/s.
    wind: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> ground: GroundParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ground_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var ground_map_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var albedo_maps: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var surface_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var normal_maps: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var pack_maps: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var puddle_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var road_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var floor_map: texture_2d<f32>;
// The water beside the ground (`world::water::shore`): R the height of
// its surface, G how near it is, B its speed in m/s, A 1 for the brook.
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var shore_map: texture_2d<f32>;

// What the ground map would say on the apron round a map: thick turf,
// barely damp, untrodden, half dead (coverage, wetness, trampled, dead).
const APRON_CELL: vec4<f32> = vec4<f32>(0.85, 0.12, 0.0, 0.5);

// Hex cells per texture repeat (larger: more, smaller cells).
const HEX_DENSITY: f32 = 1.6;
// Sharpness of the hex-tap blend: higher keeps more of one tap's detail.
const HEX_SHARPNESS: f32 = 5.0;
// Height influence and transition width of the set blend.
const HEIGHT_BLEND: f32 = 0.6;
const HEIGHT_BAND: f32 = 0.3;
const PARALLAX_MAX_STEPS: f32 = 12.0;
// Roughness of ground under a film of water.
const FILM_ROUGHNESS: f32 = 0.45;
// Depth of the water, metres, where the level is a whole unit above the
// bed.
const PUDDLE_DEPTH: f32 = 0.06;
// How far the surface's relief moves the bed, in units of the level: the
// waterline runs round the clods.
const PUDDLE_RELIEF: f32 = 0.12;
// The rim above the water that it keeps wet and muddy, in units of the
// level.
const PUDDLE_SHORE: f32 = 0.16;
// The river and the brook keep the ground wet and dark this far above
// their waterline, metres; the band is nowhere quite that high, and its
// top wanders.
const WATERLINE_BAND: f32 = 0.3;
// Muddy water: what it scatters back, and how fast it hides its bed, 1/m.
const MURK_ALBEDO: vec3<f32> = vec3<f32>(0.085, 0.075, 0.06);
const MURK_PER_METRE: f32 = 45.0;
// Roughness of still water, and of water under rain too far off for its
// rings to show.
const WATER_ROUGHNESS: f32 = 0.035;
const RAINED_ROUGHNESS: f32 = 0.16;
// Steepest slope of the wind's ripples (in a strong breeze).
const WAVELET_SLOPE: f32 = 0.16;

// The slope of the water (rise per metre along X and Z) from the wind:
// three trains of capillary-gravity waves a few centimetres long, fanned
// about the wind's direction, each at its own phase speed, in patches
// that run with the wind (cat's paws).
fn wavelet_slope(xz: vec2<f32>, time: f32) -> vec2<f32> {
    let strength = smoothstep(1.0, 7.0, ground.wind.z);
    if strength <= 0.0 {
        return vec2<f32>(0.0);
    }
    let along = ground.wind.xy;
    let across = vec2<f32>(-along.y, along.x);
    let paws = value_noise((xz - along * (0.5 * ground.wind.z * time)) / 0.8);
    let amplitude = WAVELET_SLOPE * strength * (0.25 + 0.75 * paws);
    // Direction (as a turn from the wind), wavelength (m), speed (m/s), share.
    var slope = vec2<f32>(0.0);
    let d0 = normalize(along - 0.45 * across);
    slope += d0 * (0.45 * cos(6.2831853 / 0.07 * (dot(xz, d0) - 0.23 * time)));
    let d1 = normalize(along + 0.12 * across);
    slope += d1 * (0.35 * cos(6.2831853 / 0.13 * (dot(xz, d1) - 0.45 * time)));
    let d2 = normalize(along + 0.6 * across);
    slope += d2 * (0.2 * cos(6.2831853 / 0.21 * (dot(xz, d2) - 0.57 * time)));
    return slope * amplitude;
}

// Integer hash (PCG-style) of a 2D lattice point, to [0, 1)^2.
fn hash2(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<u32>(bitcast<u32>(i32(p.x)), bitcast<u32>(i32(p.y)));
    var h = q.x * 1664525u + q.y * 1013904223u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    let a = h ^ (h >> 16u);
    let b = (a * 747796405u + 2891336453u);
    return vec2<f32>(f32(a & 0xffffu), f32(b >> 16u)) / 65536.0;
}

// Smooth value noise in [0, 1].
fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i).x;
    let b = hash2(i + vec2(1.0, 0.0)).x;
    let c = hash2(i + vec2(0.0, 1.0)).x;
    let d = hash2(i + vec2(1.0, 1.0)).x;
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// The three taps of hexagonal tiling at `uv`: offsets per triangle-grid
// vertex and barycentric weights (Mikkelsen 2022, "Practical Real-Time
// Hex-Tiling").
struct HexTaps {
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    uv2: vec2<f32>,
    w: vec3<f32>,
}

fn hex_taps(uv: vec2<f32>) -> HexTaps {
    let skewed = mat2x2<f32>(1.0, -0.57735027, 0.0, 1.15470054) * (uv * HEX_DENSITY * 3.4641016);
    let base = floor(skewed);
    var t = vec3<f32>(fract(skewed), 0.0);
    t.z = 1.0 - t.x - t.y;
    let s = step(0.0, -t.z);
    let s2 = 2.0 * s - 1.0;
    var out: HexTaps;
    out.w = vec3<f32>(-t.z * s2, s - t.y * s2, s - t.x * s2);
    out.uv0 = uv + hash2(base + vec2<f32>(s, s));
    out.uv1 = uv + hash2(base + vec2<f32>(s, 1.0 - s));
    out.uv2 = uv + hash2(base + vec2<f32>(1.0 - s, s));
    return out;
}

// Tap weights sharpened by the taps' heights, so the higher material wins at
// cell borders instead of ghosting.
fn tap_weights(w: vec3<f32>, h: vec3<f32>) -> vec3<f32> {
    let sharpened = pow(max(w, vec3(0.0)), vec3(HEX_SHARPNESS)) * (vec3(0.2) + h);
    return sharpened / max(sharpened.x + sharpened.y + sharpened.z, 1e-6);
}

struct Grad {
    dx: vec2<f32>,
    dy: vec2<f32>,
}

// The screen-space derivatives of the world XZ, in the UVs of a layer.
fn layer_grad(layer: u32, dxz: vec2<f32>, dyz: vec2<f32>) -> Grad {
    let tile = ground.layers[layer].x;
    return Grad(dxz / tile, dyz / tile);
}

// Blended height (0 bottom, 1 top) of one layer at world XZ.
fn set_height(layer: u32, xz: vec2<f32>, g: Grad) -> f32 {
    let taps = hex_taps(xz / ground.layers[layer].x);
    let h = vec3<f32>(
        textureSampleGrad(pack_maps, surface_sampler, taps.uv0, layer, g.dx, g.dy).b,
        textureSampleGrad(pack_maps, surface_sampler, taps.uv1, layer, g.dx, g.dy).b,
        textureSampleGrad(pack_maps, surface_sampler, taps.uv2, layer, g.dx, g.dy).b,
    );
    return dot(tap_weights(taps.w, h), h);
}

struct SetSample {
    albedo: vec3<f32>,
    // Tangent-space normal X, Y (Z rebuilt after blending).
    normal: vec2<f32>,
    roughness: f32,
    occlusion: f32,
    height: f32,
}

fn sample_set(layer: u32, xz: vec2<f32>, g: Grad) -> SetSample {
    let taps = hex_taps(xz / ground.layers[layer].x);
    let p0 = textureSampleGrad(pack_maps, surface_sampler, taps.uv0, layer, g.dx, g.dy).rgb;
    let p1 = textureSampleGrad(pack_maps, surface_sampler, taps.uv1, layer, g.dx, g.dy).rgb;
    let p2 = textureSampleGrad(pack_maps, surface_sampler, taps.uv2, layer, g.dx, g.dy).rgb;
    let w = tap_weights(taps.w, vec3(p0.b, p1.b, p2.b));
    var out: SetSample;
    out.albedo = w.x * textureSampleGrad(albedo_maps, surface_sampler, taps.uv0, layer, g.dx, g.dy).rgb
        + w.y * textureSampleGrad(albedo_maps, surface_sampler, taps.uv1, layer, g.dx, g.dy).rgb
        + w.z * textureSampleGrad(albedo_maps, surface_sampler, taps.uv2, layer, g.dx, g.dy).rgb;
    out.normal = w.x * textureSampleGrad(normal_maps, surface_sampler, taps.uv0, layer, g.dx, g.dy).rg
        + w.y * textureSampleGrad(normal_maps, surface_sampler, taps.uv1, layer, g.dx, g.dy).rg
        + w.z * textureSampleGrad(normal_maps, surface_sampler, taps.uv2, layer, g.dx, g.dy).rg;
    out.normal = out.normal * 2.0 - 1.0;
    let packed = w.x * p0 + w.y * p1 + w.z * p2;
    out.roughness = packed.r;
    out.occlusion = packed.g;
    out.height = packed.b;
    return out;
}

// The forest floors' scans are two to three times as bright as the turf
// and the soil they lie among (dry sand, sunlit leaves). Under the trees
// in October the litter is damp and dark: each is brought down to the
// ground round it. Where a road has laid the ground bare (`bare`) the set
// is as scanned: the forest track is pale sand.
fn layer_tint(layer: u32, bare: f32) -> vec3<f32> {
    var tint = vec3<f32>(1.0);
    switch layer {
        case LAYER_PINE_FLOOR: { tint = vec3<f32>(0.52, 0.56, 0.56); }
        case LAYER_MIXED_FLOOR: { tint = vec3<f32>(0.34, 0.4, 0.46); }
        case LAYER_LEAVES: { tint = vec3<f32>(0.7, 0.85, 0.95); }
        default: {}
    }
    return mix(tint, vec3<f32>(1.0), bare);
}

// Set weights (turf, soil, mud) from the ground map before height blending.
fn base_weights(cell: vec4<f32>) -> vec3<f32> {
    let mud = smoothstep(0.55, 0.9, cell.g);
    let turf = smoothstep(0.1, 0.85, cell.r) * (1.0 - mud);
    let soil = max(1.0 - turf - mud, 0.0);
    return vec3<f32>(turf, soil, mud);
}

// What the road map says at a place.
struct Road {
    kind: u32,
    // Metres inside the carriageway's edge; negative outside, to 2 m.
    inside: f32,
    // The gravel shoulder, 0 to 1.
    shoulder: f32,
    // How far its asphalt is a side street's, 0 (a main road's) to 1.
    street: f32,
    // How far it has broken up towards its end, 0 to 1.
    broken: f32,
    // How far a dead end has gone altogether, the dirt under its asphalt
    // too, 0 to 1.
    gone: f32,
}

// The kind in the road map's first byte, and the street's share of the
// asphalt in the bits above it (`map::roads::STREET_STEPS`).
const KIND_BITS: u32 = 7u;
const STREET_STEPS: f32 = 31.0;

fn road_at(map_uv: vec2<f32>, off_map: bool) -> Road {
    var road = Road(ROAD_NONE, -2.0, 0.0, 0.0, 0.0, 0.0);
    if off_map || ground.road_texels < 1.0 {
        return road;
    }
    // The kind is a number: read from the texel the point is in.
    let texel = vec2<i32>(clamp(map_uv * ground.road_texels, vec2(0.0), vec2(ground.road_texels - 1.0)));
    road.kind = u32(textureLoad(road_map, texel, 0).r * 255.0 + 0.5) & KIND_BITS;
    if road.kind == ROAD_NONE {
        return road;
    }
    let near = textureSampleLevel(road_map, ground_map_sampler, map_uv, 0.0);
    road.inside = (near.g * 255.0 - ROAD_EDGE) / ROAD_EDGE_STEPS;
    road.shoulder = near.b;
    // Half the channel is the break-up, the other half a dead end going.
    road.broken = min(2.0 * near.a, 1.0);
    road.gone = max(2.0 * near.a - 1.0, 0.0);
    if road.kind <= ROAD_ASPHALT_STREET {
        // Which asphalt: the street's share in the four texels round the
        // point, blended, so the one runs into the other over metres.
        let g = map_uv * ground.road_texels - 0.5;
        let base = vec2<i32>(floor(g));
        let f = g - floor(g);
        let last = vec2<i32>(i32(ground.road_texels) - 1);
        var share = 0.0;
        for (var i = 0; i < 4; i++) {
            let offset = vec2<i32>(i & 1, i >> 1u);
            let k = u32(textureLoad(road_map, clamp(base + offset, vec2(0), last), 0).r * 255.0 + 0.5);
            let weight = select(1.0 - f.x, f.x, offset.x == 1) * select(1.0 - f.y, f.y, offset.y == 1);
            share += weight * f32(k >> 3u) / STREET_STEPS;
        }
        road.street = share;
    }
    return road;
}

// Half the carriageway of a kind of road and the width of its shoulder,
// metres (`RoadKind::half_width`, `roads.json`).
fn road_widths(kind: u32) -> vec2<f32> {
    switch kind {
        case ROAD_ASPHALT_MAIN: { return vec2<f32>(3.5, 1.5); }
        case ROAD_ASPHALT_STREET: { return vec2<f32>(2.75, 0.8); }
        case ROAD_DIRT: { return vec2<f32>(1.6, 0.4); }
        case ROAD_SAND: { return vec2<f32>(1.5, 0.3); }
        case ROAD_FOOTPATH: { return vec2<f32>(0.45, 0.0); }
        default: { return vec2<f32>(0.0, 0.0); }
    }
}

struct Weights {
    layer: array<f32, 16>,
    // How much of the place a road has laid bare, 0 to 1.
    bare: f32,
}

// The bed of the river and the brook at a place: the shares of sand, of
// stones and of silt, adding up to how far the place is under water.
// Stones where shallow water runs fast (the ford, the riffles, most of the
// brook), silt where it is slow or deep (the pools, the backwaters), sand
// between. `shore` is the shore map's texel and `depth` the water over the
// ground, metres.
fn bed_shares(shore: vec4<f32>, depth: f32, xz: vec2<f32>) -> vec3<f32> {
    let under = smoothstep(0.3, 0.7, shore.g) * smoothstep(-0.02, 0.06, depth);
    if under <= 0.0 {
        return vec3<f32>(0.0);
    }
    // Patches a few metres across, so no kind of bed ends in a line.
    let mottle = 0.6 * value_noise(xz / 3.7 + 53.0) + 0.4 * value_noise(xz / 0.9 + 11.0);
    let fast = smoothstep(0.38, 0.7, shore.b + 0.25 * (mottle - 0.5));
    let shallow = 1.0 - smoothstep(0.8, 1.6, depth);
    let stones = mix(fast * shallow, 0.45 + 0.5 * smoothstep(0.35, 0.65, mottle), shore.a);
    let slow = 1.0 - smoothstep(0.12, 0.32, shore.b + 0.15 * (mottle - 0.5));
    let silt = (1.0 - stones) * max(slow, smoothstep(0.9, 1.8, depth)) * (1.0 - 0.8 * shore.a);
    return under * vec3<f32>(1.0 - stones - silt, stones, silt);
}

// Lays `share` of `layer` over what is there.
fn lay(w: ptr<function, array<f32, 16>>, layer: u32, share: f32) {
    for (var i = 0u; i < LAYERS; i += 1u) {
        (*w)[i] *= 1.0 - share;
    }
    (*w)[layer] += share;
}

// The roads over the land's weights. Returns how much they laid bare.
fn roads_over(w: ptr<function, array<f32, 16>>, road: Road, xz: vec2<f32>, wetness: f32) -> f32 {
    if road.kind == ROAD_NONE || road.kind > ROAD_FOOTPATH {
        return 0.0;
    }
    var widths = road_widths(road.kind);
    let fine = value_noise(xz / 0.37);
    let coarse = value_noise(xz / 1.9 + 7.0);
    let from_centre = widths.x - road.inside;
    let mud = smoothstep(TRACK_MUD - 0.15, TRACK_MUD + 0.15, wetness);
    // Towards its end a road breaks up (`road.broken`): what is left of it
    // stands in patches, fewer and smaller the nearer the end.
    let lumps = 0.6 * value_noise(xz / 2.7 + 61.0) + 0.4 * coarse;
    let whole = smoothstep(0.0, 0.3, lumps + 0.35 - 1.3 * road.broken);

    if road.kind <= ROAD_ASPHALT_STREET {
        // Where a street leaves a main road the one asphalt runs into the
        // other over a few metres, a little unevenly, with no line.
        let uneven = 4.0 * road.street * (1.0 - road.street);
        let street = clamp(road.street + uneven * (0.3 * (value_noise(xz / 4.3 + 11.0) - 0.5) + 0.1 * (coarse - 0.5)), 0.0, 1.0);
        widths = mix(road_widths(ROAD_ASPHALT_MAIN), road_widths(ROAD_ASPHALT_STREET), street);
        // The shoulder: gravel at the asphalt, gravelly sand further out,
        // the verge's turf coming in over its outer edge.
        let out = -road.inside / max(widths.y, 0.1);
        // Towards a track the road breaks up: what is left of it stands in
        // patches, fewer and smaller the nearer the end, on the track's
        // own dirt.
        let kept = smoothstep(0.0, 0.3, 0.6 * value_noise(xz / 3.9 + 83.0) + 0.4 * fine + 0.35 - 1.3 * road.broken);
        let on_road = smoothstep(-0.1, 0.1, road.inside);
        // Where no track goes on (`road.gone`) the dirt thins out in its
        // turn and is gone well before the end, so the road's round end
        // is never drawn: the land closes over it.
        let thin = smoothstep(0.15, 0.85, road.gone + 0.5 * (0.6 * value_noise(xz / 3.1 + 37.0) + 0.4 * coarse - 0.5));
        let left = (1.0 - thin) * (1.0 - road.gone * road.gone);
        let dirt = on_road * road.broken * left;
        lay(w, LAYER_TRACK_DRY, dirt * (1.0 - mud));
        lay(w, LAYER_TRACK_WET, dirt * mud);
        let shoulder = left * kept * road.shoulder * (1.0 - smoothstep(0.7, 1.1, out + 0.35 * (coarse - 0.5)));
        let sandy = smoothstep(0.3, 0.75, out + 0.3 * (fine - 0.5));
        lay(w, LAYER_SAND, shoulder * sandy);
        lay(w, LAYER_GRAVEL, shoulder * (1.0 - sandy));
        // The asphalt, broken off a little short of the line.
        let edge = mix(RAGGED_EDGE.x, RAGGED_EDGE.y, 0.6 * coarse + 0.4 * fine);
        let asphalt = left * whole * smoothstep(-0.03, 0.03, road.inside - edge);
        // Stretches patched with tar and chippings, more of them along
        // the edges, where the road breaks up first; there in separate
        // patches, not as a stripe along the edge.
        let at_edge = (1.0 - smoothstep(0.2, 1.2, road.inside)) * smoothstep(0.4, 0.75, value_noise(xz / 4.7 + 51.0));
        let worn = value_noise(xz / 11.0 + 23.0) + 0.25 * at_edge;
        let patched = 0.85 * smoothstep(0.66, 0.76, worn + 0.08 * (coarse - 0.5));
        lay(w, LAYER_ASPHALT_MAIN, asphalt);
        lay(w, LAYER_ASPHALT_STREET, asphalt * street);
        lay(w, LAYER_TARRED, asphalt * patched);
        return max(max(asphalt, shoulder), dirt);
    }

    if road.kind == ROAD_FOOTPATH {
        // One worn strip, trodden through in places and grown over in others.
        let trodden = mix(0.35, 1.0, smoothstep(0.25, 0.6, value_noise(xz / 7.0 + 9.0)));
        let strip = whole * trodden * (1.0 - smoothstep(PATH_STRIP.x, PATH_STRIP.y, from_centre + 0.12 * (coarse - 0.5)));
        lay(w, LAYER_PATH, strip * (1.0 - mud));
        lay(w, LAYER_MUD, strip * mud);
        return strip;
    }

    // A track: two wheel strips worn bare, a crown between them and a
    // margin outside that are grown over in some stretches and worn
    // through in others. Its edge wanders by a hand or two and its end
    // breaks up into the grass.
    let on = whole * smoothstep(-0.35, 0.15, road.inside + 0.45 * (lumps - 0.5) + 0.15 * (fine - 0.5));
    let crown = 1.0 - smoothstep(CROWN.x, CROWN.y, from_centre + 0.12 * (coarse - 0.5));
    let outer = 1.0 - smoothstep(STRIP_OUTER.x, STRIP_OUTER.y, from_centre + 0.3 * (lumps - 0.5));
    let strip = on * (1.0 - crown) * outer;
    let worn = smoothstep(0.4, 0.7, 0.7 * value_noise(xz / 6.3 + 17.0) + 0.3 * value_noise(xz / 1.3 + 5.0));
    let rest = (on - strip) * mix(0.12, 0.75, worn);
    let bare = max(strip, rest);
    if road.kind == ROAD_SAND {
        lay(w, LAYER_PINE_FLOOR, bare);
    } else {
        lay(w, LAYER_TRACK_DRY, bare * (1.0 - mud));
        lay(w, LAYER_TRACK_WET, bare * mud);
    }
    return bare;
}

// The weight of every layer at a place, before height blending: what the
// ground map makes of turf, soil and mud, with the rim of a puddle (`rim`,
// 0 to 1) turned to mud; the land's own floor in place of bare soil; and
// the roads over both.
fn layer_weights(cell: vec4<f32>, rim: f32, floors: vec4<f32>, road: Road, bed: vec3<f32>, xz: vec2<f32>) -> Weights {
    var w = array<f32, 16>();
    let base = mix(base_weights(cell), vec3<f32>(0.0, 0.0, 1.0), 0.85 * rim);
    // Litter lies over half of a forest's thin grass as well.
    let forest = floors.r + floors.g;
    let littered = 0.5 * base.x * forest;
    let own = clamp(forest + floors.b + floors.a, 0.0, 1.0);
    w[LAYER_TURF] = base.x - littered;
    w[LAYER_SOIL] = base.y * (1.0 - own);
    w[LAYER_MUD] = base.z;
    let pine = floors.r * base.y + littered * floors.r / max(forest, 1e-3);
    let mixed = floors.g * base.y + littered * floors.g / max(forest, 1e-3);
    // Leaves lie deep in drifts a few metres across.
    let drift = smoothstep(0.4, 0.65, 0.65 * value_noise(xz / 5.3 + 3.0) + 0.35 * value_noise(xz / 1.7));
    // Under the pines dark needle litter lies over most of the sand, which
    // shows through in patches.
    let litter = 0.25 + 0.6 * smoothstep(0.3, 0.6, 0.6 * value_noise(xz / 6.1 + 71.0) + 0.4 * value_noise(xz / 1.3 + 29.0));
    w[LAYER_PINE_FLOOR] = pine * (1.0 - litter);
    w[LAYER_PATH] = pine * litter;
    w[LAYER_MIXED_FLOOR] = mixed * (1.0 - drift);
    w[LAYER_LEAVES] = mixed * drift;
    w[LAYER_FIELD] = floors.b * base.y;
    w[LAYER_SAND] = floors.a * base.y;
    var bare = roads_over(&w, road, xz, cell.g);
    // The bed of the river and the brook, in place of all of it.
    let under = bed.x + bed.y + bed.z;
    if under > 0.0 {
        for (var i = 0u; i < LAYERS; i += 1u) {
            w[i] *= 1.0 - under;
        }
        w[LAYER_SAND] += bed.x;
        w[LAYER_GRAVEL] += bed.y;
        w[LAYER_MUD] += bed.z;
        bare = max(bare, under);
    }
    return Weights(w, bare);
}

// The `SLOTS` heaviest layers of a place and their weights, heaviest
// first, the weights adding up to one.
struct Picks {
    layer: vec4<u32>,
    weight: vec4<f32>,
}

fn pick_layers(weights: array<f32, 16>) -> Picks {
    var w = weights;
    var out: Picks;
    for (var slot = 0u; slot < SLOTS; slot += 1u) {
        var best = 0u;
        var top = 0.0;
        for (var layer = 0u; layer < LAYERS; layer += 1u) {
            if w[layer] > top {
                top = w[layer];
                best = layer;
            }
        }
        out.layer[slot] = best;
        out.weight[slot] = top;
        w[best] = 0.0;
    }
    out.weight /= max(out.weight.x + out.weight.y + out.weight.z + out.weight.w, 1e-6);
    return out;
}

fn height_blend(w: vec4<f32>, h: vec4<f32>) -> vec4<f32> {
    let score = w + h * HEIGHT_BLEND * step(vec4(1e-3), w);
    let top = max(max(score.x, score.y), max(score.z, score.w)) - HEIGHT_BAND;
    let b = max(score - vec4(top), vec4(0.0)) * step(vec4(1e-3), w);
    return b / max(b.x + b.y + b.z + b.w, 1e-6);
}

// Parallax occlusion: walks the view ray down through the dominant set's
// relief and returns the world XZ where it meets the surface.
fn parallax(xz: vec2<f32>, V: vec3<f32>, N: vec3<f32>, layer: u32, depth: f32, steps: f32, g: Grad) -> vec2<f32> {
    // World displacement per metre of depth along the ray into the ground.
    let ray = -V / max(dot(V, N), 0.2);
    let n = max(steps, 1.0);
    var previous_depth = 0.0;
    var previous_gap = -depth * (1.0 - set_height(layer, xz, g));
    for (var i = 1.0; i <= n; i += 1.0) {
        let d = depth * i / n;
        let p = xz + ray.xz * d;
        let surface = depth * (1.0 - set_height(layer, p, g));
        let gap = d - surface;
        if gap >= 0.0 {
            // Linear refinement between the last two steps.
            let t = previous_gap / (previous_gap - gap);
            return xz + ray.xz * mix(previous_depth, d, t);
        }
        previous_depth = d;
        previous_gap = gap;
    }
    return xz + ray.xz * depth;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let world = in.world_position.xyz;
    let geometric_n = normalize(in.world_normal);
    let V = pbr_functions::calculate_view(in.world_position, false);
    let distance = length(view.world_position - world);

    // Derivatives before any branching; per set they are scaled by 1/tile.
    let dxz = dpdx(world.xz);
    let dyz = dpdy(world.xz);
    let map_uv = (world.xz - ground.map_origin) * ground.map_inv_size;
    // Off the ground map lies the apron round a map: plain meadow, with
    // no hollow for water to stand in.
    let off_map = any(map_uv < vec2<f32>(0.0)) || any(map_uv > vec2<f32>(1.0));
    let cell = select(textureSample(ground_map, ground_map_sampler, map_uv), APRON_CELL, off_map);
    let bed = select(textureSample(puddle_map, ground_map_sampler, map_uv).r, 1.0, off_map);
    let level = ground.water.z;

    // The rim of a puddle is mud.
    let rim = (1.0 - smoothstep(0.0, PUDDLE_SHORE, bed - level)) * smoothstep(0.0, 0.05, level);
    let floors = select(textureSampleLevel(floor_map, ground_map_sampler, map_uv, 0.0), vec4<f32>(0.0), off_map);
    // The river or the brook beside the place, and how far the ground
    // lies under its surface (negative: above it).
    let beside = select(textureSampleLevel(shore_map, ground_map_sampler, map_uv, 0.0), vec4<f32>(0.0), off_map);
    let flooded = beside.r - world.y;
    let bed_of = bed_shares(beside, flooded, world.xz);
    let river = bed_of.x + bed_of.y + bed_of.z;
    let weights = layer_weights(cell, rim, floors, road_at(map_uv, off_map), bed_of, world.xz);
    let picks = pick_layers(weights.layer);

    // Relief: parallax on the heaviest set within range, fading its depth
    // out towards the limit.
    var xz = world.xz;
    let parallax_fade = 1.0 - smoothstep(0.6 * ground.parallax_distance, ground.parallax_distance, distance);
    if parallax_fade > 0.0 {
        let dominant = picks.layer.x;
        let depth = ground.layers[dominant].y * parallax_fade;
        let steps = ceil(PARALLAX_MAX_STEPS * parallax_fade);
        xz = parallax(xz, V, geometric_n, dominant, depth, steps, layer_grad(dominant, dxz, dyz));
    }

    var sets = array<SetSample, 4>();
    for (var slot = 0u; slot < SLOTS; slot += 1u) {
        if picks.weight[slot] > 0.0 {
            let layer = picks.layer[slot];
            sets[slot] = sample_set(layer, xz, layer_grad(layer, dxz, dyz));
        }
    }
    let w = height_blend(
        picks.weight,
        vec4(sets[0].height, sets[1].height, sets[2].height, sets[3].height),
    );

    var albedo = vec3<f32>(0.0);
    var roughness = 0.0;
    var occlusion = 0.0;
    var relief = 0.0;
    var nt = vec2<f32>(0.0);
    // Per-layer answers to water, blended as the sets are.
    var soaked_albedo = 0.0;
    var film_share = 0.0;
    for (var slot = 0u; slot < SLOTS; slot += 1u) {
        let share = w[slot];
        albedo += share * sets[slot].albedo * layer_tint(picks.layer[slot], weights.bare);
        roughness += share * sets[slot].roughness;
        occlusion += share * sets[slot].occlusion;
        relief += share * sets[slot].height;
        nt += share * sets[slot].normal;
        let layer = ground.layers[picks.layer[slot]];
        soaked_albedo += share * layer.z;
        film_share += share * layer.w;
    }
    // How far the water stands over this point of the surface, in units of
    // the level (negative: above the water).
    let over = level - bed - PUDDLE_RELIEF * (relief - 0.5);

    // Macro variation over tens of metres: brightness and an olive/brown
    // hue drift, both within a few percent.
    let macro_a = 0.6 * value_noise(world.xz / 23.0) + 0.4 * value_noise(world.xz / 71.0 + 17.0);
    let macro_b = value_noise(world.xz / 47.0 + 41.0);
    albedo *= mix(0.86, 1.12, macro_a);
    albedo *= mix(vec3(1.04, 1.0, 0.94), vec3(0.96, 1.0, 1.05), macro_b);

    // Where the grass thins out with distance the ground takes on the
    // canopy's average colour, so the fade does not show.
    let canopy = smoothstep(ground.grass_fade_start, ground.grass_fade_end, distance)
        * smoothstep(0.05, 0.6, cell.r) * (1.0 - weights.bare);
    albedo = mix(albedo, canopy_albedo(cell), canopy);

    // Wet ground. The hollows hold water when the rest has dried; even
    // dry weather leaves the ground a little damp.
    let shore = (1.0 - smoothstep(0.0, PUDDLE_SHORE, -over)) * step(1e-4, level);
    // The river and the brook wet their beds and a band above their
    // waterline, where the water has lapped and the ground draws it up.
    let band = WATERLINE_BAND * mix(0.55, 1.0, value_noise(world.xz / 1.7 + 23.0));
    let lapped = smoothstep(0.3, 0.7, beside.g) * (1.0 - smoothstep(0.0, band, -flooded));
    let wet = max(max(clamp(mix(0.1, 1.0, ground.water.x) + 0.6 * cell.g, 0.0, 1.0), shore), lapped);
    albedo *= mix(1.0, soaked_albedo, wet);
    roughness = mix(roughness, roughness * 0.85, wet * wet);
    // The film stands on ground that cannot take it in, least on turf,
    // whose litter holds it between the stalks.
    let film = max(max(ground.water.y, shore), lapped * lapped) * smoothstep(0.35, 0.9, wet) * film_share;
    roughness = mix(roughness, FILM_ROUGHNESS, 0.2 * film);

    // Tangent frame of the world-aligned UVs: U along +X, image up (+Y of the
    // OpenGL normal maps) along -Z.
    let T = normalize(vec3(1.0, 0.0, 0.0) - geometric_n * geometric_n.x);
    let B = cross(geometric_n, T);
    let nz = sqrt(max(1.0 - dot(nt, nt), 0.0));
    var N = normalize(T * nt.x + B * nt.y + geometric_n * nz);

    // Standing water. Far grass hides it, as it hides the ground.
    // None under the river: that has its own surface.
    let water = smoothstep(0.0, 0.03, over) * (1.0 - canopy) * step(1e-4, level) * (1.0 - river);
    var reflectance = 0.5;
    if water > 0.0 {
        // Its bed shows through the shallows; deeper, its own murk.
        let depth = max(over, 0.0) * PUDDLE_DEPTH;
        albedo = mix(albedo, MURK_ALBEDO, water * (1.0 - exp(-MURK_PER_METRE * depth)));
        occlusion = mix(occlusion, 1.0, water);
        // Rings of the rain and ripples of the wind, while a pixel is
        // small enough to show them; beyond, they roughen the reflection.
        let footprint = max(length(dxz), length(dyz));
        let rings = 1.0 - smoothstep(0.008, 0.035, footprint);
        let ripples = 1.0 - smoothstep(0.02, 0.09, footprint);
        var slope = vec2<f32>(0.0);
        if rings > 0.0 {
            slope += rings * ripple_slope(world.xz, globals.time, ground.water.w);
        }
        if ripples > 0.0 {
            slope += ripples * wavelet_slope(world.xz, globals.time);
        }
        let surface = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
        N = normalize(mix(N, surface, water));
        let disturbed = max(
            (1.0 - rings) * ground.water.w,
            (1.0 - ripples) * smoothstep(1.0, 7.0, ground.wind.z),
        );
        roughness = mix(roughness, mix(WATER_ROUGHNESS, RAINED_ROUGHNESS, disturbed), water);
        // Water's F0 is 0.02 (Bevy: 0.16 reflectance^2).
        reflectance = mix(0.5, 0.354, water);
    }

    var pbr = pbr_types::pbr_input_new();
    pbr.material.base_color = vec4<f32>(albedo, 1.0);
    pbr.material.perceptual_roughness = clamp(roughness, 0.03, 1.0);
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(reflectance);
    pbr.diffuse_occlusion = vec3<f32>(occlusion);
    pbr.specular_occlusion = occlusion;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = geometric_n;
    pbr.N = N;
    pbr.V = V;
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;

    var color = pbr_functions::apply_pbr_lighting(pbr);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, color);
    return color;
}
