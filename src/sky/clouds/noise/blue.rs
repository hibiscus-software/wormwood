/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Blue noise for the ray-march jitter: a tileable threshold map made by
//! void-and-cluster (Ulichney 1993). Every value appears once, and close
//! pixels get distant values, so the jitter error is pushed to high spatial
//! frequencies, where the temporal accumulation and TAA remove it. The
//! shader animates it per frame by adding the golden ratio.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// Edge of the tile, texels.
pub const BLUE_NOISE_SIZE: u32 = 64;
/// Width of the Gaussian energy filter, texels (Ulichney's 1.5).
const SIGMA: f32 = 1.5;
/// Share of pixels set in the initial pattern.
const INITIAL_SHARE: f32 = 0.1;

/// Ranks 0..size² of a void-and-cluster threshold map, row-major.
pub fn void_and_cluster(size: u32, seed: u32) -> Vec<u32> {
    let side = size as usize;
    let count = side * side;
    // Gaussian of the toroidal distance between two pixels, by offset.
    let mut kernel = vec![0f32; count];
    for dy in 0..side {
        for dx in 0..side {
            let x = dx.min(side - dx) as f32;
            let y = dy.min(side - dy) as f32;
            kernel[dy * side + dx] = (-(x * x + y * y) / (2.0 * SIGMA * SIGMA)).exp();
        }
    }
    let mut energy = vec![0f32; count];
    let mut set = vec![false; count];
    let splat = |energy: &mut [f32], at: usize, sign: f32| {
        let (ax, ay) = (at % side, at / side);
        for y in 0..side {
            let dy = (y + side - ay) % side;
            for x in 0..side {
                let dx = (x + side - ax) % side;
                energy[y * side + x] += sign * kernel[dy * side + dx];
            }
        }
    };
    // The tightest cluster is the set pixel with the most energy; the
    // largest void the unset pixel with the least.
    let tightest = |energy: &[f32], set: &[bool]| {
        (0..count)
            .filter(|&i| set[i])
            .max_by(|&a, &b| energy[a].total_cmp(&energy[b]))
    };
    let largest_void = |energy: &[f32], set: &[bool]| {
        (0..count)
            .filter(|&i| !set[i])
            .min_by(|&a, &b| energy[a].total_cmp(&energy[b]))
    };

    // Initial pattern: random points, then moved from clusters into voids
    // until the move would put a point back where it came from.
    let mut state = seed.max(1);
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let initial = ((count as f32) * INITIAL_SHARE) as usize;
    let mut placed = 0;
    while placed < initial {
        let i = random() as usize % count;
        if !set[i] {
            set[i] = true;
            splat(&mut energy, i, 1.0);
            placed += 1;
        }
    }
    // Converges in a few hundred swaps; the cap only guards against a cycle.
    for _ in 0..count {
        let Some(cluster) = tightest(&energy, &set) else {
            break;
        };
        set[cluster] = false;
        splat(&mut energy, cluster, -1.0);
        let Some(void) = largest_void(&energy, &set) else {
            break;
        };
        set[void] = true;
        splat(&mut energy, void, 1.0);
        if void == cluster {
            break;
        }
    }
    let prototype = set.clone();
    let prototype_energy = energy.clone();

    let mut rank = vec![0u32; count];
    // Phase 1: remove the tightest cluster of the prototype, ranking down.
    let mut remaining = initial;
    while let Some(cluster) = tightest(&energy, &set) {
        remaining -= 1;
        rank[cluster] = remaining as u32;
        set[cluster] = false;
        splat(&mut energy, cluster, -1.0);
    }
    // Phase 2: from the prototype, fill the largest void, ranking up.
    let mut set = prototype;
    let mut energy = prototype_energy;
    let mut next = initial;
    while let Some(void) = largest_void(&energy, &set) {
        rank[void] = next as u32;
        next += 1;
        set[void] = true;
        splat(&mut energy, void, 1.0);
    }
    rank
}

/// The threshold map as an R8 image (value = rank / size²), sampled with
/// `textureLoad` (no filtering).
pub fn blue_noise_image(size: u32, seed: u32) -> Image {
    let count = (size * size) as f32;
    let data = void_and_cluster(size, seed)
        .into_iter()
        .map(|rank| ((rank as f32 + 0.5) / count * 255.0) as u8)
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_are_a_permutation_with_little_low_frequency_energy() {
        let size = 32usize;
        let ranks = void_and_cluster(size as u32, 7);
        let mut sorted = ranks.clone();
        sorted.sort_unstable();
        assert!(sorted.iter().enumerate().all(|(i, &r)| r as usize == i));
        // 4x4 block means of blue noise sit much closer to the global mean
        // than those of white noise (whose block standard deviation is
        // 0.289 / 4 = 0.072 of the range): under half of it.
        let n = (size * size) as f32;
        let mut deviations = Vec::new();
        for by in 0..size / 4 {
            for bx in 0..size / 4 {
                let mut sum = 0.0;
                for y in 0..4 {
                    for x in 0..4 {
                        sum += ranks[(by * 4 + y) * size + bx * 4 + x] as f32 / n;
                    }
                }
                deviations.push(sum / 16.0 - 0.5);
            }
        }
        let rms = (deviations.iter().map(|d| d * d).sum::<f32>() / deviations.len() as f32).sqrt();
        assert!(rms < 0.5 * 0.072, "block rms {rms}");
    }
}
