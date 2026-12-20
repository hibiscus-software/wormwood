/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The job file, `assets/textures/compress.ron`.

use std::path::PathBuf;

use serde::Deserialize;

use crate::{color::Transfer, format::Format, normal::NormalMap, starfield::StarBake};

#[derive(Deserialize)]
pub struct JobFile {
    pub jobs: Vec<Job>,
}

#[derive(Deserialize)]
pub struct Job {
    /// Name used with `--job`.
    pub name: String,
    /// Untouched source under `assets/source/`.
    pub source: PathBuf,
    /// How the source's samples are encoded. EXR and height maps must be
    /// `Linear`.
    pub transfer: Transfer,
    /// When set, the source is a float height map and the output is a
    /// tangent-space normal map (`Bc5Unorm`) computed at every tier and mip
    /// from the area-filtered height at that resolution.
    #[serde(default)]
    pub normal_map: Option<NormalMap>,
    /// When set, the source is the faint (Milky Way) layer of a calibrated
    /// star map: it is scaled to physical radiance, catalogue stars are
    /// splatted into the base level, and the calibration file is written.
    /// The tiers and the calibration are always rebuilt together.
    #[serde(default)]
    pub star_bake: Option<StarBake>,
    /// Output path without the tier suffix: `<output>.<tier>.ktx2`.
    pub output: String,
    pub format: Format,
    /// Quality tiers. The height follows the source's aspect ratio.
    pub tiers: Vec<Tier>,
}

#[derive(Deserialize, Clone)]
pub struct Tier {
    pub name: String,
    pub width: usize,
}

impl Job {
    pub fn output_path(&self, tier: &Tier) -> PathBuf {
        PathBuf::from(format!("{}.{}.ktx2", self.output, tier.name))
    }

    pub fn validate(&self) -> Result<(), String> {
        match (self.normal_map, self.format) {
            (Some(_), Format::Bc5Unorm) | (None, Format::Bc7Srgb | Format::Bc6hUfloat) => {}
            (Some(_), _) => return Err(format!("job {}: normal maps use Bc5Unorm", self.name)),
            (None, _) => return Err(format!("job {}: Bc5Unorm needs `normal_map`", self.name)),
        }
        if self.normal_map.is_some() && self.transfer != Transfer::Linear {
            return Err(format!(
                "job {}: height maps are `transfer: Linear`",
                self.name
            ));
        }
        if let Some(bake) = &self.star_bake {
            if self.format != Format::Bc6hUfloat || self.transfer != Transfer::Linear {
                return Err(format!(
                    "job {}: star_bake needs a linear HDR (Bc6hUfloat) job",
                    self.name
                ));
            }
            bake.validate()
                .map_err(|e| format!("job {}: {e}", self.name))?;
        }
        if self.tiers.is_empty() {
            return Err(format!("job {}: no tiers", self.name));
        }
        for (i, tier) in self.tiers.iter().enumerate() {
            if tier.width == 0 {
                return Err(format!("job {}: tier {} has width 0", self.name, tier.name));
            }
            if self.tiers[..i].iter().any(|t| t.name == tier.name) {
                return Err(format!("job {}: duplicate tier {}", self.name, tier.name));
            }
        }
        Ok(())
    }
}

/// Tier height for a source of `src_width × src_height`, keeping the aspect.
pub fn tier_height(width: usize, src_width: usize, src_height: usize) -> usize {
    ((width as f64 * src_height as f64 / src_width as f64).round() as usize).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_job_file_parses() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/textures/compress.ron"
        );
        let text = std::fs::read_to_string(path).unwrap();
        let file: JobFile = ron::from_str(&text).unwrap();
        assert!(file.jobs.iter().any(|j| j.name == "moon"));
        assert!(file.jobs.iter().any(|j| j.name == "stars"));
        let normal = file.jobs.iter().find(|j| j.name == "moon_normal").unwrap();
        assert_eq!(normal.normal_map.unwrap().height_scale, 1.0);
        let stars = file.jobs.iter().find(|j| j.name == "stars").unwrap();
        let bake = stars.star_bake.as_ref().unwrap();
        assert_eq!(bake.store_scale, 100.0);
        assert_eq!(bake.faint_anchor.surface_brightness, 20.5);
        for job in &file.jobs {
            job.validate().unwrap();
        }
    }

    #[test]
    fn equirectangular_heights() {
        assert_eq!(tier_height(16384, 27360, 13680), 8192);
        assert_eq!(tier_height(1024, 65536, 32768), 512);
        assert_eq!(tier_height(1, 65536, 32768), 1);
    }
}
