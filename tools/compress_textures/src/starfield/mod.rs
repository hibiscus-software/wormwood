/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Physically calibrated star-map bake.
//!
//! Two layers, summed in f32 at the base level before any mip is built:
//!
//! - **Faint**: the NASA Milky Way map (no Hipparcos/Tycho stars), scaled so
//!   that its solid-angle-weighted luminance percentile at ~1° resolution
//!   has a chosen V surface brightness (see [`anchor`]).
//! - **Bright**: every Yale Bright Star Catalogue star with a position and V
//!   magnitude, splatted energy-conservingly as illuminance
//!   `E = 2.54e-6 × 10^(−0.4 V)` lux with a blackbody colour from B−V.
//!
//! Stored texel value = radiance in cd/m² × `store_scale`, so the game's
//! `candela_per_unit` is `1 / store_scale` and the map is flux-linear by
//! construction (`slope: 1`).

mod anchor;
mod blackbody;
mod catalog;
mod photometry;
mod sky;
mod splat;

use std::path::PathBuf;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

pub use catalog::{Catalog, load as load_catalog};

use crate::{filter::LinearImage, source::HdrStats};
use anchor::{AnchorResult, FaintAnchor};
use sky::texel_solid_angle;

/// Illuminance of a V = 0 star, lux.
const LUX_AT_V0: f64 = 2.54e-6;
/// Largest value BC6H UFLOAT (and f16) can store.
const STORE_MAX: f32 = 65504.0;

/// `star_bake` section of a job.
#[derive(Deserialize, Clone, Debug)]
pub struct StarBake {
    /// BSC5 catalogue (HEASARC TDAT, optionally gzipped).
    pub catalog: PathBuf,
    /// Where `stars.calibration.ron` is written.
    pub calibration_output: PathBuf,
    /// Stored value = cd/m² × `store_scale`.
    pub store_scale: f64,
    pub faint_anchor: FaintAnchor,
    /// B−V used for catalogue stars without one.
    pub missing_bv: f64,
    pub self_check: SelfCheck,
}

/// Aperture photometry of baked catalogue stars as a check of the splat.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct SelfCheck {
    /// Number of isolated stars measured, spread over the magnitude range.
    pub stars: usize,
    pub aperture_arcmin: f64,
    /// Background annulus; also the isolation radius (no other catalogue
    /// star within the outer radius).
    pub annulus_arcmin: (f64, f64),
}

