/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Trees, shrubs and tall weeds (stage 08).
//!
//! The plants are grown offline by `tools/gen_trees` into
//! `assets/models/vegetation/` (see `docs/decisions/0017-vegetation.md`).
//! The game dresses them in their bark and leaf scans (`render`), draws
//! them at three levels of detail, stands them over the land from a seed
//! (`placement`) and moves them in the wind (`wind`). What the time of
//! year has done to the leaves is a parameter (`season`).

pub mod placement;
pub mod render;
pub mod season;
pub mod species;
mod wind;

use bevy::{gltf::GltfPlugin, prelude::*};

pub struct VegetationPlugin;

impl Plugin for VegetationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(species::load())
            .insert_resource(species::load_surfaces());
        render::build(app);
        season::build(app);
        wind::build(app);
        app.add_plugins(placement::PlacementPlugin);
    }
}

/// Bevy's glTF plugin, told about the wind attributes of the plant models.
/// Replaces the default one (`DefaultPlugins.set(..)`).
///
/// The files name them `_WIND`, `_PIVOT` and `_LEAF`. Bevy 0.20's docs ask
/// for the name with its underscore, but the glTF parser (gltf-json 1.4.1)
/// strips it before the loader looks the name up, so they are registered
/// without it; with it the loader warns "Unknown vertex attribute" and drops
/// the data.
pub fn gltf_plugin() -> GltfPlugin {
    GltfPlugin::default()
        .add_custom_vertex_attribute("WIND", render::ATTRIBUTE_WIND)
        .add_custom_vertex_attribute("PIVOT", render::ATTRIBUTE_PIVOT)
        .add_custom_vertex_attribute("LEAF", render::ATTRIBUTE_LEAF)
}
