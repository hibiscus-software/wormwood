/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Alpha for cut-out colour maps (hair cards). The alpha channel of the
//! source is filtered on its own and each mip level is scaled so that the
//! share of texels above the material's cutoff stays what it is at full
//! size: plain averaging thins fine strands until they vanish at distance.
//!
//! A `blend` map (glass, a clear window in a canvas top) holds an opacity,
//! not a cut-out: its alpha is area-averaged and left alone.

use serde::Deserialize;

use crate::filter::{self, LinearImage};

/// Keeps the source's alpha channel in a `Bc7Srgb` job.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Alpha {
    /// The alpha cutoff the material tests against, 0 to 1.
    pub cutoff: f32,
    /// The alpha is an opacity for a blended material: every mip is the
    /// plain area average, with no scaling to `cutoff`.
    #[serde(default)]
    pub blend: bool,
}

impl Alpha {
    pub fn validate(&self) -> Result<(), String> {
        if self.cutoff > 0.0 && self.cutoff < 1.0 {
            Ok(())
        } else {
            Err(format!("alpha cutoff {} is not inside 0..1", self.cutoff))
        }
    }

    /// Full mip chain of a one-channel alpha image, as this map needs it.
    pub fn chain(&self, base: LinearImage) -> Vec<LinearImage> {
        if self.blend {
            assert_eq!(base.channels, 1, "alpha is one channel");
            filter::mip_chain(base)
        } else {
            chain(base, self.cutoff)
        }
    }
}

/// Share of texels whose alpha times `scale` reaches `cutoff`.
fn coverage(image: &LinearImage, cutoff: f32, scale: f32) -> f64 {
    let covered = image.data.iter().filter(|&&a| a * scale >= cutoff).count();
    covered as f64 / image.data.len() as f64
}

/// Full mip chain of a one-channel alpha image, every level scaled to the
/// coverage of level 0 at `cutoff`.
pub fn chain(base: LinearImage, cutoff: f32) -> Vec<LinearImage> {
    assert_eq!(base.channels, 1, "alpha is one channel");
    let wanted = coverage(&base, cutoff, 1.0);
    let mut levels = filter::mip_chain(base);
    for level in levels.iter_mut().skip(1) {
        // Coverage falls as the scale falls: bisect for the scale that
        // gives the wanted share.
        let (mut low, mut high) = (0.0f32, 16.0f32);
        for _ in 0..24 {
            let middle = 0.5 * (low + high);
            if coverage(level, cutoff, middle) > wanted {
                high = middle;
            } else {
                low = middle;
            }
        }
        let scale = 0.5 * (low + high);
        for a in &mut level.data {
            *a = (*a * scale).clamp(0.0, 1.0);
        }
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mostly clear with scattered soft texels: thin strands, as an atlas
    /// has them once filtered.
    fn strands(size: usize) -> LinearImage {
        let mut state = 0x2545_f491u32;
        let data = (0..size * size)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state as f32 / u32::MAX as f32).powi(4)
            })
            .collect();
        LinearImage {
            width: size,
            height: size,
            channels: 1,
            data,
        }
    }

    #[test]
    fn coverage_survives_the_mip_chain() {
        let cutoff = 0.3;
        let base = strands(256);
        let wanted = coverage(&base, cutoff, 1.0);
        let plain = filter::mip_chain(base.clone());
        // Averaging alone loses most of it within three levels.
        assert!(coverage(&plain[3], cutoff, 1.0) < 0.5 * wanted);
        let kept = chain(base, cutoff);
        for level in &kept[..5] {
            let got = coverage(level, cutoff, 1.0);
            assert!((got - wanted).abs() < 0.03, "{got} vs {wanted}");
        }
        assert!(
            kept.iter()
                .all(|l| l.data.iter().all(|a| (0.0..=1.0).contains(a)))
        );
    }

    /// A blended map keeps its mean opacity; a cut-out would be scaled.
    #[test]
    fn blend_alpha_is_only_averaged() {
        let base = LinearImage {
            width: 16,
            height: 16,
            channels: 1,
            data: vec![0.25; 256],
        };
        let blend = Alpha {
            cutoff: 0.5,
            blend: true,
        };
        for level in blend.chain(base) {
            assert!(level.data.iter().all(|a| (a - 0.25).abs() < 1e-5));
        }
    }
}