impl StarBake {
    pub fn validate(&self) -> Result<(), String> {
        let a = &self.faint_anchor;
        let c = &self.self_check;
        if !(self.store_scale.is_finite() && self.store_scale > 0.0) {
            return Err("star_bake: store_scale must be > 0".into());
        }
        if !(0.0..100.0).contains(&a.percentile) || a.resolution_deg <= 0.0 {
            return Err("star_bake: percentile in [0, 100), resolution_deg > 0".into());
        }
        if !(c.aperture_arcmin > 0.0
            && c.annulus_arcmin.0 >= c.aperture_arcmin
            && c.annulus_arcmin.1 > c.annulus_arcmin.0)
        {
            return Err("star_bake: need 0 < aperture <= annulus inner < outer".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// `L = candela_per_unit × Y`.
    Linear,
}

/// ∫ L dΩ over the whole sky, lux.
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct SkyIntegral {
    /// Σ E of the baked catalogue stars.
    pub bright: f64,
    /// The scaled Milky Way layer.
    pub faint: f64,
    pub total: f64,
    /// Measured on the baked base level after clamping.
    pub measured: f64,
}

/// Statistics of the faint-layer source at full resolution.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SourceStats {
    pub width: usize,
    pub height: usize,
    pub max_channel: (f32, f32, f32),
    pub max_luminance: f32,
    pub texels_at_max: u64,
    pub texels_at_or_above_one: u64,
    pub zero_texels: u64,
    /// Upper power-of-two bounds of the 50 / 99 / 99.9 / 99.99 % texel
    /// luminance quantiles.
    pub luminance_quantiles: (f64, f64, f64, f64),
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CheckStar {
    pub name: String,
    pub ra_deg: f64,
    pub dec_deg: f64,
    pub v: f64,
    pub measured_v: f64,
    /// measured − catalogue, mag.
    pub residual: f64,
}

/// Contents of `stars.calibration.ron`.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BakeReport {
    /// cd/m² per unit of stored luminance (`1 / store_scale`).
    pub candela_per_unit: f64,
    /// Flux-linear by construction.
    pub slope: f64,
    pub model: Model,
    pub store_scale: f64,
    /// Base level the bake was made on.
    pub width: usize,
    pub height: usize,
    pub bright_stars_baked: usize,
    pub catalog_rows: usize,
    /// Catalogue rows without a position or V magnitude.
    pub catalog_skipped: usize,
    /// Baked stars without B−V (coloured with `missing_bv`).
    pub missing_bv_stars: usize,
    pub missing_bv: f64,
    pub faint_anchor: AnchorResult,
    pub sky_integral_lux: SkyIntegral,
    /// Largest stored channel value before clamping.
    pub max_stored_value: f32,
    /// Texels with a channel clamped to 65504.
    pub clamped_texels: usize,
    /// Illuminance lost to clamping, lux.
    pub clamped_lux: f64,
    pub source: SourceStats,
    pub aperture_arcmin: f64,
    pub annulus_arcmin: (f64, f64),
    pub self_check: Vec<CheckStar>,
    pub self_check_rms_mag: f64,
}

fn star_lux(v: f64) -> f64 {
    LUX_AT_V0 * 10f64.powf(-0.4 * v)
}

fn magnitude(lux: f64) -> f64 {
    -2.5 * (lux / LUX_AT_V0).log10()
}

/// Σ Y·Ω of an RGB image (image units × sr).
fn integral(image: &LinearImage) -> f64 {
    (0..image.height)
        .into_par_iter()
        .map(|y| {
            let omega = texel_solid_angle(y, image.width, image.height);
            let row: f64 = image
                .row(y)
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| {
                    0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
                })
                .sum();
            row * omega
        })
        .sum()
}

pub fn source_stats(stats: &HdrStats, (width, height): (usize, usize)) -> SourceStats {
    let [r, g, b] = stats.max_channel;
    SourceStats {
        width,
        height,
        max_channel: (r, g, b),
        max_luminance: stats.max_luminance,
        texels_at_max: stats.texels_at_max,
        texels_at_or_above_one: stats.texels_at_or_above_one,
        zero_texels: stats.zero_texels,
        luminance_quantiles: (
            stats.luminance_quantile(0.5),
            stats.luminance_quantile(0.99),
            stats.luminance_quantile(0.999),
            stats.luminance_quantile(0.9999),
        ),
    }
}

/// Bakes the faint layer `base` (source units, resampled) and the catalogue
/// into stored radiance. Returns the baked base level and its report.
pub fn bake(
    mut image: LinearImage,
    source: SourceStats,
    catalog: &Catalog,
    config: &StarBake,
) -> Result<(LinearImage, BakeReport), String> {
    config.validate()?;
    let (w, h) = (image.width, image.height);

    let anchor = anchor::measure(&image, &config.faint_anchor)?;
    let scale = (anchor.cd_m2_per_source_unit * config.store_scale) as f32;
    image.data.par_iter_mut().for_each(|v| *v *= scale);
    let faint = integral(&image) / config.store_scale;

    let mut bright = 0.0;
    let mut missing_bv_stars = 0;
    for star in &catalog.stars {
        let bv = star.bv.unwrap_or_else(|| {
            missing_bv_stars += 1;
            config.missing_bv
        });
        let lux = star_lux(star.v);
        bright += lux;
        splat::splat_star(
            &mut image,
            star.ra_deg,
            star.dec_deg,
            lux,
            blackbody::star_rgb(bv),
            config.store_scale,
        );
    }

    let max_stored_value = image.data.par_iter().copied().reduce(|| 0.0, f32::max);
    let (clamped_texels, clamped_flux) = image
        .data
        .par_chunks_mut(w * 3)
        .enumerate()
        .map(|(y, row)| {
            let omega = texel_solid_angle(y, w, h);
            let mut count = 0;
            let mut lost = 0.0;
            for p in row.as_chunks_mut::<3>().0 {
                if p.iter().any(|&v| v > STORE_MAX) {
                    count += 1;
                    for (c, k) in p.iter_mut().zip([0.2126, 0.7152, 0.0722]) {
                        lost += k * f64::from(*c - c.min(STORE_MAX)) * omega;
                        *c = c.min(STORE_MAX);
                    }
                }
            }
            (count, lost)
        })
        .reduce(|| (0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    let measured = integral(&image) / config.store_scale;

    let check = config.self_check;
    let self_check: Vec<CheckStar> = check_stars(catalog, &check)
        .into_par_iter()
        .filter_map(|star| {
            let flux = photometry::measure_star(
                &image,
                star.ra_deg,
                star.dec_deg,
                check.aperture_arcmin,
                check.annulus_arcmin,
            )?;
            let measured_v = magnitude(flux / config.store_scale);
            Some(CheckStar {
                name: star.name.clone(),
                ra_deg: star.ra_deg,
                dec_deg: star.dec_deg,
                v: star.v,
                measured_v,
                residual: measured_v - star.v,
            })
        })
        .collect();
    let rms = if self_check.is_empty() {
        0.0
    } else {
        (self_check.iter().map(|s| s.residual.powi(2)).sum::<f64>() / self_check.len() as f64)
            .sqrt()
    };

    let report = BakeReport {
        candela_per_unit: 1.0 / config.store_scale,
        slope: 1.0,
        model: Model::Linear,
        store_scale: config.store_scale,
        width: w,
        height: h,
        bright_stars_baked: catalog.stars.len(),
        catalog_rows: catalog.rows,
        catalog_skipped: catalog.skipped,
        missing_bv_stars,
        missing_bv: config.missing_bv,
        faint_anchor: anchor,
        sky_integral_lux: SkyIntegral {
            bright,
            faint,
            total: bright + faint,
            measured,
        },
        max_stored_value,
        clamped_texels,
        clamped_lux: clamped_flux / config.store_scale,
        source,
        aperture_arcmin: check.aperture_arcmin,
        annulus_arcmin: check.annulus_arcmin,
        self_check,
        self_check_rms_mag: rms,
    };
    Ok((image, report))
}

/// Up to `check.stars` catalogue stars with no other catalogue star within
/// the outer annulus radius, spread evenly in magnitude rank.
fn check_stars<'a>(catalog: &'a Catalog, check: &SelfCheck) -> Vec<&'a catalog::CatalogStar> {
    let cos_radius = (check.annulus_arcmin.1 / 60.0).to_radians().cos();
    let vectors: Vec<[f64; 3]> = catalog
        .stars
        .iter()
        .map(|s| sky::unit_vector(s.ra_deg, s.dec_deg))
        .collect();
    let mut isolated: Vec<&catalog::CatalogStar> = (0..catalog.stars.len())
        .into_par_iter()
        .filter(|&i| {
            let a = vectors[i];
            !vectors
                .iter()
                .enumerate()
                .any(|(j, b)| j != i && a[0] * b[0] + a[1] * b[1] + a[2] * b[2] >= cos_radius)
        })
        .map(|i| &catalog.stars[i])
        .collect();
    isolated.sort_by(|a, b| a.v.total_cmp(&b.v));
    let n = check.stars.min(isolated.len());
    match n {
        0 => Vec::new(),
        1 => vec![isolated[0]],
        _ => (0..n)
            .map(|k| isolated[k * (isolated.len() - 1) / (n - 1)])
            .collect(),
    }
}

/// RON text of the report, with a header comment.
pub fn to_ron(report: &BakeReport) -> Result<String, String> {
    let body = ron::ser::to_string_pretty(report, ron::ser::PrettyConfig::new())
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "// Star map photometric calibration, written by compress_textures (star bake).\n\
         // Radiance in cd/m² = candela_per_unit × Y, Y = 0.2126 R + 0.7152 G + 0.0722 B\n\
         // of the linear texels. The map is flux-linear by construction.\n{body}\n"
    ))
}

