/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The bark and leaf surfaces the species files name, read from
//! `assets/models/vegetation/surfaces.ron` (documented there).

use std::fs;

use bevy::{platform::collections::HashMap, prelude::*};
use serde::Deserialize;

use crate::core::tiered_textures::on_disk;

const SURFACES_FILE: &str = "models/vegetation/surfaces.ron";

/// A bark surface.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct BarkSet {
    /// File prefix under `textures/vegetation/`, or none: the surface is
    /// the flat `colour`.
    pub textures: Option<String>,
    /// Linear multiplier on the albedo (the albedo itself without
    /// textures).
    pub colour: (f32, f32, f32),
    /// Roughness without textures.
    pub roughness: f32,
}

/// A leaf surface.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct LeafSet {
    pub textures: Option<String>,
    pub colour: (f32, f32, f32),
    pub roughness: f32,
    /// Share of the light falling on a leaf that comes out of its far side.
    pub translucency: f32,
}

/// Every surface, by the name the species files use.
#[derive(Resource, Deserialize, Clone, Debug, Default)]
pub struct SurfaceSets {
    pub bark: HashMap<String, BarkSet>,
    pub leaf: HashMap<String, LeafSet>,
}

/// Reads the surfaces file. Without it every plant is drawn in a flat
/// stand-in colour, with a warning.
pub fn load() -> SurfaceSets {
    let path = on_disk(SURFACES_FILE);
    let parsed = fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|text| ron::from_str::<SurfaceSets>(&text).map_err(|e| e.to_string()));
    match parsed {
        Ok(sets) => sets,
        Err(err) => {
            warn!("plant surfaces {}: {err}", path.display());
            SurfaceSets::default()
        }
    }
}
