/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Lightning channels: one camera-facing quad per straight piece of a
// ground flash's channel (`weather::storm::lightning::bolt`), added to the
// scene after the temporal anti-aliasing (a stroke lasts a frame or two;
// the history would smear it over ten) and before bloom, which gives the
// channel its glare.
//
// A piece carries its light per metre of channel, cd/m, for this frame.
// The channel itself is centimetres wide and its luminous sheath a few
// tenths of a metre, far less than a pixel at any distance: the quad is as
// wide as the sheath but never narrower than MIN_PIXELS, and its luminance
// is the light per metre spread over the width drawn, so a channel is as
// bright as a whole whatever its size on screen.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Width of the luminous sheath, metres, and the narrowest it is drawn,
// pixels.
const CHANNEL_WIDTH: f32 = 0.3;
const MIN_PIXELS: f32 = 2.2;
// A branch is drawn narrower than the channel, down to this share of its
// width for the faintest: the glare that widens a channel on film and in
// the eye grows with its light.
const BRANCH_WIDTH: f32 = 0.45;
// The quad reaches this many half-widths to each side: the profile across
// it is a Gaussian, exp(-2 x^2) with x in half-widths, whose integral is
// PROFILE_AREA half-widths.
const QUAD_REACH: f32 = 2.0;
const PROFILE_AREA: f32 = 1.2533;
// Colour of the channel: white with the blue-violet of ionised air
// (luminance 1).
const CHANNEL_COLOR: vec3<f32> = vec3<f32>(0.9, 0.94, 1.18);
// Brightest the main channel is written on its axis, in exposed units (1
// is white): past this only the bloom would grow. At night every part of
// a channel is thousands of times over white, and a camera or an eye
// still tells the branches from the channel by their glare: a branch's
// limit is lower by its light relative to the channel, to this power.
const MAX_EXPOSED: f32 = 48.0;
const BRANCH_GLARE: f32 = 0.6;

struct BoltOutput {
    @builtin(position) position: vec4<f32>,
    // Across the channel, in half-widths.
    @location(0) across: f32,
    // Luminance on the axis, cd/m², and the most it is written at.
    @location(1) @interpolate(flat) luminance: f32,
    @location(2) @interpolate(flat) limit: f32,
}

@vertex
fn vertex(
    @builtin(vertex_index) vertex: u32,
    // From (world) and the light per metre, cd/m.
    @location(0) start: vec4<f32>,
    // To (world) and the piece's light relative to the main channel's.
    @location(1) end: vec4<f32>,
) -> BoltOutput {
    // Two triangles: (-1,0) (1,0) (1,1) and (-1,0) (1,1) (-1,1).
    let x = select(-1.0, 1.0, vertex == 1u || vertex == 2u || vertex == 4u);
    let y = select(0.0, 1.0, vertex == 2u || vertex == 4u || vertex == 5u);

    let axis = end.xyz - start.xyz;
    let span = max(length(axis), 1e-3);
    let dir = axis / span;
    let middle = 0.5 * (start.xyz + end.xyz);
    let to_eye = view.world_position - middle;
    let range = max(length(to_eye), 1e-3);
    var side = cross(dir, to_eye / range);
    let side_length = length(side);
    side = select(vec3(1.0, 0.0, 0.0), side / side_length, side_length > 1e-4);

    // Angle one pixel spans (clip_from_view[1][1] is 1 / tan(fov / 2)).
    let pixel = 2.0 / (view.clip_from_view[1][1] * view.viewport.w);
    let relative = clamp(end.w, 0.0, 1.0);
    let narrow = mix(BRANCH_WIDTH, 1.0, sqrt(relative));
    let half = max(0.5 * CHANNEL_WIDTH, 0.5 * MIN_PIXELS * narrow * pixel * range);
    // Rounded past both ends, so pieces join at a bend.
    let along = mix(-half, span + half, y);
    let world = start.xyz + dir * along + side * (x * QUAD_REACH * half);

    var out: BoltOutput;
    out.position = position_world_to_clip(world);
    out.across = x * QUAD_REACH;
    out.luminance = start.w / (PROFILE_AREA * half);
    out.limit = MAX_EXPOSED * pow(relative, BRANCH_GLARE);
    return out;
}

@fragment
fn fragment(in: BoltOutput) -> @location(0) vec4<f32> {
    let profile = exp(-2.0 * in.across * in.across);
    let exposed = min(in.luminance * view.exposure, in.limit) * profile;
    return vec4(CHANNEL_COLOR * exposed, 0.0);
}
