/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The high cloud layer: cirrus that merges into an altostratus sheet as its
// cover closes, a thin shell at HIGH_CLOUD_HEIGHT drawn by the cloud
// composite behind the volumetric layer.
//
// Its pattern is read from the weather map's channels (uniform noise fields
// that tile) in the frame of the wind at its height: along the wind the
// lookups are stretched many times, so the fields become streaks. The frame
// slides along the wind, so the layer drifts at its own speed and direction.

import package::shaders::sky::ambient_types::HIGH_CLOUD_HEIGHT;

const FRAC_1_4PI: f32 = 0.0795774715459477;

// Optical depth straight through the layer where it is densest: for cirrus,
// and for a closed altostratus sheet.
const CIRRUS_DEPTH: f32 = 0.3;
const SHEET_DEPTH: f32 = 1.5;
// The cover at which streaks start to merge into a sheet, and at which
// they have.
const SHEET_COVER: vec2<f32> = vec2(0.45, 0.85);
// Metres per repeat of each lookup, along and across the wind: the patches
// the layer comes in, its fibres and the strands in them. The layer's
// travel wraps at a whole number of each along the wind
// (`sky::clouds::weather::HIGH_WRAP_METRES`).
const PATCH_PERIOD: vec2<f32> = vec2(600000.0, 300000.0);
const FIBRE_PERIOD: vec2<f32> = vec2(60000.0, 12000.0);
const STRAND_PERIOD: vec2<f32> = vec2(20000.0, 4000.0);
// The fibres are bent across the wind by the patch pattern, by up to half
// this many metres, so they curve instead of running ruler-straight.
const BEND: f32 = 9000.0;
// A lookup fades to its mean as a pixel's footprint on the layer grows from
// the first to the second of these, metres (the map has no mips).
const FIBRE_FADE: vec2<f32> = vec2(400.0, 1600.0);
const STRAND_FADE: vec2<f32> = vec2(60.0, 240.0);
// Half-width of the ramp from clear to cloud in the pattern's value.
const EDGE: f32 = 0.15;
// The slant path through the layer is at most this many times its depth.
const MAX_SLANT: f32 = 5.0;
// Ice crystals scatter forwards more than droplets: Henyey-Greenstein lobes
// and their mix.
const PHASE_FORWARD: f32 = 0.85;
const PHASE_BACK: f32 = -0.2;
const PHASE_MIX: f32 = 0.85;

// Distance along a ray from height `eye_height` to the layer, on a planet
// of radius `radius` (height to second order, as the medium measures it).
// Negative when the eye is above the layer.
fn high_distance(eye_height: f32, ray: vec3<f32>, radius: f32) -> f32 {
    let c = eye_height - HIGH_CLOUD_HEIGHT;
    if (c >= 0.0) {
        return -1.0;
    }
    let a = dot(ray.xz, ray.xz) / (2.0 * radius);
    let b = ray.y;
    let root = sqrt(b * b - 4.0 * a * c);
    // The root past the eye, written to avoid cancellation.
    if (b >= 0.0) {
        return -2.0 * c / (b + root);
    }
    return (root - b) / max(2.0 * a, 1e-12);
}

// The layer's optical depth straight through it at the world position
// `position` (XZ), for a pixel that covers `footprint` metres of it.
fn high_depth(
    map: texture_2d<f32>,
    map_sampler: sampler,
    position: vec2<f32>,
    axis: vec2<f32>,
    travel: f32,
    cover: f32,
    footprint: f32,
) -> f32 {
    // Along and across the wind.
    let p = vec2(dot(position, axis) - travel, dot(position, vec2(-axis.y, axis.x)));
    let large = textureSampleLevel(map, map_sampler, p / PATCH_PERIOD, 0.0);
    let patches = large.r;
    let bent = p + vec2(0.0, (large.a - 0.5) * BEND);
    var fibre = textureSampleLevel(map, map_sampler, bent / FIBRE_PERIOD, 0.0).a;
    var strand = textureSampleLevel(map, map_sampler, bent / STRAND_PERIOD, 0.0).g;
    fibre = mix(fibre, 0.5, smoothstep(FIBRE_FADE.x, FIBRE_FADE.y, footprint));
    strand = mix(strand, 0.5, smoothstep(STRAND_FADE.x, STRAND_FADE.y, footprint));
    let streaks = 0.6 * fibre + 0.4 * strand;
    // Streaks carry the pattern of cirrus; a sheet keeps them as texture.
    let sheet = smoothstep(SHEET_COVER.x, SHEET_COVER.y, cover);
    let value = mix(0.5 * (patches + streaks), 0.8 * patches + 0.2 * streaks, sheet);
    let threshold = 1.0 - cover;
    let density = smoothstep(threshold - EDGE, threshold + EDGE, value)
        * clamp(cover * 20.0, 0.0, 1.0);
    return density * (0.5 + streaks) * mix(CIRRUS_DEPTH, SHEET_DEPTH, sheet);
}

// How much longer the path through the layer is for a ray at `cosine` to
// its vertical.
fn high_slant(cosine: f32) -> f32 {
    return 1.0 / max(cosine, 1.0 / MAX_SLANT);
}

fn henyey_greenstein(cos_theta: f32, g: f32) -> f32 {
    let denom = 1.0 + g * g - 2.0 * g * cos_theta;
    return FRAC_1_4PI * (1.0 - g * g) / (denom * sqrt(denom));
}

fn high_phase(cos_theta: f32) -> f32 {
    return mix(
        henyey_greenstein(cos_theta, PHASE_BACK),
        henyey_greenstein(cos_theta, PHASE_FORWARD),
        PHASE_MIX,
    );
}
