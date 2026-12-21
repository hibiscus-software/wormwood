/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Rain on standing water: every drop that lands sends out a ring.
//
// The water is divided into cells. Each cell has one drop per period, at a
// new place every time (a hash of the cell and the period's number), and
// in light rain only a share of the cells have one. The ring is a crest
// with a trough on either side that runs outwards, slowing and dying as it
// goes. `ripple_slope` sums the rings that can reach a point (its own cell
// and the eight around it) and returns the slope of the water there, which
// the surface that holds the water turns into a normal.

import super::super::grass::hash::{pcg3d, unit};

const PI: f32 = 3.14159265358979;
// Edge of a cell, metres, and the seconds between its drops.
const RIPPLE_CELL: f32 = 0.2;
const RIPPLE_PERIOD: f32 = 0.9;
// How far a ring runs, metres (less than a cell, so the neighbours are
// enough), and the half-width of its crest.
const RIPPLE_REACH: f32 = 0.19;
const RIPPLE_WIDTH: f32 = 0.011;
// Height of the crest when the ring starts, metres.
const RIPPLE_HEIGHT: f32 = 0.0018;

// The slope of the water (rise per metre along world X and Z) at `xz`
// from the rings of the rain. `time` is in seconds; `activity` is the
// share of cells with a drop in a period, 0 to 1.
fn ripple_slope(xz: vec2<f32>, time: f32, activity: f32) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    if (activity <= 0.0) {
        return slope;
    }
    let base = floor(xz / RIPPLE_CELL);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let cell = base + vec2<f32>(f32(i), f32(j));
            let key = bitcast<vec2<u32>>(vec2<i32>(cell));
            let h = pcg3d(vec3<u32>(key, 0x71u));
            let periods = time / RIPPLE_PERIOD + unit(h.x);
            let number = floor(periods);
            let t = periods - number;
            let h2 = pcg3d(vec3<u32>(key, u32(number) + h.y));
            if (unit(h2.z) >= activity) {
                continue;
            }
            let centre = (cell + vec2<f32>(unit(h2.x), unit(h2.y))) * RIPPLE_CELL;
            let d = xz - centre;
            let r = length(d);
            // The ring slows as it spreads.
            let x = (r - RIPPLE_REACH * sqrt(t)) / RIPPLE_WIDTH;
            if (abs(x) > 3.0 || r < 1e-5) {
                continue;
            }
            // Height A cos(pi x) exp(-x^2): its slope along the radius.
            let fade = (1.0 - t) * (1.0 - t) * smoothstep(0.0, 0.08, t);
            let along = -(PI * sin(PI * x) + 2.0 * x * cos(PI * x)) * exp(-x * x);
            slope += (d / r) * (RIPPLE_HEIGHT / RIPPLE_WIDTH * fade * along);
        }
    }
    return slope;
}
