/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Loading the per-tier sky maps written by `tools/compress_textures`
//! (`<prefix>.<tier>.ktx2`, equirectangular, full mip chains).

use bevy::{
    image::{ImageAddressMode, ImageFilterMode, ImageSamplerDescriptor},
    prelude::*,
};

pub use crate::core::tiered_textures::{on_disk, tier_name};

/// Loads `<prefix>.<tier>.ktx2` with the equirectangular sampler, or returns
/// its path on disk if it is missing.
pub fn load_tier(
    asset_server: &AssetServer,
    prefix: &str,
    tier: &str,
    srgb: bool,
) -> Result<Handle<Image>, String> {
    crate::core::tiered_textures::load_tier(asset_server, prefix, tier, srgb, equirect_sampler())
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
