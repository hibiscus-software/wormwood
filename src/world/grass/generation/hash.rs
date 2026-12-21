/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The blade hash, bit-identical to `shaders/grass/hash.wesl`: integer PCG3D
//! (Jarzynski and Olano, "Hash Functions for GPU Rendering", 2020). Integer
//! arithmetic wraps the same way in Rust and WGSL, so the mirror computes
//! exactly the values the GPU uses.

/// PCG3D on three 32-bit words.
pub fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let [mut x, mut y, mut z] = v.map(|w| w.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    x = x.wrapping_add(y.wrapping_mul(z));
    y = y.wrapping_add(z.wrapping_mul(x));
    z = z.wrapping_add(x.wrapping_mul(y));
    x ^= x >> 16;
    y ^= y >> 16;
    z ^= z >> 16;
    x = x.wrapping_add(y.wrapping_mul(z));
    y = y.wrapping_add(z.wrapping_mul(x));
    z = z.wrapping_add(x.wrapping_mul(y));
    [x, y, z]
}

/// A word as a float in [0, 1), from its top 24 bits (exact in f32).
pub fn unit(word: u32) -> f32 {
    (word >> 8) as f32 / 16_777_216.0
}

/// Three unit floats from three words.
pub fn unit3(v: [u32; 3]) -> [f32; 3] {
    pcg3d(v).map(unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        // Pinned so a change on either side (Rust or WGSL) is noticed.
        // Reference values from an independent Python implementation.
        assert_eq!(
            pcg3d([0, 0, 0]),
            [2_611_992_518, 2_833_812_075, 1_058_359_340]
        );
        assert_eq!(
            pcg3d([1, 2, 3]),
            [4_204_755_366, 1_223_881_804, 1_500_469_937]
        );
    }

    #[test]
    fn unit_is_uniform() {
        let mut buckets = [0u32; 10];
        for i in 0..100_000u32 {
            let u = unit3([i, 7, 11])[0];
            assert!((0.0..1.0).contains(&u));
            buckets[(u * 10.0) as usize] += 1;
        }
        for count in buckets {
            assert!((9_500..10_500).contains(&count), "{buckets:?}");
        }
    }
}
