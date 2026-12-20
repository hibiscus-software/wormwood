/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Photometric anchor for the diffuse (Milky Way) layer.
//!
//! The NASA map has no units. Its diffuse surface brightness is pinned by one
//! number: the `percentile`-th percentile of solid-angle-weighted luminance,
//! measured on a copy area-resampled to `resolution_deg` (so it reflects
//! diffuse light, not single faint stars), is set to a V surface brightness
//! of `surface_brightness` mag/arcsec², i.e. `L = 1.08e5 × 10^(−0.4 μ)` cd/m².

use serde::{Deserialize, Serialize};

use super::{photometry::luminance, sky::texel_solid_angle};
use crate::filter::{self, LinearImage};

/// cd/m² of a surface brightness of 0 mag/arcsec² in V.
const CD_M2_AT_MU0: f64 = 1.08e5;

#[derive(Deserialize, Serialize, Clone, Copy, Debug)]
pub struct FaintAnchor {
    /// V surface brightness the percentile maps to, mag/arcsec².
    pub surface_brightness: f64,
    /// Percentile (0–100) of solid-angle-weighted luminance.
    pub percentile: f64,
    /// Effective resolution of the measurement, degrees per texel.
    #[serde(default = "default_resolution")]
    pub resolution_deg: f64,
}

fn default_resolution() -> f64 {
    1.0
}

/// Measured anchor.
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct AnchorResult {
    pub surface_brightness: f64,
    pub percentile: f64,
    pub resolution_deg: f64,
    /// Luminance at the percentile, in source units.
    pub measured_value: f64,
    /// Radiance it maps to, cd/m².
    pub target_cd_m2: f64,
    /// cd/m² per source unit of luminance.
    pub cd_m2_per_source_unit: f64,
}

pub fn surface_brightness_to_cd_m2(mu: f64) -> f64 {
    CD_M2_AT_MU0 * 10f64.powf(-0.4 * mu)
}

/// Solid-angle-weighted percentile of luminance at the anchor resolution.
pub fn measure(image: &LinearImage, anchor: &FaintAnchor) -> Result<AnchorResult, String> {
    if !(0.0..100.0).contains(&anchor.percentile) || anchor.resolution_deg <= 0.0 {
        return Err("faint anchor: percentile must be in [0, 100) and resolution > 0".into());
    }
    let width = ((360.0 / anchor.resolution_deg).round() as usize).clamp(2, image.width);
    let height = (width / 2).max(1);
    let coarse = filter::resample(image, width, height);

    let mut samples: Vec<(f64, f64)> = Vec::with_capacity(width * height);
    for y in 0..height {
        let omega = texel_solid_angle(y, width, height);
        for x in 0..width {
            samples.push((luminance(&coarse, x, y), omega));
        }
    }
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = samples.iter().map(|s| s.1).sum();
    let target = anchor.percentile / 100.0 * total;
    let mut cumulative = 0.0;
    let mut value = samples.last().map_or(0.0, |s| s.0);
    for &(y, omega) in &samples {
        cumulative += omega;
        if cumulative >= target {
            value = y;
            break;
        }
    }
    if value <= 0.0 || !value.is_finite() {
        return Err(format!("faint anchor: percentile luminance is {value}"));
    }
    let target_cd_m2 = surface_brightness_to_cd_m2(anchor.surface_brightness);
    Ok(AnchorResult {
        surface_brightness: anchor.surface_brightness,
        percentile: anchor.percentile,
        resolution_deg: anchor.resolution_deg,
        measured_value: value,
        target_cd_m2,
        cd_m2_per_source_unit: target_cd_m2 / value,
    })
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    #[test]
    fn surface_brightness_conversion() {
        let l = surface_brightness_to_cd_m2(20.5);
        assert!((l - 6.8e-4).abs() / 6.8e-4 < 0.01, "{l}");
        assert!((surface_brightness_to_cd_m2(0.0) - 1.08e5).abs() < 1e-9);
    }

    #[test]
    fn percentile_is_solid_angle_weighted() {
        // Y = 1 + sin(dec). The sky fraction with sin(dec) > s is (1 − s)/2,
        // so the p-quantile is at s = 2p − 1: Y = 2p. An unweighted
        // (per-texel) percentile would land elsewhere.
        let (w, h) = (1440, 720);
        let mut data = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            let dec = PI * (0.5 - (y as f64 + 0.5) / h as f64);
            let v = (1.0 + dec.sin()) as f32;
            for _ in 0..w {
                data.extend_from_slice(&[v, v, v]);
            }
        }
        let image = LinearImage {
            width: w,
            height: h,
            channels: 3,
            data,
        };
        for p in [50.0, 90.0] {
            let anchor = FaintAnchor {
                surface_brightness: 20.5,
                percentile: p,
                resolution_deg: 1.0,
            };
            let result = measure(&image, &anchor).unwrap();
            let expected = 2.0 * p / 100.0;
            assert!(
                (result.measured_value - expected).abs() / expected < 0.01,
                "p{p}: {} vs {expected}",
                result.measured_value
            );
            let scaled = result.measured_value * result.cd_m2_per_source_unit;
            assert!((scaled - surface_brightness_to_cd_m2(20.5)).abs() < 1e-12);
        }
    }

    #[test]
    fn single_faint_stars_do_not_set_the_anchor() {
        // Uniform diffuse 1e-3 with 0.005% of texels as bright points (each
        // 500× the diffuse level): at 1° each point lands in ~0.2% of coarse
        // texels, so the 99th percentile stays at the diffuse level.
        let (w, h) = (2048, 1024);
        let mut data = vec![1.0e-3f32; w * h * 3];
        for i in (0..w * h).step_by(20000) {
            data[i * 3..i * 3 + 3].copy_from_slice(&[0.5, 0.5, 0.5]);
        }
        let image = LinearImage {
            width: w,
            height: h,
            channels: 3,
            data,
        };
        let anchor = FaintAnchor {
            surface_brightness: 20.5,
            percentile: 99.0,
            resolution_deg: 1.0,
        };
        let result = measure(&image, &anchor).unwrap();
        assert!(result.measured_value < 2.0e-3, "{}", result.measured_value);
    }
}
