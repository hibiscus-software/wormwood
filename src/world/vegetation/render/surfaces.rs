/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The materials of the bark and leaf sets, made on first use from the
//! textures of the current quality tier (`assets/textures/vegetation/`,
//! written by `compress_textures`). A set whose textures are missing is
//! drawn in its flat colour, with a warning.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::material::{LEAF_CUTOFF, PlantMaterial, PlantParams};
use crate::world::vegetation::{season::Foliage, wind::PlantFrame};
use crate::{
    core::{
        GraphicsQuality,
        tiered_textures::{load_tier, tier_name},
    },
    world::vegetation::species::SurfaceSets,
};

/// Albedo of a set that has textures but whose files are missing, and of
/// one the species table does not know.
const STAND_IN: [f32; 3] = [0.2, 0.18, 0.14];

/// The plant materials made so far, by set name.
#[derive(Resource, Default)]
pub struct PlantSurfaces {
    bark: HashMap<String, Handle<PlantMaterial>>,
    leaf: HashMap<String, Handle<PlantMaterial>>,
    /// Each leaf set's own colour, before the season's tint.
    leaf_colour: HashMap<String, Vec3>,
}

/// What making a material needs.
pub struct SurfaceAssets<'a> {
    pub sets: &'a SurfaceSets,
    pub quality: GraphicsQuality,
    pub asset_server: &'a AssetServer,
    pub images: &'a mut Assets<Image>,
    pub materials: &'a mut Assets<PlantMaterial>,
    pub frame: &'a PlantFrame,
    pub foliage: &'a Foliage,
}

fn sampler(address: ImageAddressMode) -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: address,
        address_mode_v: address,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    }
}

/// A 1 x 1 texture of one value.
fn flat(value: [u8; 4], srgb: bool, address: ImageAddressMode) -> Image {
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
    image.sampler = ImageSampler::Descriptor(sampler(address));
    image
}

/// Albedo, normal and pack of a set, or flat stand-ins: white albedo, a
/// flat normal and `pack`.
fn maps(
    assets: &mut SurfaceAssets,
    textures: Option<&str>,
    address: ImageAddressMode,
    pack: [u8; 4],
) -> ([Handle<Image>; 3], bool) {
    let tier = tier_name(assets.quality);
    let mut missing = Vec::new();
    let mut found = textures.is_some();
    let loaded = textures.and_then(|prefix| {
        let mut get = |map: &str, srgb: bool| {
            let path = format!("textures/vegetation/{prefix}_{map}");
            load_tier(assets.asset_server, &path, tier, srgb, sampler(address))
                .map_err(|file| missing.push(file))
                .ok()
        };
        Some([
            get("albedo", true)?,
            get("normal", false)?,
            get("pack", false)?,
        ])
    });
    if !missing.is_empty() {
        found = false;
        warn!(
            "plant textures missing ({}); the surface is drawn flat. Run fetch_textures and \
             compress_textures (see assets/textures/CREDITS.md).",
            missing.join(", ")
        );
    }
    let handles = loaded.unwrap_or_else(|| {
        [
            assets.images.add(flat([255, 255, 255, 255], true, address)),
            assets
                .images
                .add(flat([128, 128, 255, 255], false, address)),
            assets.images.add(flat(pack, false, address)),
        ]
    });
    (handles, found)
}

impl PlantSurfaces {
    /// The material of a bark set.
    pub fn bark(&mut self, name: &str, assets: &mut SurfaceAssets) -> Handle<PlantMaterial> {
        if let Some(handle) = self.bark.get(name) {
            return handle.clone();
        }
        let set = assets.sets.bark.get(name).cloned();
        if set.is_none() {
            warn!("unknown bark set {name}");
        }
        // Without textures: full occlusion, the set's roughness, mid height.
        let roughness = set.as_ref().map_or(0.9, |s| s.roughness);
        let ([albedo, normal, pack], found) = maps(
            assets,
            set.as_ref().and_then(|s| s.textures.as_deref()),
            ImageAddressMode::Repeat,
            [255, (roughness * 255.0) as u8, 128, 255],
        );
        let colour: [f32; 3] = match &set {
            Some(s) if found || s.textures.is_none() => s.colour.into(),
            _ => STAND_IN,
        };
        let handle = assets.materials.add(PlantMaterial {
            params: PlantParams {
                colour: Vec3::from(colour).extend(1.0),
                surface: Vec4::new(0.0, 0.0, 1.0, 0.0),
            },
            albedo,
            normal,
            pack,
            frame: assets.frame.buffer.clone(),
            gusts: assets.frame.gusts.clone(),
            leaf: false,
        });
        self.bark.insert(name.to_owned(), handle.clone());
        handle
    }

    /// The material of a leaf set.
    pub fn leaf(&mut self, name: &str, assets: &mut SurfaceAssets) -> Handle<PlantMaterial> {
        if let Some(handle) = self.leaf.get(name) {
            return handle.clone();
        }
        let set = assets.sets.leaf.get(name).cloned();
        if set.is_none() {
            warn!("unknown leaf set {name}");
        }
        // Without textures: the set's roughness, a thin, whole blade.
        let roughness = set.as_ref().map_or(0.6, |s| s.roughness);
        let ([albedo, normal, pack], found) = maps(
            assets,
            set.as_ref().and_then(|s| s.textures.as_deref()),
            ImageAddressMode::ClampToEdge,
            [(roughness * 255.0) as u8, 128, 255, 255],
        );
        let colour: [f32; 3] = match &set {
            Some(s) if found || s.textures.is_none() => s.colour.into(),
            _ => STAND_IN,
        };
        let colour = Vec3::from(colour);
        self.leaf_colour.insert(name.to_owned(), colour);
        let handle = assets.materials.add(PlantMaterial {
            params: PlantParams {
                colour: assets
                    .foliage
                    .colour(name, colour)
                    .extend(assets.foliage.density(name)),
                surface: Vec4::new(
                    1.0,
                    set.as_ref().map_or(0.3, |s| s.translucency),
                    1.0,
                    LEAF_CUTOFF,
                ),
            },
            albedo,
            normal,
            pack,
            frame: assets.frame.buffer.clone(),
            gusts: assets.frame.gusts.clone(),
            leaf: true,
        });
        self.leaf.insert(name.to_owned(), handle.clone());
        handle
    }

    /// Gives the leaf materials made so far the leaves' state.
    pub fn set_leaves(&self, foliage: &Foliage, materials: &mut Assets<PlantMaterial>) {
        for (name, handle) in &self.leaf {
            let own = self.leaf_colour.get(name).copied().unwrap_or(Vec3::ONE);
            let colour = foliage.colour(name, own).extend(foliage.density(name));
            if let Some(mut material) = materials.get_mut(handle)
                && material.params.colour != colour
            {
                material.params.colour = colour;
            }
        }
    }
}
