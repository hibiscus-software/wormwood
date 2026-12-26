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
//!
//! A `spread` map (a sheet of smoke, dust or bullet holes) has no colour
//! under its clear texels: they are black. Averaged as they are, they
//! would darken every soft edge, at every level and between texels. Its
//! colour is averaged by its alpha instead, and each clear texel takes the
//! colour of what shows nearest to it.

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
    /// The clear texels of the source have no colour of their own (with
    /// `blend`): see [`spread_chain`].
    #[serde(default)]
    pub spread: bool,
}

impl Alpha {
    pub fn validate(&self) -> Result<(), String> {
        if self.spread && !self.blend {
            return Err("`spread` is for `blend` maps".to_owned());
        }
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

/// Alpha below this is a clear texel: half a step of eight bits.
const CLEAR: f32 = 0.5 / 255.0;

/// Full mip chain of the colour of a blended map whose clear texels are
/// black. `alpha` is its alpha chain, plainly averaged, from the same size.
/// Every level's colour is the average of the colours under it weighted by
/// their alpha, so nothing clear darkens it; then, from the smallest level
/// up, each clear texel takes the colour of the texel over it in the next
/// level, which is that of what shows near it.
pub fn spread_chain(base: LinearImage, alpha: &[LinearImage]) -> Vec<LinearImage> {
    assert_eq!(base.channels, 3, "colour channels");
    assert_eq!(
        (base.width, base.height),
        (alpha[0].width, alpha[0].height),
        "colour and alpha size"
    );
    let mut weighted = base;
    for (texel, a) in weighted
        .data
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(&alpha[0].data)
    {
        for c in texel {
            *c *= a;
        }
    }
    let mut levels = filter::mip_chain(weighted);
    assert_eq!(levels.len(), alpha.len(), "colour and alpha levels");
    for level in (0..levels.len()).rev() {
        let (below, above) = levels.split_at_mut(level + 1);
        let here = &mut below[level];
        let over = above.first();
        let width = here.width;
        for (index, texel) in here.data.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let a = alpha[level].data[index];
            if a >= CLEAR {
                for c in texel {
                    *c /= a;
                }
            } else if let Some(over) = over {
                let x = (index % width / 2).min(over.width - 1);
                let y = (index / width / 2).min(over.height - 1);
                texel.copy_from_slice(&over.data[(y * over.width + x) * 3..][..3]);
            }
        }
    }
    levels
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
            spread: false,
        };
        for level in blend.chain(base) {
            assert!(level.data.iter().all(|a| (a - 0.25).abs() < 1e-5));
        }
    }

    /// A sheet with one pale shape on black, clear round it: no level is
    /// darker than the shape where anything shows, and the clear texels
    /// beside it have its colour, not black.
    #[test]
    fn spread_colour_is_not_darkened_by_clear_texels() {
        let size = 16;
        let mut colour = vec![0.0; size * size * 3];
        let mut alpha = vec![0.0; size * size];
        for y in 5..9 {
            for x in 3..10 {
                let at = y * size + x;
                alpha[at] = if x == 3 { 0.25 } else { 1.0 };
                colour[at * 3..][..3].copy_from_slice(&[0.6, 0.5, 0.4]);
            }
        }
        let image = |channels, data| LinearImage {
            width: size,
            height: size,
            channels,
            data,
        };
        let alpha = filter::mip_chain(image(1, alpha));
        let plain = filter::mip_chain(image(3, colour.clone()));
        let spread = spread_chain(image(3, colour), &alpha);
        assert_eq!(spread.len(), 5);
        for (level, colours) in spread.iter().enumerate() {
            for texel in colours.data.chunks_exact(3) {
                for (got, want) in texel.iter().zip([0.6, 0.5, 0.4]) {
                    assert!((got - want).abs() < 1e-4, "level {level}: {texel:?}");
                }
            }
        }
        // Plain averaging had darkened the half-covered texels.
        assert!(
            plain[1]
                .data
                .chunks_exact(3)
                .any(|t| t[0] > 0.0 && t[0] < 0.5)
        );
        // A sheet with nothing on it stays black and whole.
        let none = filter::mip_chain(image(1, vec![0.0; size * size]));
        let empty = spread_chain(image(3, vec![0.0; size * size * 3]), &none);
        assert!(empty.iter().all(|l| l.data.iter().all(|c| *c == 0.0)));
        assert!(
            Alpha {
                cutoff: 0.5,
                blend: false,
                spread: true
            }
            .validate()
            .is_err()
        );
    }
}
