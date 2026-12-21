/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Plants in the rain: what the water on the surfaces (`SurfaceWater`, from
// `weather::wetness`, the same values the ground, the grass and the props
// shade with) does to bark and leaves.
//
// - Bark is porous: soaked, it loses about half its albedo, and the film
//   of water on it smooths it. Rain reaches the side the wind drives it
//   against and the upper faces of limbs first, so those are wettest and
//   the lee side of a trunk stays lighter.
// - Leaves are waxed: they hardly darken, but the film on them is smooth,
//   so a wet crown glints under the sky.
// - Both dry as the film goes; bark stays dark for as long as the ground
//   is soaked (it dries a little ahead of the soil, like timber).

import super::wind::frame;

// Share of its albedo soaked bark loses, and wet leaves.
const BARK_POROSITY: f32 = 0.5;
const LEAF_DARKENING: f32 = 0.12;
// Roughness of bark under a full film of water, against dry.
const BARK_FILM_ROUGHNESS: f32 = 0.6;
// Roughness of a leaf under a full film.
const WET_LEAF_ROUGHNESS: f32 = 0.32;
// What is left of the soaked look when the film has gone and only the
// ground is still wet (`world::props`, `SOAK_SHARE`).
const SOAK_SHARE: f32 = 0.6;
// How much less water the sheltered side of a trunk holds.
const LEE_SHARE: f32 = 0.55;

// x: how soaked a surface facing `face` is. y: the film of water on it.
// Both 0 to 1.
fn surface_water(face: vec3<f32>) -> vec2<f32> {
    let film = clamp(frame.water.y, 0.0, 1.0);
    let soak = clamp(frame.water.x, 0.0, 1.0);
    // Rain falls slanted with the wind: from above and from upwind.
    let slant = min(frame.wind.speed * 0.08, 1.0);
    let rain_from = normalize(vec3<f32>(-frame.wind.direction.x * slant, 1.0, -frame.wind.direction.y * slant));
    let exposed = mix(LEE_SHARE, 1.0, clamp(0.5 + 0.5 * dot(face, rain_from), 0.0, 1.0));
    return vec2<f32>(max(film, SOAK_SHARE * soak), film) * exposed;
}

fn wet_bark_albedo(albedo: vec3<f32>, water: vec2<f32>) -> vec3<f32> {
    return albedo * (1.0 - BARK_POROSITY * water.x);
}

fn wet_bark_roughness(roughness: f32, water: vec2<f32>) -> f32 {
    return roughness * mix(1.0, BARK_FILM_ROUGHNESS, water.y);
}

fn wet_leaf_albedo(albedo: vec3<f32>, water: vec2<f32>) -> vec3<f32> {
    return albedo * (1.0 - LEAF_DARKENING * water.x);
}

fn wet_leaf_roughness(roughness: f32, water: vec2<f32>) -> f32 {
    return mix(roughness, WET_LEAF_ROUGHNESS, water.y);
}
