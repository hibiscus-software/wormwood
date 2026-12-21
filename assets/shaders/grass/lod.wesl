/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Thinning with distance. Mirror of `world::grass::settings`: the share of
// slots drawn at a distance, how a blade of a given rank grows in as that
// share passes its rank, and how thinned blades widen.

const FADE_BAND: f32 = 0.3;
const FAR_FADE: f32 = 0.3;
const MAX_WIDEN: f32 = 3.0;

fn density_fraction(distance: f32, near: f32, far: f32) -> f32 {
    let thin = min(near / max(distance, 1e-3), 1.0);
    return thin * (1.0 - smoothstep(far * (1.0 - FAR_FADE), far, distance));
}

fn presence(rank: f32, fraction: f32) -> f32 {
    return smoothstep(rank, rank * (1.0 + FADE_BAND) + 1e-4, fraction);
}

fn widen(fraction: f32) -> f32 {
    return min(1.0 / sqrt(max(fraction, 1e-4)), MAX_WIDEN);
}
