/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Seeded randomness that is a pure function of its inputs, so the weather
//! at any moment depends only on the seed and the time.

/// SplitMix64 finaliser: a well-mixed 64-bit hash.
pub fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Uniform value in [0, 1) for (seed, stream, index).
pub fn unit(seed: u64, stream: u64, index: i64) -> f64 {
    let h = mix(seed ^ mix(stream.wrapping_mul(0x632b_e59b_d9b4_e019) ^ index as u64));
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth value noise over time in [-1, 1]: random knots every `period`
/// hours joined by a quintic, so the value and its rate of change are
/// continuous.
pub fn smooth(seed: u64, stream: u64, hours: f64, period: f64) -> f32 {
    let x = hours / period;
    let i = x.floor();
    let f = x - i;
    let a = unit(seed, stream, i as i64) * 2.0 - 1.0;
    let b = unit(seed, stream, i as i64 + 1) * 2.0 - 1.0;
    let t = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    (a + (b - a) * t) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_spread() {
        assert_eq!(unit(7, 1, 42), unit(7, 1, 42));
        assert_ne!(unit(7, 1, 42), unit(8, 1, 42));
        let mean: f64 = (0..10_000).map(|i| unit(3, 2, i)).sum::<f64>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
    }

    #[test]
    fn smooth_is_continuous() {
        let mut previous = smooth(1, 1, 0.0, 6.0);
        for step in 1..10_000 {
            let now = smooth(1, 1, step as f64 * 0.01, 6.0);
            assert!((now - previous).abs() < 0.01);
            assert!((-1.0..=1.0).contains(&now));
            previous = now;
        }
    }
}
