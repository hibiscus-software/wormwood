/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Storm clouds: the shape of each storm cell's cumulonimbus
// (`weather::storm`), which the medium fills with the cloud noise.
//
// A cell is a tower over its core, from the layer's base to the cell's
// top (flared at the base, a waist, a dome), and once it has matured an
// anvil: a wedge of ice cloud under the top, an ellipse stretched ahead of
// the cell along its heading, thick at the tower and thin at the rim.
// Under the core hangs the rain.

import super::bindings::clouds;

const STORM_FAR: f32 = 1e30;

// The outer share of the tower's radius the noise breaks into billows.
const TOWER_RAMP: f32 = 0.45;
// How far the cloud noise moves the tower's side, as a share of its radius.
const TOWER_BULGE: f32 = 0.32;
// The same for the anvil's rim, as a share of its reach.
const ANVIL_BULGE: f32 = 0.22;
// The tower's radius at its waist, relative to the base.
const TOWER_WAIST: f32 = 0.7;
// The same for the anvil's rim (share of its reach) and its faces (share
// of its depth).
const ANVIL_RIM: f32 = 0.3;
const ANVIL_FACE: f32 = 0.35;
// How much of its depth the anvil keeps at the rim.
const ANVIL_RIM_DEPTH: f32 = 0.15;
// Optical depth of a mature anvil, top to bottom (the sun does not show
// through one).
const ANVIL_DEPTH: f32 = 12.0;
// The rain falls within these shares of the cell's radius from the rain's
// middle: all of it, to none (`weather::storm::cells::passage`).
const RAIN_CORE: vec2<f32> = vec2<f32>(0.45, 1.15);

struct StormShape {
    // How far inside the cloud the point is: 0 at its surface, 1 deep in.
    cover: f32,
    // Share of ice cloud (the anvil): 0 the tower, 1 the anvil.
    ice: f32,
    // Height in the cloud, 0 at its base and 1 at its top.
    fraction: f32,
    // Base and top of the cloud there, heights above the ground.
    column: vec2<f32>,
    // Cloud between the point and the open sky, metres.
    open: f32,
}

// The tower's radius by height, relative to its base radius.
fn tower_profile(f: f32) -> f32 {
    let f3 = f * f * f;
    return mix(1.0, TOWER_WAIST, smoothstep(0.0, 0.45, f)) * sqrt(max(1.0 - f3 * f3, 0.0));
}

// Where a point (XZ) lies in a cell's anvil: 0 at its middle, 1 at its rim.
fn anvil_distance(i: u32, xz: vec2<f32>) -> f32 {
    let rel = xz - clouds.storms[i].anvil.xy;
    let heading = clouds.storms[i].state.xy;
    let along = dot(rel, heading) / clouds.storms[i].anvil.z;
    let across = dot(rel, vec2(-heading.y, heading.x)) / clouds.storms[i].anvil.w;
    return length(vec2(along, across));
}

// The storm cloud at a point (XZ) and a height above the ground. `bulge`
// (-1 to 1, from the cloud noise) swells and pinches the tower into
// turrets; at 1 the shape bounds every other.
fn storm_shape(xz: vec2<f32>, h: f32, bulge: f32) -> StormShape {
    var shape = StormShape(0.0, 0.0, 0.0, vec2(clouds.base, clouds.base), 0.0);
    for (var i = 0u; i < clouds.storm_count; i++) {
        let tower = clouds.storms[i].tower;
        let state = clouds.storms[i].state;
        let top = tower.w;
        if (h >= top || h <= clouds.base) {
            continue;
        }
        let f = (h - clouds.base) / (top - clouds.base);
        // The tower.
        let radius = tower.z * tower_profile(f) * (1.0 + TOWER_BULGE * bulge);
        let inside = radius - distance(xz, tower.xy);
        if (inside > 0.0 && state.z > 0.0) {
            let cover = clamp(inside / (TOWER_RAMP * tower.z), 0.0, 1.0) * state.z;
            if (cover > shape.cover) {
                shape = StormShape(cover, 0.0, f, vec2(clouds.base, top), min(1.5 * inside, top - h));
            }
        }
        // The anvil.
        if (state.w > 0.0) {
            let e = anvil_distance(i, xz) * (1.0 - ANVIL_BULGE * bulge) / (1.0 + ANVIL_BULGE);
            if (e < 1.0) {
                let depth = clouds.storms[i].rain.w * mix(1.0, ANVIL_RIM_DEPTH, e * e);
                let base = top - depth;
                let faces = min(h - base, top - h) / (ANVIL_FACE * depth);
                let cover = clamp(min((1.0 - e) / ANVIL_RIM, faces), 0.0, 1.0) * state.w;
                if (cover > shape.cover) {
                    shape = StormShape(cover, 1.0, (h - base) / depth, vec2(base, top), top - h);
                }
            }
        }
    }
    return shape;
}

