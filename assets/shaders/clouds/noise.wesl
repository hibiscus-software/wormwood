/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Cloud noise, generated once at startup (`sky::clouds::noise`).
//
// `shape` fills the 128^3 base volume: R is Perlin-Worley (Perlin fBm
// remapped by Worley fBm, after Schneider 2015), G, B and A are Worley fBm at
// 4, 8 and 16 cells per tile. `detail` fills the 32^3 volume: R is Worley
// fBm at 2, 4 and 8 cells per tile, G, B and A a curl-noise vector (the curl
// of three Perlin fields, two cells per tile, stored as v / 2 + 0.5) that
// distorts the detail lookup. Both tile in every axis: lattice and cell
// coordinates are wrapped by the period before hashing. `downsample` builds
// one mip level from the one above it (2x2x2 box).

@group(0) @binding(0) var output: texture_storage_3d<rgba8unorm, write>;

@group(1) @binding(0) var source: texture_3d<f32>;

// PCG3D (Jarzynski & Olano 2020), three uniform floats in [0, 1).
fn hash3(p: vec3<u32>) -> vec3<f32> {
    var v = p * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v) * (1.0 / 4294967296.0);
}

// Wraps a lattice coordinate into [0, period) and hashes it with a seed.
fn lattice_hash(cell: vec3<i32>, period: i32, seed: u32) -> vec3<f32> {
    let wrapped = vec3<u32>(((cell % period) + period) % period);
    return hash3(wrapped + vec3<u32>(seed * 73856093u, seed * 19349663u, seed * 83492791u));
}

fn fade(t: vec3<f32>) -> vec3<f32> {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

// Tileable gradient noise with `period` lattice cells per unit, in [-1, 1].
fn perlin(p: vec3<f32>, period: i32, seed: u32) -> f32 {
    let x = p * f32(period);
    let cell = vec3<i32>(floor(x));
    let f = x - floor(x);
    let u = fade(f);
    var corners: array<f32, 8>;
    for (var i = 0; i < 8; i++) {
        let offset = vec3<i32>(i & 1, (i >> 1) & 1, (i >> 2) & 1);
        let gradient = normalize(lattice_hash(cell + offset, period, seed) * 2.0 - 1.0 + 1e-6);
        corners[i] = dot(gradient, f - vec3<f32>(offset));
    }
    let x00 = mix(corners[0], corners[1], u.x);
    let x10 = mix(corners[2], corners[3], u.x);
    let x01 = mix(corners[4], corners[5], u.x);
    let x11 = mix(corners[6], corners[7], u.x);
    // Gradient noise peaks near ±0.87 in 3D; scale towards [-1, 1].
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z) * 1.15;
}

// Tileable Worley (cellular) noise with `period` cells per unit: 1 at a
// feature point, falling to 0 one cell away.
fn worley(p: vec3<f32>, period: i32, seed: u32) -> f32 {
    let x = p * f32(period);
    let cell = vec3<i32>(floor(x));
    let f = x - floor(x);
    var nearest = 1e9;
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var i = -1; i <= 1; i++) {
                let offset = vec3<i32>(i, y, z);
                let feature = vec3<f32>(offset) + lattice_hash(cell + offset, period, seed);
                let d = feature - f;
                nearest = min(nearest, dot(d, d));
            }
        }
    }
    return 1.0 - clamp(sqrt(nearest), 0.0, 1.0);
}

// Three octaves of Worley noise (weights 0.625, 0.25, 0.125).
fn worley_fbm(p: vec3<f32>, period: i32, seed: u32) -> f32 {
    return worley(p, period, seed) * 0.625
        + worley(p, period * 2, seed + 1u) * 0.25
        + worley(p, period * 4, seed + 2u) * 0.125;
}

// Perlin fBm in [0, 1]: `octaves` octaves, each doubling the period.
fn perlin_fbm(p: vec3<f32>, period: i32, octaves: i32, seed: u32) -> f32 {
    var sum = 0.0;
    var amplitude = 1.0;
    var norm = 0.0;
    var octave_period = period;
    for (var i = 0; i < octaves; i++) {
        sum += perlin(p, octave_period, seed + u32(i)) * amplitude;
        norm += amplitude;
        amplitude *= 0.5;
        octave_period *= 2;
    }
    return clamp(sum / norm * 0.5 + 0.5, 0.0, 1.0);
}

fn remap(value: f32, low: f32, high: f32, new_low: f32, new_high: f32) -> f32 {
    return new_low + (value - low) / (high - low) * (new_high - new_low);
}

// Unit-cube coordinate of a voxel centre.
fn voxel_position(id: vec3<u32>, size: vec3<u32>) -> vec3<f32> {
    return (vec3<f32>(id) + 0.5) / vec3<f32>(size);
}

@compute @workgroup_size(4, 4, 4)
fn shape(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(output);
    if (any(id >= size)) {
        return;
    }
    let p = voxel_position(id, size);
    let perlin_value = perlin_fbm(p, 4, 6, 11u);
    let cells = worley_fbm(p, 4, 21u);
    // Perlin-Worley: billowy Worley cells where the Perlin field is high,
    // Perlin's connected structure between them.
    let perlin_worley = clamp(remap(perlin_value, 0.0, 1.0, cells, 1.0), 0.0, 1.0);
    let value = vec4<f32>(
        perlin_worley,
        cells,
        worley_fbm(p, 8, 31u),
        worley_fbm(p, 16, 41u),
    );
    textureStore(output, id, value);
}

// Period of the curl noise's potential, lattice cells per tile.
const CURL_PERIOD: i32 = 2;

// The vector potential of the curl noise: three independent Perlin fields.
fn potential(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        perlin(p, CURL_PERIOD, 81u),
        perlin(p, CURL_PERIOD, 82u),
        perlin(p, CURL_PERIOD, 83u),
    );
}

// Curl of the potential by central differences over `e`, scaled to about
// [-1, 1] (a Perlin field's slope is about twice its period per unit) and
// clamped. Divergence-free, so the lookups it distorts swirl instead of
// bunching up.
fn curl(p: vec3<f32>, e: f32) -> vec3<f32> {
    let dx = potential(p + vec3(e, 0.0, 0.0)) - potential(p - vec3(e, 0.0, 0.0));
    let dy = potential(p + vec3(0.0, e, 0.0)) - potential(p - vec3(0.0, e, 0.0));
    let dz = potential(p + vec3(0.0, 0.0, e)) - potential(p - vec3(0.0, 0.0, e));
    let v = vec3<f32>(dy.z - dz.y, dz.x - dx.z, dx.y - dy.x) / (2.0 * e);
    return clamp(v / (2.0 * f32(CURL_PERIOD)), vec3(-1.0), vec3(1.0));
}

@compute @workgroup_size(4, 4, 4)
fn detail(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(output);
    if (any(id >= size)) {
        return;
    }
    let p = voxel_position(id, size);
    let fbm = worley_fbm(p, 2, 51u) * 0.625 + worley_fbm(p, 4, 61u) * 0.25
        + worley_fbm(p, 8, 71u) * 0.125;
    textureStore(output, id, vec4<f32>(fbm, curl(p, 1.0 / f32(size.x)) * 0.5 + 0.5));
}

@compute @workgroup_size(4, 4, 4)
fn downsample(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(output);
    if (any(id >= size)) {
        return;
    }
    let base = vec3<i32>(id) * 2;
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let offset = vec3<i32>(i & 1, (i >> 1) & 1, (i >> 2) & 1);
        sum += textureLoad(source, base + offset, 0);
    }
    textureStore(output, id, sum * 0.125);
}
