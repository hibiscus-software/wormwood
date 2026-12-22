/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Source decoding. Every source is area-resampled straight into the largest
//! output size while it is decoded, in linear light.

mod height_tiff;
mod openexr;
mod raster;

use std::path::Path;

use crate::{color::Transfer, filter::LinearImage};

fn is_exr(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exr"))
}

/// Pixel size of the source, read from its header only.
pub fn dimensions(path: &Path) -> Result<(usize, usize), String> {
    if is_exr(path) {
        openexr::dimensions(path)
    } else {
        raster::dimensions(path)
    }
}

/// Decodes `path` and resamples it to `width × height` linear RGB.
pub fn load(
    path: &Path,
    transfer: Transfer,
    width: usize,
    height: usize,
) -> Result<LinearImage, String> {
    if is_exr(path) {
        if transfer != Transfer::Linear {
            return Err(format!(
                "{}: EXR data is linear; set `transfer: Linear`",
                path.display()
            ));
        }
        openexr::load(path, width, height)
    } else {
        raster::load(path, transfer, width, height)
    }
}

/// Decodes channel 0 of a raster source as linear data and resamples it to
/// `width × height` (one channel).
pub fn load_channel(path: &Path, width: usize, height: usize) -> Result<LinearImage, String> {
    if is_exr(path) {
        return Err(format!(
            "{}: single-channel maps are read from PNG, JPEG or TIFF",
            path.display()
        ));
    }
    raster::load_channel(path, width, height)
}

/// Decodes the alpha channel of a raster source and resamples it to
/// `width × height` (one channel).
pub fn load_alpha(path: &Path, width: usize, height: usize) -> Result<LinearImage, String> {
    if is_exr(path) {
        return Err(format!(
            "{}: alpha is read from PNG or TIFF",
            path.display()
        ));
    }
    raster::load_alpha(path, width, height)
}

/// Number of log2-luminance histogram bins in [`HdrStats`], covering
/// 2^-40 .. 2^24.
pub const HISTOGRAM_BINS: usize = 64;
/// log2 of the lower edge of bin 0.
pub const HISTOGRAM_MIN_LOG2: i32 = -40;

/// Statistics of an HDR source, gathered at full resolution while streaming.
#[derive(Debug, Clone)]
pub struct HdrStats {
    /// Largest value of each channel over the whole source.
    pub max_channel: [f32; 3],
    /// Largest Rec. 709 luminance over the whole source.
    pub max_luminance: f32,
    /// Texels whose largest channel equals the global largest channel value
    /// (a plateau there means the source is clipped).
    pub texels_at_max: u64,
    /// Texels with any channel at or above 1.0 (an LDR-style clip level).
    pub texels_at_or_above_one: u64,
    /// Texels with zero luminance.
    pub zero_texels: u64,
    pub texels: u64,
    /// Texel counts by `floor(log2 Y)`, from [`HISTOGRAM_MIN_LOG2`]
    /// (lower values land in bin 0, higher in the last bin).
    pub histogram: [u64; HISTOGRAM_BINS],
}

/// Per-chunk partial statistics.
#[derive(Clone, Copy)]
struct Partial {
    max: [f32; 3],
    max_y: f32,
    peak: f32,
    at_peak: u64,
    at_one: u64,
    zero: u64,
    histogram: [u64; HISTOGRAM_BINS],
}

impl Partial {
    const EMPTY: Self = Self {
        max: [0.0; 3],
        max_y: 0.0,
        peak: 0.0,
        at_peak: 0,
        at_one: 0,
        zero: 0,
        histogram: [0; HISTOGRAM_BINS],
    };

    fn add(mut self, p: &[f32]) -> Self {
        for c in 0..3 {
            self.max[c] = self.max[c].max(p[c]);
        }
        let y = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
        self.max_y = self.max_y.max(y);
        let m = p[0].max(p[1]).max(p[2]);
        if m > self.peak {
            self.peak = m;
            self.at_peak = 1;
        } else if m == self.peak {
            self.at_peak += 1;
        }
        if m >= 1.0 {
            self.at_one += 1;
        }
        if y > 0.0 {
            let bin =
                (y.log2().floor() as i32 - HISTOGRAM_MIN_LOG2).clamp(0, HISTOGRAM_BINS as i32 - 1);
            self.histogram[bin as usize] += 1;
        } else {
            self.zero += 1;
        }
        self
    }

