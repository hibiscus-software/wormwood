/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// How the wind moves a plant (`world::vegetation::wind`). The wind is the
// one field everything shares (`shaders/wind/field.wesl`): the same gust
// that flattens the grass reaches the tree standing in it.
//
// Three motions, each with its own onset, so a rising wind shows first in
// the leaves, then in the branches, then in the whole crown (as on the
// Beaufort scale: leaves rustle at 2 m/s, twigs move at 4, small trees
// sway at 9, whole trees at 15):
//
// - flutter: leaves and thin twigs shake about where they hang. A slow
//   sway in light air gives way to a fast tremble; two fixed frequencies
//   are crossfaded, so a change of speed never makes a phase jump.
// - limbs: each limb swings about the point where it leaves the trunk, by
//   an angle that grows with the square of the speed and shrinks with the
//   limb's stiffness, at its own frequency and phase.
// - trunk: the whole plant bends downwind from its foot and sways about
//   that lean, slowly if it is tall and quickly if it is small. Reeds
//   and weeds bend far more than trees.
//
// The generator stores what this needs in each vertex: its height on the
// plant, its place along its limb, a flutter weight, the limb's phase,
// pivot and stiffness, and the leaf's base (`tools/gen_trees`, `mesh`).

import super::super::wind::field::{WindField, gust_noise, gust_speed};

// Rewritten every frame (`world::vegetation::wind`). `water` is the water
// on the surfaces: x the soak, y the film, z how hard it rains, all 0 to
// 1.
struct PlantFrame {
    wind: WindField,
    water: vec4<f32>,
    // x, y: where this frame's fade pattern starts, in pixels (`fade.wesl`).
    fade: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<storage, read> frame: PlantFrame;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var gusts: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var gust_sampler: sampler;

const TAU: f32 = 6.2831853;

// This frame's shift of the fade pattern, in whole pixels.
fn fade_shift() -> vec2<u32> {
    return vec2<u32>(frame.fade.xy);
}

// Trunk: tip deflection as a share of the height, per (m/s)^2, and the
// share it levels off at.
const TRUNK_LEAN: f32 = 0.00025;
const TRUNK_LIMIT: f32 = 0.1;
// How much more than a tree a plant under about a metre bends.
const HERB_FLEX: f32 = 15.0;
// Limbs: bend in radians per (m/s)^2 for a limb with no stiffness, and
// the angle it levels off at. A limb is a beam held at the trunk: it
// bends most at its tip and not at all where it is thickest, it leans
// downwind more than it swings, and it swings slowly. (As a stiff arm
// turning about the trunk at 1 Hz, large limbs moved by a metre in a
// gale; real ones move by a hand's width.)
const LIMB_SWING: f32 = 0.0018;
const LIMB_LIMIT: f32 = 0.22;
// Flutter: metres at full weight, slow sway and fast tremble.
const FLUTTER_SLOW: f32 = 0.022;
const FLUTTER_FAST: f32 = 0.013;
// The wind is given at 2 m; it is stronger higher up (a log profile).
const HEIGHT_GAIN: f32 = 0.2;

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
}

// The wind a plant stands in: its speed at the crown (m/s), the wind's
// time (s) and the plant's own phase (0 to 1).
struct PlantWind {
    speed: f32,
    time: f32,
    phase: f32,
    direction: vec2<f32>,
}

// `root` is the plant's foot in the world, `height` its height in metres.
fn plant_wind(root: vec3<f32>, height: f32, previous: bool) -> PlantWind {
    let wind = frame.wind;
    let offset = select(wind.gust_offset, wind.previous_gust_offset, previous);
    let noise = gust_noise(gusts, gust_sampler, wind, root.xz, offset);
    var out: PlantWind;
    out.speed = gust_speed(wind, noise) * (1.0 + HEIGHT_GAIN * log(max(height, 2.0) / 2.0));
    out.time = select(wind.time, wind.previous_time, previous);
    out.phase = hash2(root.xz);
    out.direction = wind.direction;
    return out;
}

