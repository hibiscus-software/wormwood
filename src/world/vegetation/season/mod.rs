/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The state of the leaves: what the time of year has done to each leaf
//! set. Nothing here knows the date. [`Foliage`] holds, per leaf set, a
//! colour, how many of the leaves are still on the plant and how fast
//! they are coming down; it starts from `assets/data/foliage.ron` and
//! whatever writes to it later (a season system) changes the plants at
//! once:
//!
//! - `tint` multiplies the set's own colour (`surfaces.ron`), on meshes
//!   and impostors alike;
//! - `density` thins the crowns: each leaf has a lot drawn from its place
//!   on the plant, and is left out when its lot is above the density, the
//!   same leaves at every level of detail. Impostors lose the same share
//!   of their leaf pixels;
//! - `fall` is not drawn yet. It is the rate for falling leaves and for
//!   the sound of them.
//!
//! The foliage sound reads the density too (`audio::weather::foliage`).

use std::fs;

use bevy::{platform::collections::HashMap, prelude::*, render::storage::ShaderBuffer};
use serde::Deserialize;

use super::render::{FarWood, ImpostorCache, ImpostorMaterial, PlantMaterial, PlantSurfaces};
use crate::core::tiered_textures::on_disk;

const FOLIAGE_FILE: &str = "data/foliage.ron";

fn one() -> f32 {
    1.0
}

fn white() -> (f32, f32, f32) {
    (1.0, 1.0, 1.0)
}

/// The leaves of one set.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct LeafState {
    /// Linear multiplier on the set's colour.
    #[serde(default = "white")]
    pub tint: (f32, f32, f32),
    /// The share of the leaves still on the plant, 0 to 1.
    #[serde(default = "one")]
    pub density: f32,
    /// Leaves coming down, per second from a grown tree in still air.
    #[serde(default)]
    pub fall: f32,
}

impl Default for LeafState {
    fn default() -> Self {
        Self {
            tint: white(),
            density: 1.0,
            fall: 0.0,
        }
    }
}

/// The leaves of every set, by the set's name in `surfaces.ron`. A set
/// that is not listed is in full, untinted leaf.
#[derive(Resource, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Foliage {
    pub sets: HashMap<String, LeafState>,
}

impl Foliage {
    pub fn state(&self, set: &str) -> LeafState {
        self.sets.get(set).copied().unwrap_or_default()
    }

    /// The colour a leaf set is drawn in: its own, tinted.
    pub fn colour(&self, set: &str, own: Vec3) -> Vec3 {
        own * Vec3::from(self.state(set).tint)
    }

    /// The density of a leaf set, 0 to 1.
    pub fn density(&self, set: &str) -> f32 {
        self.state(set).density.clamp(0.0, 1.0)
    }

    fn parse(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }

    /// Reads the file. Without it every plant is in full leaf.
    fn load() -> Self {
        let path = on_disk(FOLIAGE_FILE);
        let parsed = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| Self::parse(&text));
        match parsed {
            Ok(foliage) => foliage,
            Err(err) => {
                warn!("foliage state {}: {err}", path.display());
                Self::default()
            }
        }
    }
}

/// Carries a change of the leaves' state to the materials made so far.
fn apply(
    foliage: Res<Foliage>,
    surfaces: Res<PlantSurfaces>,
    cache: Res<ImpostorCache>,
    far: Option<Res<FarWood>>,
    mut materials: ResMut<Assets<PlantMaterial>>,
    mut impostors: ResMut<Assets<ImpostorMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    surfaces.set_leaves(&foliage, &mut materials);
    cache.set_leaves(&foliage, &mut impostors);
    if let Some(far) = far {
        far.set_leaves(&foliage, &mut buffers);
    }
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(Foliage::load())
        .add_systems(Update, apply.run_if(resource_changed::<Foliage>));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unlisted_set_is_in_full_leaf() {
        let foliage = Foliage::parse(
            "(sets: { \"birch\": (tint: (1.0, 0.9, 0.5), density: 0.6, fall: 2.0), \"oak\": (density: 1.5) })",
        )
        .unwrap();
        assert_eq!(foliage.state("alder"), LeafState::default());
        assert_eq!(foliage.density("alder"), 1.0);
        assert_eq!(foliage.density("birch"), 0.6);
        assert_eq!(foliage.state("birch").fall, 2.0);
        assert_eq!(
            foliage.colour("birch", Vec3::new(0.8, 0.5, 0.4)),
            Vec3::new(0.8, 0.45, 0.2)
        );
        // Out of range is clamped; what is not given keeps its default.
        assert_eq!(foliage.density("oak"), 1.0);
        assert_eq!(foliage.state("oak").tint, (1.0, 1.0, 1.0));
    }

    #[test]
    fn the_shipped_file_reads_and_names_known_sets() {
        let text = fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data/foliage.ron"),
        )
        .unwrap();
        let foliage = Foliage::parse(&text).unwrap();
        let sets = crate::world::vegetation::species::load_surfaces();
        for (name, state) in &foliage.sets {
            assert!(sets.leaf.contains_key(name), "{name}");
            assert!((0.0..=1.0).contains(&state.density), "{name}");
            assert!(state.fall >= 0.0, "{name}");
        }
    }
}