// Optical depth of the anvils between a point below them and a light.
fn storm_shade(p: vec3<f32>, h: f32, to_light: vec3<f32>) -> f32 {
    var depth = 0.0;
    if (to_light.y <= 0.02) {
        return depth;
    }
    for (var i = 0u; i < clouds.storm_count; i++) {
        let presence = clouds.storms[i].state.w;
        let middle = clouds.storms[i].tower.w - 0.5 * clouds.storms[i].rain.w;
        if (presence <= 0.0 || h >= middle) {
            continue;
        }
        let through = p.xz + to_light.xz * ((middle - h) / to_light.y);
        let e = anvil_distance(i, through);
        depth += ANVIL_DEPTH * presence * (1.0 - smoothstep(1.0 - 2.0 * ANVIL_RIM, 1.0, e));
    }
    return depth;
}

// Extinction of the storms' rain at a point below the cloud base, 1/m.
// `fallen` is how far down from the base the point is (0 to 1): the rain
// trails behind its cloud as the showers do.
fn storm_rain(xz: vec2<f32>, fallen: f32) -> f32 {
    var extinction = 0.0;
    let source = xz + clouds.storm_trail * fallen * fallen;
    for (var i = 0u; i < clouds.storm_count; i++) {
        let rain = clouds.storms[i].rain;
        let radius = clouds.storms[i].tower.z;
        let d = distance(source, rain.xy);
        extinction += rain.z * (1.0 - smoothstep(RAIN_CORE.x * radius, RAIN_CORE.y * radius, d));
    }
    return extinction;
}

// The stretch of origin + t * dir, within [start, to], that can hold storm
// cloud: inside the circles round the cells' towers and anvils. x > y when
// there is none.
fn storm_reach(origin: vec3<f32>, dir: vec3<f32>, start: f32, to: f32) -> vec2<f32> {
    var reach = vec2(STORM_FAR, -STORM_FAR);
    let a = dot(dir.xz, dir.xz);
    for (var i = 0u; i < clouds.storm_count; i++) {
        for (var part = 0u; part < 2u; part++) {
            var center = clouds.storms[i].tower.xy;
            var radius = clouds.storms[i].tower.z;
            if (part == 1u) {
                if (clouds.storms[i].state.w <= 0.0) {
                    continue;
                }
                center = clouds.storms[i].anvil.xy;
                radius = max(clouds.storms[i].anvil.z, clouds.storms[i].anvil.w);
            }
            let rel = origin.xz - center;
            let c = dot(rel, rel) - radius * radius;
            var hit = vec2(start, to);
            if (a < 1e-8) {
                if (c > 0.0) {
                    continue;
                }
            } else {
                let b = dot(rel, dir.xz);
                let disc = b * b - a * c;
                if (disc <= 0.0) {
                    continue;
                }
                let root = sqrt(disc);
                hit = vec2(max((-b - root) / a, start), min((-b + root) / a, to));
            }
            if (hit.x < hit.y) {
                reach = vec2(min(reach.x, hit.x), max(reach.y, hit.y));
            }
        }
    }
    return reach;
}
