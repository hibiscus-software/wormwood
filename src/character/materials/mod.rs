/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Character materials. A character file links no image: each of its
//! materials names its maps in its glTF `extras`, and the texture quality
//! tier picks the KTX2 files (`<folder>/<map>.<tier>.ktx2`). Put
//! [`TextureFolders`] beside a `WorldAssetRoot` and the maps are bound as
//! soon as the scene is there. [`colour`] makes skin tint, iris colour
//! and hair colour parameters of a character.

mod colour;

use std::collections::{HashMap, HashSet};

use bevy::{
    gltf::GltfMaterialExtras,
    image::{ImageAddressMode, ImageFilterMode, ImageSamplerDescriptor},
    prelude::*,
    world_serialization::WorldInstanceReady,
};

use crate::core::{
    TextureQuality,
    tiered_textures::{load_tier, tier_name},
};

/// Where the materials of a character scene find their maps: asset folders,
/// looked through in order (a character's own, then the shared one).
#[derive(Component, Clone, Debug)]
pub struct TextureFolders(pub Vec<String>);

/// The tiered textures bound to a scene's materials, once it is ready.
#[derive(Component, Clone, Debug, Default)]
pub struct BoundTextures(pub Vec<Handle<Image>>);

pub use colour::CharacterColours;

pub(super) fn build(app: &mut App) {
    app.add_observer(bind_textures);
    colour::build(app);
}

fn sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    }
}

/// What a material names in its extras: the maps `base_color`, `normal`,
/// `orm` (occlusion, roughness, metallic), `emissive`, `scatter` and
/// `tint_mask`, each a
/// file stem, and on an eye the iris radii.
pub(super) fn named_maps(extras: &GltfMaterialExtras) -> Option<HashMap<String, String>> {
    // A JSON object of strings is also a RON map.
    match ron::from_str(&extras.value) {
        Ok(maps) => Some(maps),
        Err(error) => {
            error!("character: material extras {:?}: {error}", extras.value);
            None
        }
    }
}

/// Loads `<stem>.<tier>.ktx2` from the first folder that has it.
pub(super) fn load_map(
    asset_server: &AssetServer,
    folders: &[String],
    stem: &str,
    tier: &str,
    srgb: bool,
) -> Option<Handle<Image>> {
    let mut missing = Vec::new();
    for folder in folders {
        match load_tier(
            asset_server,
            &format!("{folder}/{stem}"),
            tier,
            srgb,
            sampler(),
        ) {
            Ok(handle) => return Some(handle),
            Err(path) => missing.push(path),
        }
    }
    error!(
        "character: texture {stem} is missing ({})",
        missing.join(", ")
    );
    None
}

/// Gives every material of a scene the textures it names, at the quality
/// tier. `scatter` has no place in the standard material and waits for the
/// skin shader of stage 14.
#[allow(clippy::too_many_arguments)]
fn bind_textures(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    quality: Res<TextureQuality>,
    asset_server: Res<AssetServer>,
    folders: Query<&TextureFolders>,
    children: Query<&Children>,
    named: Query<(&GltfMaterialExtras, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(folders) = folders.get(ready.entity) else {
        return;
    };
    let tier = tier_name(quality.0);
    let mut done = HashSet::new();
    let mut textures = Vec::new();
    for entity in children.iter_descendants(ready.entity) {
        let Ok((extras, material)) = named.get(entity) else {
            continue;
        };
        if !done.insert(material.id()) {
            continue;
        }
        let Some(maps) = named_maps(extras) else {
            continue;
        };
        let Some(mut material) = materials.get_mut(&material.0) else {
            continue;
        };
        let mut load = |key: &str, srgb: bool| {
            let handle = load_map(&asset_server, &folders.0, maps.get(key)?, tier, srgb)?;
            textures.push(handle.clone());
            Some(handle)
        };
        material.base_color_texture = load("base_color", true);
        material.normal_map_texture = load("normal", false);
        let orm = load("orm", false);
        material.occlusion_texture = orm.clone();
        material.metallic_roughness_texture = orm;
        // A lit dial or lamp glows in its own colours (vehicles).
        if let Some(emissive) = load("emissive", true) {
            material.emissive_texture = Some(emissive);
        }
    }
    commands
        .entity(ready.entity)
        .insert(BoundTextures(textures));
}
