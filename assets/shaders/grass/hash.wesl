/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The blade hash, bit-identical to `world::grass::generation::hash`: integer
// PCG3D (Jarzynski and Olano, "Hash Functions for GPU Rendering", 2020).

fn pcg3d(input: vec3<u32>) -> vec3<u32> {
    var v = input * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

// A word as a float in [0, 1), from its top 24 bits.
fn unit(word: u32) -> f32 {
    return f32(word >> 8u) / 16777216.0;
}

fn unit3(words: vec3<u32>) -> vec3<f32> {
    let v = pcg3d(words);
    return vec3<f32>(unit(v.x), unit(v.y), unit(v.z));
}

fn units(words: vec3<u32>) -> vec3<f32> {
    return vec3<f32>(unit(words.x), unit(words.y), unit(words.z));
}
