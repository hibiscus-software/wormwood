/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The job file, `assets/textures/compress.ron`.

use std::path::PathBuf;

use serde::Deserialize;

use crate::{
    alpha::Alpha, color::Transfer, format::Format, leaves::Leaves, normal::NormalMap, pack::Pack,
    stack::Stack, starfield::StarBake, strips::Strips,
};

#[derive(Deserialize)]
pub struct JobFile {
    pub jobs: Vec<Job>,
    /// Arrays stacked from the outputs of `each` jobs, after the jobs have
    /// run (see `stack`).
    #[serde(default)]
    pub stacks: Vec<Stack>,
}

impl JobFile {
    /// The jobs to run: every job with an `each` list becomes one job per
    /// entry, with the entry put in place of `{}` in its name and paths.
    pub fn expanded(&self) -> Vec<Job> {
        let fill = |path: &PathBuf, entry: &str| {
            PathBuf::from(path.to_string_lossy().replace("{}", entry))
        };
        self.jobs
            .iter()
            .flat_map(|job| match job.each.clone() {
                None => vec![job.clone()],
                Some(entries) => entries
                    .iter()
                    .map(|entry| {
                        let mut one = job.clone();
                        one.each = None;
                        one.name = job.name.replace("{}", entry);
                        one.source = fill(&job.source, entry);
                        one.output = job.output.replace("{}", entry);
                        one.plain = job.plain.as_ref().map(|p| fill(p, entry));
                        if let Some(pack) = one.pack.as_mut() {
                            pack.green = fill(&pack.green, entry);
                            pack.blue = fill(&pack.blue, entry);
                        }
                        one
                    })
                    .collect(),
            })
            .collect()
    }
}