// The trunk's sway: how far a point at `share` of the plant's height
// (0 to 1) is carried, metres.
fn trunk_sway(w: PlantWind, height: f32, share: f32) -> vec3<f32> {
    let flex = 1.0 + HERB_FLEX * (1.0 - smoothstep(1.2, 3.2, height));
    let push = TRUNK_LEAN * w.speed * w.speed * flex;
    let lean = push / (1.0 + push / (TRUNK_LIMIT * sqrt(flex)));
    // A tall tree sways slowly, a sapling quickly: two sways, each at a
    // frequency of the plant's own (from its phase, never from the height,
    // which every vertex works out for itself and not quite alike: their
    // phases would drift apart), mixed by the height.
    let slow = TAU * ((0.3 + 0.25 * w.phase) * w.time + w.phase);
    let quick = TAU * ((1.1 + 0.5 * fract(7.0 * w.phase)) * w.time + 3.0 * w.phase);
    let tall = smoothstep(3.0, 12.0, height);
    let swing = lean * (0.35 + 0.5 * frame.wind.gustiness);
    let sway = mix(
        vec2<f32>(0.5 * sin(quick) + 0.2 * sin(1.37 * quick + 1.7), 0.35 * sin(0.83 * quick + 4.1)),
        vec2<f32>(0.45 * sin(slow) + 0.25 * sin(1.37 * slow + 1.7),
            0.3 * sin(0.83 * slow + 4.1) + 0.15 * sin(1.61 * slow)),
        tall,
    );
    let along = lean + swing * sway.x;
    let across = swing * sway.y;
    let h = clamp(share, 0.0, 1.0);
    let reach = height * h * h;
    let dir = w.direction;
    return vec3<f32>(dir.x * along - dir.y * across, 0.0, dir.y * along + dir.x * across) * reach;
}

// What a vertex of a plant mesh is, for the wind.
struct WindVertex {
    // Undisplaced, in the world.
    position: vec3<f32>,
    normal: vec3<f32>,
    // The plant's foot in the world and its scale.
    root: vec3<f32>,
    scale: f32,
    // Height of the vertex above the foot in the model, metres.
    local_height: f32,
    // Height share, place along the limb, flutter weight, limb phase.
    wind: vec4<f32>,
    // Where the limb leaves the trunk, in the world, and its stiffness.
    pivot: vec3<f32>,
    stiffness: f32,
    // The leaf's base in the model; rank, -1 on wood.
    leaf: vec4<f32>,
}

// How far the wind carries a vertex, metres in the world.
fn plant_motion(v: WindVertex, previous: bool) -> vec3<f32> {
    // The plant's height from one vertex: its height over its share.
    let height = clamp(v.local_height / max(v.wind.x, 1e-3), 0.3, 45.0) * v.scale;
    let w = plant_wind(v.root, height, previous);
    let dir = vec3<f32>(w.direction.x, 0.0, w.direction.y);
    let across = vec3<f32>(-w.direction.y, 0.0, w.direction.x);
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let speed2 = w.speed * w.speed;

    var moved = trunk_sway(w, height, v.wind.x);

    // The limb swings about its pivot.
    if v.wind.y > 0.0 {
        let reach = distance(v.position, v.pivot);
        let loose = 1.0 - 0.75 * clamp(v.stiffness, 0.0, 1.0);
        let push = LIMB_SWING * speed2 * loose;
        let angle = push / (1.0 + push / LIMB_LIMIT);
        let b = TAU * ((0.3 + 0.4 * v.wind.w) * w.time + v.wind.w + w.phase);
        let swing = sin(b) + 0.4 * sin(2.3 * b + 1.0);
        // The share of the tip's bend this far along the limb.
        let along = clamp(v.wind.y, 0.0, 1.0);
        moved += reach * angle * along * (dir * (0.55 + 0.25 * swing) + up * (0.15 * sin(0.9 * b + 2.0)));
    }

    // Leaves and thin twigs shake.
    let weight = v.wind.z * v.scale;
    if weight > 0.0 {
        let slow = smoothstep(0.3, 2.5, w.speed) * (1.0 - 0.6 * smoothstep(4.0, 10.0, w.speed));
        let fast = smoothstep(2.5, 9.0, w.speed);
        var phase = v.wind.w + v.wind.y;
        var first = across;
        var second = up;
        if v.leaf.w >= 0.0 {
            // A leaf turns about its own face; wood keeps its shape.
            phase = hash3(v.leaf.xyz);
            first = v.normal;
            second = normalize(cross(v.normal, up) + vec3<f32>(1e-4, 0.0, 0.0));
        }
        let p = TAU * (phase + w.phase);
        let s = TAU * w.time;
        moved += weight * (
            first * (FLUTTER_SLOW * slow * sin(1.3 * s + p) + FLUTTER_FAST * fast * sin(5.1 * s + 3.0 * p))
            + second * 0.6 * (FLUTTER_SLOW * slow * sin(1.9 * s + 1.7 * p) + FLUTTER_FAST * fast * sin(6.7 * s + 5.0 * p))
            // Sprays stream out downwind as it blows harder.
            + dir * 0.03 * smoothstep(2.0, 12.0, w.speed)
        );
    }
    return moved;
}