    fn merge(mut self, other: Self) -> Self {
        for c in 0..3 {
            self.max[c] = self.max[c].max(other.max[c]);
        }
        self.max_y = self.max_y.max(other.max_y);
        if other.peak > self.peak {
            self.peak = other.peak;
            self.at_peak = other.at_peak;
        } else if other.peak == self.peak {
            self.at_peak += other.at_peak;
        }
        self.at_one += other.at_one;
        self.zero += other.zero;
        for (a, b) in self.histogram.iter_mut().zip(other.histogram) {
            *a += b;
        }
        self
    }
}

impl HdrStats {
    fn new() -> Self {
        Self::from_partial(Partial::EMPTY, 0)
    }

    fn from_partial(p: Partial, texels: u64) -> Self {
        Self {
            max_channel: p.max,
            max_luminance: p.max_y,
            texels_at_max: p.at_peak,
            texels_at_or_above_one: p.at_one,
            zero_texels: p.zero,
            texels,
            histogram: p.histogram,
        }
    }

    fn partial(&self) -> Partial {
        Partial {
            max: self.max_channel,
            max_y: self.max_luminance,
            peak: self.max_channel[0]
                .max(self.max_channel[1])
                .max(self.max_channel[2]),
            at_peak: self.texels_at_max,
            at_one: self.texels_at_or_above_one,
            zero: self.zero_texels,
            histogram: self.histogram,
        }
    }

    /// Folds in `data`, consecutive RGB texels.
    fn observe(&mut self, data: &[f32]) {
        use rayon::prelude::*;
        let chunk = data
            .par_chunks(3)
            .fold(|| Partial::EMPTY, Partial::add)
            .reduce(|| Partial::EMPTY, Partial::merge);
        let texels = self.texels + (data.len() / 3) as u64;
        *self = Self::from_partial(self.partial().merge(chunk), texels);
    }

    /// Luminance below which `fraction` of the non-zero texels lie, to the
    /// histogram's power-of-two resolution (upper bin edge).
    pub fn luminance_quantile(&self, fraction: f64) -> f64 {
        let total: u64 = self.histogram.iter().sum();
        let target = (fraction * total as f64).ceil() as u64;
        let mut cumulative = 0;
        for (bin, &count) in self.histogram.iter().enumerate() {
            cumulative += count;
            if cumulative >= target.max(1) {
                return 2f64.powi(HISTOGRAM_MIN_LOG2 + bin as i32 + 1);
            }
        }
        f64::from(self.max_luminance)
    }
}

/// Streams an HDR (EXR) source, resampling it to `width × height`, and
/// collects statistics of the full-resolution source.
pub fn load_hdr(
    path: &Path,
    width: usize,
    height: usize,
) -> Result<(LinearImage, HdrStats), String> {
    if !is_exr(path) {
        return Err(format!(
            "{}: source statistics need an EXR source",
            path.display()
        ));
    }
    openexr::load_with_stats(path, width, height)
}

/// Pixel size of a single-channel float height map.
pub fn height_dimensions(path: &Path) -> Result<(usize, usize), String> {
    height_tiff::dimensions(path)
}

/// Decodes a float height map and resamples it to `width × height`
/// (one channel, source units).
pub fn load_height(path: &Path, width: usize, height: usize) -> Result<LinearImage, String> {
    height_tiff::load(path, width, height)
}

/// Prints decode progress in 10% steps.
struct Progress {
    total: usize,
    done: usize,
    last_decile: usize,
}

impl Progress {
    fn new(total: usize) -> Self {
        Self {
            total,
            done: 0,
            last_decile: 0,
        }
    }

    fn advance(&mut self, rows: usize) {
        self.done += rows;
        let decile = self.done * 10 / self.total.max(1);
        if decile > self.last_decile {
            self.last_decile = decile;
            println!("    resampled {}%", decile * 10);
        }
    }
}