#[derive(Deserialize, Clone)]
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
    /// The source is an RGB tangent-space normal map (OpenGL convention,
    /// 0.5 + 0.5·n, `transfer: Linear`). The output keeps X and Y
    /// (`Bc5Unorm`), renormalised at every tier and mip.
    #[serde(default)]
    pub rgb_normal: bool,
    /// The RGB normal map is in the DirectX convention (green points down):
    /// green is flipped on the way in.
    #[serde(default)]
    pub flip_green: bool,
    /// Keeps the source's alpha channel (`Bc7Srgb` raster jobs): cut-out
    /// colour maps such as hair cards. Each mip keeps the share of texels
    /// above `cutoff` that the full size has.
    #[serde(default)]
    pub alpha: Option<Alpha>,
    /// The source is a ready-packed RGB data map (occlusion, roughness,
    /// metallic), stored as it is (`Bc7Unorm`, `transfer: Linear`).
    #[serde(default)]
    pub data: bool,
    /// Packs channel 0 of three greyscale maps: `source` in R and these in G
    /// and B (`Bc7Unorm`, `transfer: Linear`).
    #[serde(default)]
    pub pack: Option<Pack>,
    /// Cuts blade strips out of an atlas before the tiers are built. Tier
    /// widths then refer to the strip atlas, not the source.
    #[serde(default)]
    pub strips: Option<Strips>,
    /// Builds a leaf atlas from a leaf scan before the tiers are built (see
    /// `leaves`). Tier widths then refer to the atlas, not the source.
    #[serde(default)]
    pub leaves: Option<Leaves>,
    /// When set, the source is the faint (Milky Way) layer of a calibrated
    /// star map: it is scaled to physical radiance, catalogue stars are
    /// splatted into the base level, and the calibration file is written.
    /// The tiers and the calibration are always rebuilt together.
    #[serde(default)]
    pub star_bake: Option<StarBake>,
    /// Runs the job once per entry, the entry standing for `{}` in `name`,
    /// `source`, the `pack` sources, `plain` and `output`: for sets of
    /// like textures (the plant impostors).
    #[serde(default)]
    pub each: Option<Vec<String>>,
    /// Stacks one texture per entry into the layers of a texture array, in
    /// this order: each entry is an asset's id and the resolution of its
    /// files, standing for `{}` and `{res}` in `source` and the `pack`
    /// sources. Every layer has the tier's size, whatever its source's.
    #[serde(default)]
    pub layers: Option<Vec<(String, String)>>,
    /// Also writes the largest tier's image, at most 1024 wide, as a plain
    /// 8-bit PNG here, for tools that read textures but not KTX2 (the
    /// impostor baker reads the leaf atlases this way).
    #[serde(default)]
    pub plain: Option<PathBuf>,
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
    /// The job of one layer of an array: this job with the layer's id and
    /// resolution filled into its sources.
    pub fn layer(&self, id: &str, resolution: &str) -> Job {
        let fill = |path: &PathBuf| {
            PathBuf::from(
                path.to_string_lossy()
                    .replace("{}", id)
                    .replace("{res}", resolution),
            )
        };
        let mut one = self.clone();
        one.layers = None;
        one.source = fill(&self.source);
        if let Some(pack) = one.pack.as_mut() {
            pack.green = fill(&pack.green);
            pack.blue = fill(&pack.blue);
        }
        one
    }

    pub fn output_path(&self, tier: &Tier) -> PathBuf {
        PathBuf::from(format!("{}.{}.ktx2", self.output, tier.name))
    }

    pub fn validate(&self) -> Result<(), String> {
        let normal = self.normal_map.is_some() || self.rgb_normal;
        if self.normal_map.is_some() && self.rgb_normal {
            return Err(format!(
                "job {}: `normal_map` and `rgb_normal` exclude each other",
                self.name
            ));
        }
        match (normal, self.format) {
            (true, Format::Bc5Unorm) | (false, Format::Bc7Srgb | Format::Bc6hUfloat) => {}
            (false, Format::Bc7Unorm) if self.pack.is_some() != self.data => {}
            (true, _) => return Err(format!("job {}: normal maps use Bc5Unorm", self.name)),
            (false, Format::Bc5Unorm) => {
                return Err(format!(
                    "job {}: Bc5Unorm needs `normal_map` or `rgb_normal`",
                    self.name
                ));
            }
            (false, _) => {
                return Err(format!(
                    "job {}: Bc7Unorm needs `pack` or `data`, not both",
                    self.name
                ));
            }
        }
        if self.data && self.format != Format::Bc7Unorm {
            return Err(format!("job {}: `data` maps use Bc7Unorm", self.name));
        }
        if let Some(alpha) = &self.alpha {
            alpha
                .validate()
                .map_err(|e| format!("job {}: {e}", self.name))?;
            if self.format != Format::Bc7Srgb
                || self.strips.is_some()
                || self.leaves.is_some()
                || self.star_bake.is_some()
            {
                return Err(format!(
                    "job {}: `alpha` is for plain `Bc7Srgb` colour maps",
                    self.name
                ));
            }
        }
        if (normal || self.pack.is_some() || self.data) && self.transfer != Transfer::Linear {
            return Err(format!(
                "job {}: normal, height and packed maps are `transfer: Linear`",
                self.name
            ));
        }
        if self.pack.is_some() && normal {
            return Err(format!(
                "job {}: a packed map is not a normal map",
                self.name
            ));
        }
        if self.flip_green && !self.rgb_normal {
            return Err(format!(
                "job {}: `flip_green` is for `rgb_normal`",
                self.name
            ));
        }
        if self.leaves.is_some()
            && (self.strips.is_some() || self.normal_map.is_some() || self.star_bake.is_some())
        {
            return Err(format!(
                "job {}: leaves work on raster colour, normal and packed maps",
                self.name
            ));
        }
        if self.strips.is_some() && (self.normal_map.is_some() || self.star_bake.is_some()) {
            return Err(format!(
                "job {}: strips work on raster colour, normal and packed maps",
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
        if let Some(layers) = &self.layers {
            let plain_map = self.normal_map.is_none()
                && self.alpha.is_none()
                && self.strips.is_none()
                && self.leaves.is_none()
                && self.star_bake.is_none()
                && self.each.is_none()
                && self.plain.is_none();
            if layers.is_empty() || !plain_map {
                return Err(format!(
                    "job {}: `layers` stacks plain colour, RGB normal or packed maps",
                    self.name
                ));
            }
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

/// Edge of a block of the compressed formats (BC5, BC6H, BC7), texels.
pub const BLOCK: usize = 4;

/// A tier's size for a source of `src_width × src_height`: the aspect is
/// kept as nearly as whole blocks allow. The GPU refuses a block-compressed
/// texture whose top level is not a whole number of blocks, and a leaf
/// atlas is as tall as its leaves make it, so its smaller tiers would come
/// out at heights such as 1021.
pub fn tier_size(width: usize, src_width: usize, src_height: usize) -> (usize, usize) {
    let whole = |v: usize| {
        if v < BLOCK {
            v
        } else {
            (v + BLOCK / 2) / BLOCK * BLOCK
        }
    };
    (
        whole(width),
        whole(tier_height(width, src_width, src_height)),
    )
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
        let ground = file
            .jobs
            .iter()
            .find(|j| j.name == "ground_normal")
            .unwrap();
        assert!(ground.rgb_normal);
        let layers = ground.layers.as_ref().unwrap();
        assert_eq!(layers.len(), 16);
        assert_eq!(layers[0], ("grass_ground".to_owned(), "16k".to_owned()));
        assert_eq!(
            ground.layer("asphalt_02", "8k").source,
            PathBuf::from("assets/source/ground/asphalt_02/asphalt_02_nor_gl_8k.png")
        );
        let blade = file.jobs.iter().find(|j| j.name == "blade_albedo").unwrap();
        assert!(blade.strips.is_some());
        let normal = file.jobs.iter().find(|j| j.name == "moon_normal").unwrap();
        assert_eq!(normal.normal_map.unwrap().height_scale, 1.0);
        let stars = file.jobs.iter().find(|j| j.name == "stars").unwrap();
        let bake = stars.star_bake.as_ref().unwrap();
        assert_eq!(bake.store_scale, 100.0);
        assert_eq!(bake.faint_anchor.surface_brightness, 20.5);
        let hair = file
            .jobs
            .iter()
            .find(|j| j.name == "character_{}_hair_basecolor")
            .unwrap();
        assert_eq!(hair.alpha.unwrap().cutoff, 0.3);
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

    #[test]
    fn tiers_are_whole_blocks() {
        // A leaf atlas 3804 wide and 4084 high, at a quarter of its width.
        assert_eq!(tier_height(948, 3804, 4084), 1018);
        assert_eq!(tier_size(948, 3804, 4084), (948, 1020));
        assert_eq!(tier_size(1024, 65536, 32768), (1024, 512));
        // Too small for a block: left alone.
        assert_eq!(tier_size(2, 64, 64), (2, 2));
        for width in [356, 428, 552, 860, 1104, 1288, 1900, 2212] {
            let (w, h) = tier_size(width, 4428, 4091);
            assert_eq!((w % BLOCK, h % BLOCK), (0, 0), "{w}x{h}");
        }
    }
}
