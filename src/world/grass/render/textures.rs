/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The blade strip textures (cut from Poly Haven's Grass Medium 01 by
//! `compress_textures`), or flat stand-ins with a warning when they are
//! missing. The strips only add detail: colour comes from the palette, so
//! the stand-ins still give correct grass.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::core::{
    GraphicsQuality,
    tiered_textures::{load_tier, tier_name},
};

/// The four blade maps.
#[derive(Clone, Debug)]
pub struct BladeTextures {
    pub albedo: Handle<Image>,
    pub dry: Handle<Image>,
    pub normal: Handle<Image>,
    pub pack: Handle<Image>,
}

fn strip_sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    }
}

/// Loads the strips for a tier (they are the same size on every tier).
pub fn load(
    quality: GraphicsQuality,
    asset_server: &AssetServer,
    images: &mut Assets<Image>,
) -> BladeTextures {
    let tier = tier_name(quality);
    let mut missing = Vec::new();
    let mut get = |name: &str, srgb: bool, fallback: [u8; 4]| {
        let prefix = format!("textures/grass/{name}");
        load_tier(asset_server, &prefix, tier, srgb, strip_sampler()).unwrap_or_else(|path| {
            missing.push(path);
            images.add(flat(fallback, srgb))
        })
    };
    let textures = BladeTextures {
        albedo: get("blade_albedo", true, [128, 128, 128, 255]),
        dry: get("blade_dry", true, [128, 128, 128, 255]),
        normal: get("blade_normal", false, [128, 128, 255, 255]),
        pack: get("blade_pack", false, [128, 255, 255, 255]),
    };
    if !missing.is_empty() {
        warn!(
            "grass blade textures missing ({}); blades use flat stand-ins. Run fetch_textures and \
             compress_textures (see assets/textures/CREDITS.md) for the photographed detail.",
            missing.join(", ")
        );
    }
    textures
}

/// A 1 x 1 texture of one value.
fn flat(value: [u8; 4], srgb: bool) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        value.to_vec(),
        if srgb {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        },
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(strip_sampler());
    image
}
