/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Loading the per-tier sky maps written by `tools/compress_textures`
//! (`<prefix>.<tier>.ktx2`, equirectangular, full mip chains).

use std::path::PathBuf;

use bevy::{
    asset::io::file::FileAssetReader,
    image::{
        ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler,
        ImageSamplerDescriptor,
    },
    prelude::*,
};

use crate::core::GraphicsQuality;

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

/// Loads `<prefix>.<tier>.ktx2`, or returns its path on disk if it is missing.
/// Bevy takes the sRGB-ness of BC7 from the loader settings, not the file.
pub fn load_tier(
    asset_server: &AssetServer,
    prefix: &str,
    tier: &str,
    srgb: bool,
) -> Result<Handle<Image>, String> {
    let path = format!("{prefix}.{tier}.ktx2");
    let file = on_disk(&path);
    if !file.is_file() {
        return Err(file.display().to_string());
    }
    info!("sky texture: {path}");
    Ok(asset_server
        .load_builder()
        .with_settings(move |settings: &mut ImageLoaderSettings| {
            settings.is_srgb = srgb;
            settings.sampler = ImageSampler::Descriptor(equirect_sampler());
        })
        .load(path))
}

/// Longitude wraps; latitude clamps at the poles. Trilinear and anisotropic,
/// so minified maps average (and keep the energy of) what they cover.
pub fn equirect_sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    }
}
