/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Loading the per-tier KTX2 files written by `tools/compress_textures`
//! (`<prefix>.<tier>.ktx2`, full mip chains). The tier follows
//! [`GraphicsQuality`]; callers fall back to procedural textures when a
//! file is missing.

use std::path::PathBuf;

use bevy::{
    asset::io::file::FileAssetReader,
    image::{ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};

use super::{GraphicsQuality, loading::required};

/// File-name tier for a quality level.
pub fn tier_name(quality: GraphicsQuality) -> &'static str {
    match quality {
        GraphicsQuality::Low => "low",
        GraphicsQuality::Medium => "medium",
        GraphicsQuality::High => "high",
        GraphicsQuality::Ultra => "ultra",
    }
}

/// Where an asset path lives on disk.
pub fn on_disk(path: &str) -> PathBuf {
    FileAssetReader::get_base_path().join("assets").join(path)
}

/// Loads `<prefix>.<tier>.ktx2` with `sampler`, or returns its path on disk
/// if it is missing. Bevy takes the sRGB-ness of BC7 from the loader
/// settings, not the file, so `srgb` must match the job's format.
pub fn load_tier(
    asset_server: &AssetServer,
    prefix: &str,
    tier: &str,
    srgb: bool,
    sampler: ImageSamplerDescriptor,
) -> Result<Handle<Image>, String> {
    let path = format!("{prefix}.{tier}.ktx2");
    let file = on_disk(&path);
    if !file.is_file() {
        return Err(file.display().to_string());
    }
    info!("texture: {path}");
    // The world is not shown without its maps: the loading screen waits.
    Ok(required(
        asset_server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = srgb;
                settings.sampler = ImageSampler::Descriptor(sampler.clone());
            })
            .load(path),
    ))
}
