/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The ground: turf, damp soil and mud blended through the ground map, lit by
// Bevy's PBR functions like every other surface.
//
// - Every set is sampled with hexagonal stochastic tiling (three randomly
//   offset taps on a triangle grid), so the 1.3 m and 2.5 m scans never show
//   a repeat.
// - Sets blend by the ground map, sharpened with their heights, so mud
//   settles into the hollows of the soil and turf instead of cross-fading.
// - Parallax occlusion on the dominant set gives relief at eye level, within
//   `parallax_distance`.
// - A macro variation of brightness and hue over tens of metres breaks up
//   large areas.
// - Water (`world::terrain::SurfaceWater`, from `weather::wetness`): the
//   soak darkens the ground by how porous each set is, most in the
//   hollows, and the film that stands on soaked ground makes it shine, so
//   it picks up the sky.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import super::super::grass::canopy::canopy_albedo;

struct GroundParams {
    tile_metres: vec4<f32>,
    relief_metres: vec4<f32>,
    map_origin: vec2<f32>,
    map_inv_size: f32,
    parallax_distance: f32,
    grass_fade_start: f32,
    grass_fade_end: f32,
    // x: the soak, 0 (dry) to 1 (soaked). y: the film on top, 0 to 1.
    water: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> ground: GroundParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ground_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var ground_map_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var turf_albedo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var surface_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var turf_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var turf_pack: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var soil_albedo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var soil_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var soil_pack: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var mud_albedo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(11) var mud_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(12) var mud_pack: texture_2d<f32>;

// Hex cells per texture repeat (larger: more, smaller cells).
const HEX_DENSITY: f32 = 1.6;
// Sharpness of the hex-tap blend: higher keeps more of one tap's detail.
const HEX_SHARPNESS: f32 = 5.0;
// Height influence and transition width of the set blend.
const HEIGHT_BLEND: f32 = 0.6;
const HEIGHT_BAND: f32 = 0.3;
const PARALLAX_MAX_STEPS: f32 = 12.0;
// Albedo of each set (turf litter, soil, mud) soaked, against dry: water
// in the pores of a surface keeps light in it. Mud is wet to begin with.
const SOAKED_ALBEDO: vec3<f32> = vec3<f32>(0.64, 0.55, 0.85);
// Roughness of ground under a film of water.
const FILM_ROUGHNESS: f32 = 0.45;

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

// Blended height (0 bottom, 1 top) of one set at world XZ.
fn set_height(pack: texture_2d<f32>, xz: vec2<f32>, tile: f32, g: Grad) -> f32 {
    let taps = hex_taps(xz / tile);
    let h = vec3<f32>(
        textureSampleGrad(pack, surface_sampler, taps.uv0, g.dx, g.dy).b,
        textureSampleGrad(pack, surface_sampler, taps.uv1, g.dx, g.dy).b,
        textureSampleGrad(pack, surface_sampler, taps.uv2, g.dx, g.dy).b,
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

fn sample_set(
    albedo_map: texture_2d<f32>,
    normal_map: texture_2d<f32>,
    pack: texture_2d<f32>,
    xz: vec2<f32>,
    tile: f32,
    g: Grad,
) -> SetSample {
    let taps = hex_taps(xz / tile);
    let p0 = textureSampleGrad(pack, surface_sampler, taps.uv0, g.dx, g.dy).rgb;
    let p1 = textureSampleGrad(pack, surface_sampler, taps.uv1, g.dx, g.dy).rgb;
    let p2 = textureSampleGrad(pack, surface_sampler, taps.uv2, g.dx, g.dy).rgb;
    let w = tap_weights(taps.w, vec3(p0.b, p1.b, p2.b));
    var out: SetSample;
    out.albedo = w.x * textureSampleGrad(albedo_map, surface_sampler, taps.uv0, g.dx, g.dy).rgb
        + w.y * textureSampleGrad(albedo_map, surface_sampler, taps.uv1, g.dx, g.dy).rgb
        + w.z * textureSampleGrad(albedo_map, surface_sampler, taps.uv2, g.dx, g.dy).rgb;
    out.normal = w.x * textureSampleGrad(normal_map, surface_sampler, taps.uv0, g.dx, g.dy).rg
        + w.y * textureSampleGrad(normal_map, surface_sampler, taps.uv1, g.dx, g.dy).rg
        + w.z * textureSampleGrad(normal_map, surface_sampler, taps.uv2, g.dx, g.dy).rg;
    out.normal = out.normal * 2.0 - 1.0;
    let packed = w.x * p0 + w.y * p1 + w.z * p2;
    out.roughness = packed.r;
    out.occlusion = packed.g;
    out.height = packed.b;
    return out;
}

// Set weights (turf, soil, mud) from the ground map before height blending.
fn base_weights(cell: vec4<f32>) -> vec3<f32> {
    let mud = smoothstep(0.55, 0.9, cell.g);
    let turf = smoothstep(0.1, 0.85, cell.r) * (1.0 - mud);
    let soil = max(1.0 - turf - mud, 0.0);
    return vec3<f32>(turf, soil, mud);
}

fn height_blend(w: vec3<f32>, h: vec3<f32>) -> vec3<f32> {
    let score = w + h * HEIGHT_BLEND * step(vec3(1e-3), w);
    let top = max(max(score.x, score.y), score.z) - HEIGHT_BAND;
    let b = max(score - vec3(top), vec3(0.0)) * step(vec3(1e-3), w);
    return b / max(b.x + b.y + b.z, 1e-6);
}

fn dominant_height(index: u32, xz: vec2<f32>, g: Grad) -> f32 {
    if index == 0u {
        return set_height(turf_pack, xz, ground.tile_metres.x, g);
    } else if index == 1u {
        return set_height(soil_pack, xz, ground.tile_metres.y, g);
    }
    return set_height(mud_pack, xz, ground.tile_metres.z, g);
}

// Parallax occlusion: walks the view ray down through the dominant set's
// relief and returns the world XZ where it meets the surface.
fn parallax(xz: vec2<f32>, V: vec3<f32>, N: vec3<f32>, index: u32, depth: f32, steps: f32, g: Grad) -> vec2<f32> {
    // World displacement per metre of depth along the ray into the ground.
    let ray = -V / max(dot(V, N), 0.2);
    let n = max(steps, 1.0);
    var previous_depth = 0.0;
    var previous_gap = -depth * (1.0 - dominant_height(index, xz, g));
    for (var i = 1.0; i <= n; i += 1.0) {
        let d = depth * i / n;
        let p = xz + ray.xz * d;
        let surface = depth * (1.0 - dominant_height(index, p, g));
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
    let cell = textureSample(ground_map, ground_map_sampler, (world.xz - ground.map_origin) * ground.map_inv_size);

    let tiles = ground.tile_metres.xyz;
    let g_turf = Grad(dxz / tiles.x, dyz / tiles.x);
    let g_soil = Grad(dxz / tiles.y, dyz / tiles.y);
    let g_mud = Grad(dxz / tiles.z, dyz / tiles.z);

    let base = base_weights(cell);
    var dominant = 0u;
    if base.y > base.x && base.y >= base.z {
        dominant = 1u;
    } else if base.z > base.x && base.z > base.y {
        dominant = 2u;
    }

    // Relief: parallax within range, fading its depth out towards the limit.
    var xz = world.xz;
    let parallax_fade = 1.0 - smoothstep(0.6 * ground.parallax_distance, ground.parallax_distance, distance);
    if parallax_fade > 0.0 {
        let depth = ground.relief_metres[dominant] * parallax_fade;
        let steps = ceil(PARALLAX_MAX_STEPS * parallax_fade);
        var g = g_turf;
        if dominant == 1u {
            g = g_soil;
        } else if dominant == 2u {
            g = g_mud;
        }
        xz = parallax(xz, V, geometric_n, dominant, depth, steps, g);
    }

    var turf: SetSample;
    var soil: SetSample;
    var mud: SetSample;
    if base.x > 0.0 {
        turf = sample_set(turf_albedo, turf_normal, turf_pack, xz, tiles.x, g_turf);
    }
    if base.y > 0.0 {
        soil = sample_set(soil_albedo, soil_normal, soil_pack, xz, tiles.y, g_soil);
    }
    if base.z > 0.0 {
        mud = sample_set(mud_albedo, mud_normal, mud_pack, xz, tiles.z, g_mud);
    }
    let w = height_blend(base, vec3(turf.height, soil.height, mud.height));

    var albedo = w.x * turf.albedo + w.y * soil.albedo + w.z * mud.albedo;
    var roughness = w.x * turf.roughness + w.y * soil.roughness + w.z * mud.roughness;
    let occlusion = w.x * turf.occlusion + w.y * soil.occlusion + w.z * mud.occlusion;
    let nt = w.x * turf.normal + w.y * soil.normal + w.z * mud.normal;

    // Macro variation over tens of metres: brightness and an olive/brown
    // hue drift, both within a few percent.
    let macro_a = 0.6 * value_noise(world.xz / 23.0) + 0.4 * value_noise(world.xz / 71.0 + 17.0);
    let macro_b = value_noise(world.xz / 47.0 + 41.0);
    albedo *= mix(0.86, 1.12, macro_a);
    albedo *= mix(vec3(1.04, 1.0, 0.94), vec3(0.96, 1.0, 1.05), macro_b);

    // Where the grass thins out with distance the ground takes on the
    // canopy's average colour, so the fade does not show.
    let canopy = smoothstep(ground.grass_fade_start, ground.grass_fade_end, distance)
        * smoothstep(0.05, 0.6, cell.r);
    albedo = mix(albedo, canopy_albedo(cell), canopy);

    // Wet ground. The hollows hold water when the rest has dried; even
    // dry weather leaves the ground a little damp.
    let wet = clamp(mix(0.1, 1.0, ground.water.x) + 0.6 * cell.g, 0.0, 1.0);
    albedo *= mix(1.0, dot(w, SOAKED_ALBEDO), wet);
    roughness = mix(roughness, roughness * 0.85, wet * wet);
    // The film stands on ground that cannot take it in, least on turf,
    // whose litter holds it between the stalks.
    let film = ground.water.y * smoothstep(0.35, 0.9, wet) * (1.0 - 0.5 * w.x);
    roughness = mix(roughness, FILM_ROUGHNESS, 0.2 * film);

    // Tangent frame of the world-aligned UVs: U along +X, image up (+Y of the
    // OpenGL normal maps) along -Z.
    let T = normalize(vec3(1.0, 0.0, 0.0) - geometric_n * geometric_n.x);
    let B = cross(geometric_n, T);
    let nz = sqrt(max(1.0 - dot(nt, nt), 0.0));
    let N = normalize(T * nt.x + B * nt.y + geometric_n * nz);

    var pbr = pbr_types::pbr_input_new();
    pbr.material.base_color = vec4<f32>(albedo, 1.0);
    pbr.material.perceptual_roughness = clamp(roughness, 0.08, 1.0);
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(0.5);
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