/// Prints the source statistics and the bake report.
pub fn print_report(stats: &HdrStats, report: &BakeReport) {
    let s = &report.source;
    let (r, g, b) = s.max_channel;
    println!(
        "    milky way source {}x{}: max R {r} G {g} B {b}, max Y {}",
        s.width, s.height, s.max_luminance
    );
    println!(
        "    texels at the global max: {}, with a channel >= 1.0: {}, zero: {} (of {})",
        s.texels_at_max, s.texels_at_or_above_one, s.zero_texels, stats.texels
    );
    let (q50, q99, q999, q9999) = s.luminance_quantiles;
    println!(
        "    Y quantiles (upper 2^k bound): 50% {q50:.3e}, 99% {q99:.3e}, 99.9% {q999:.3e}, 99.99% {q9999:.3e}"
    );
    let nonzero: Vec<String> = stats
        .histogram
        .iter()
        .enumerate()
        .filter(|(_, c)| **c > 0)
        .map(|(bin, c)| format!("2^{}:{c}", crate::source::HISTOGRAM_MIN_LOG2 + bin as i32))
        .collect();
    println!(
        "    log2 Y histogram (bin lower edge: texels): {}",
        nonzero.join(" ")
    );
    let a = &report.faint_anchor;
    println!(
        "    faint anchor: p{} of Ω-weighted Y at {}° = {:.4e} source units -> mu {} = {:.4e} cd/m² ({:.4e} cd/m² per unit)",
        a.percentile,
        a.resolution_deg,
        a.measured_value,
        a.surface_brightness,
        a.target_cd_m2,
        a.cd_m2_per_source_unit
    );
    println!(
        "    baked {} BSC stars ({} rows, {} skipped, {} without B-V)",
        report.bright_stars_baked,
        report.catalog_rows,
        report.catalog_skipped,
        report.missing_bv_stars
    );
    let i = &report.sky_integral_lux;
    println!(
        "    sky ∫L dΩ: bright {:.4e} + faint {:.4e} = {:.4e} lux (measured {:.4e})",
        i.bright, i.faint, i.total, i.measured
    );
    println!(
        "    max stored value {:.1} (limit {STORE_MAX}); clamped {} texels, {:.3e} lux lost",
        report.max_stored_value, report.clamped_texels, report.clamped_lux
    );
    println!(
        "    self-check ({}′ aperture, {}′–{}′ annulus):",
        report.aperture_arcmin, report.annulus_arcmin.0, report.annulus_arcmin.1
    );
    println!(
        "      {:<10} {:>9} {:>8} {:>7} {:>9} {:>8}",
        "star", "RA", "Dec", "V", "measured", "resid"
    );
    for c in &report.self_check {
        println!(
            "      {:<10} {:>9.3} {:>8.3} {:>7.2} {:>9.3} {:>+8.4}",
            c.name, c.ra_deg, c.dec_deg, c.v, c.measured_v, c.residual
        );
    }
    println!("      rms {:.4} mag", report.self_check_rms_mag);
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::CatalogStar;

    fn config() -> StarBake {
        StarBake {
            catalog: PathBuf::new(),
            calibration_output: PathBuf::new(),
            store_scale: 100.0,
            faint_anchor: FaintAnchor {
                surface_brightness: 20.5,
                percentile: 99.9,
                resolution_deg: 1.0,
            },
            missing_bv: 0.6,
            self_check: SelfCheck {
                stars: 4,
                aperture_arcmin: 30.0,
                annulus_arcmin: (45.0, 90.0),
            },
        }
    }

    fn star(name: &str, ra: f64, dec: f64, v: f64, bv: Option<f64>) -> CatalogStar {
        CatalogStar {
            name: name.into(),
            ra_deg: ra,
            dec_deg: dec,
            v,
            bv,
        }
    }

    #[test]
    fn bake_is_flux_linear_and_self_consistent() {
        let (w, h) = (2048, 1024);
        let faint = LinearImage {
            width: w,
            height: h,
            channels: 3,
            data: vec![0.25; w * h * 3],
        };
        let catalog = Catalog {
            stars: vec![
                star("a", 10.0, 0.0, -1.0, Some(0.0)),
                star("b", 180.0, 30.0, 1.0, Some(1.5)),
                star("c", 270.0, 80.0, 3.0, None),
                star("d", 90.0, -60.0, 5.0, Some(-0.2)),
            ],
            rows: 5,
            skipped: 1,
        };
        let stats = SourceStats {
            width: w,
            height: h,
            max_channel: (0.25, 0.25, 0.25),
            max_luminance: 0.25,
            texels_at_max: (w * h) as u64,
            texels_at_or_above_one: 0,
            zero_texels: 0,
            luminance_quantiles: (0.25, 0.25, 0.25, 0.25),
        };
        let (image, report) = bake(faint, stats, &catalog, &config()).unwrap();
        assert_eq!((image.width, image.height), (w, h));
        assert_eq!(report.candela_per_unit, 0.01);
        assert_eq!(report.bright_stars_baked, 4);
        assert_eq!(report.missing_bv_stars, 1);

        // Uniform faint layer: every texel at the anchor radiance.
        let target = anchor::surface_brightness_to_cd_m2(20.5);
        let i = &report.sky_integral_lux;
        let four_pi = 4.0 * std::f64::consts::PI;
        assert!((i.faint - target * four_pi).abs() / (target * four_pi) < 1e-4);
        let expected_bright: f64 = [-1.0, 1.0, 3.0, 5.0].iter().map(|&v| star_lux(v)).sum();
        assert!((i.bright - expected_bright).abs() / expected_bright < 1e-12);
        assert!((i.measured - i.total).abs() / i.total < 1e-4);
        assert_eq!(report.clamped_texels, 0);

        assert_eq!(report.self_check.len(), 4);
        for c in &report.self_check {
            assert!(c.residual.abs() < 0.01, "{}: {:+.4}", c.name, c.residual);
        }
    }

    #[test]
    fn clamps_overbright_texels() {
        let (w, h) = (256, 128);
        let faint = LinearImage {
            width: w,
            height: h,
            channels: 3,
            data: vec![1.0; w * h * 3],
        };
        let catalog = Catalog {
            stars: vec![star("bright", 0.0, 89.9, -30.0, Some(0.6))],
            rows: 1,
            skipped: 0,
        };
        let stats = SourceStats {
            width: w,
            height: h,
            max_channel: (1.0, 1.0, 1.0),
            max_luminance: 1.0,
            texels_at_max: (w * h) as u64,
            texels_at_or_above_one: (w * h) as u64,
            zero_texels: 0,
            luminance_quantiles: (1.0, 1.0, 1.0, 1.0),
        };
        let (image, report) = bake(faint, stats, &catalog, &config()).unwrap();
        assert!(report.max_stored_value > STORE_MAX);
        assert!(report.clamped_texels > 0 && report.clamped_lux > 0.0);
        assert!(image.data.iter().all(|&v| v <= STORE_MAX));
        let i = &report.sky_integral_lux;
        assert!((i.measured + report.clamped_lux - i.total).abs() / i.total < 1e-4);
    }

    #[test]
    fn check_stars_are_isolated_and_spread() {
        let mut stars: Vec<CatalogStar> = (0..20)
            .map(|k| star(&format!("s{k}"), 18.0 * k as f64, 0.0, k as f64 * 0.3, None))
            .collect();
        // A close pair: neither is isolated.
        stars.push(star("p1", 5.0, 40.0, -2.0, None));
        stars.push(star("p2", 5.2, 40.1, -1.5, None));
        let catalog = Catalog {
            stars,
            rows: 22,
            skipped: 0,
        };
        let check = SelfCheck {
            stars: 5,
            aperture_arcmin: 5.0,
            annulus_arcmin: (8.0, 30.0),
        };
        let picked = check_stars(&catalog, &check);
        let names: Vec<&str> = picked.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["s0", "s4", "s9", "s14", "s19"]);
    }
}
