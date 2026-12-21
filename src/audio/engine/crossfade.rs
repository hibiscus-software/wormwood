/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Crossfading along a ladder of loops (the wind's, the rain's): every
//! rung stands for one strength, all of them play, and the two around the
//! strength now are heard, with equal power between them.

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Weights of a ladder's rungs for a strength `value`. `rungs` are the
/// strengths the rungs stand for, rising and above zero. Between two rungs
/// the weights are equal-power on a logarithmic scale; above the last it
/// plays alone; below the first it fades out, to silence at `silence`.
pub fn ladder_weights<const N: usize>(rungs: [f32; N], silence: f32, value: f32) -> [f32; N] {
    let mut weights = [0.0; N];
    let (first, last) = (rungs[0], rungs[N - 1]);
    if value <= first {
        weights[0] = smoothstep(silence, first, value);
        return weights;
    }
    if value >= last {
        weights[N - 1] = 1.0;
        return weights;
    }
    let rung = rungs
        .windows(2)
        .position(|pair| value < pair[1])
        .unwrap_or(N - 2);
    let (low, high) = (rungs[rung].ln(), rungs[rung + 1].ln());
    let t = ((value.ln() - low) / (high - low)).clamp(0.0, 1.0);
    let angle = t * std::f32::consts::FRAC_PI_2;
    weights[rung] = angle.cos();
    weights[rung + 1] = angle.sin();
    weights
}
