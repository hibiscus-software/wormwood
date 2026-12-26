/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The plants the game knows: read from the same species files the tree
//! generator grows them from (`assets/models/vegetation/species/*.ron`), so
//! the two cannot disagree, plus the surfaces their bark and leaves take
//! (`sets`).

mod sets;

use std::fs;

use bevy::prelude::*;
use serde::Deserialize;

pub use sets::SurfaceSets;

use crate::core::tiered_textures::on_disk;

const SPECIES_DIR: &str = "models/vegetation/species";

/// What the game needs of a species file; the generator reads the rest.
#[derive(Deserialize, Clone, Debug)]
pub struct Species {
    pub name: String,
    /// Names of its bark and leaf surfaces, see [`SurfaceSets`].
    pub bark: String,
    pub leaf: String,
    pub ages: Vec<Age>,
    /// How many stems rise from its foot: a shrub's stand apart, round the
    /// stool.
    #[serde(default = "one_stem")]
    pub stems: u32,
    #[serde(default)]
    pub trunk: Trunk,
    /// Its branch levels, the limbs first.
    #[serde(default)]
    pub levels: Vec<Level>,
}

fn one_stem() -> u32 {
    1
}

/// What the game needs of a trunk.
#[derive(Deserialize, Clone, Copy, Debug, Default)]
pub struct Trunk {
    /// Extra radius at the ground, as a share of the radius: the root
    /// flare.
    pub flare: f32,
}

/// What the game needs of a branch level.
#[derive(Deserialize, Clone, Debug)]
pub struct Level {
    /// Length of a branch of this level as a share of its parent's.
    pub length: f32,
}

/// A crown reaches about this share of its longest limbs' length from the
/// trunk: they rise as well as spread.
const CROWN_REACH: f32 = 0.75;
/// The crown of a plant without limbs, as a share of its height.
const BARE_CROWN: f32 = 0.12;

#[derive(Deserialize, Clone, Debug)]
pub struct Age {
    pub name: String,
    /// Height of a typical plant of this age, metres.
    pub height: f32,
    /// Radius of its trunk at the ground, metres.
    pub radius: f32,
    /// How many different plants of this age were grown.
    pub variants: u32,
}

impl Species {
    /// Height of a typical plant of an age, metres.
    pub fn height(&self, age: &str) -> Option<f32> {
        self.ages.iter().find(|a| a.name == age).map(|a| a.height)
    }

    /// Radius of the trunk at the ground at an age, metres.
    pub fn trunk_radius(&self, age: &str) -> Option<f32> {
        self.ages.iter().find(|a| a.name == age).map(|a| a.radius)
    }

    /// Radius of the circle on the ground that holds the whole foot of the
    /// model at an age, metres: the trunk with its root flare, and for a
    /// plant of many stems the stool they stand round (`gen_trees`,
    /// `growth.rs`: a stem starts 2.5 radii from the middle).
    pub fn foot_radius(&self, age: &str) -> Option<f32> {
        let stool = if self.stems > 1 { 2.5 } else { 0.0 };
        self.trunk_radius(age)
            .map(|radius| radius * (1.0 + self.trunk.flare + stool))
    }

    /// Radius of the crown at an age, metres: an estimate from the limbs'
    /// length, good to a metre or so.
    pub fn crown_radius(&self, age: &str) -> Option<f32> {
        let share = self
            .levels
            .first()
            .map_or(BARE_CROWN, |limbs| limbs.length * CROWN_REACH);
        self.height(age).map(|height| height * share)
    }

    /// Asset path of one grown plant: the `pick`th of that age, wrapping
    /// round its variants. None if the species has no such age.
    pub fn model(&self, age: &str, pick: u32) -> Option<String> {
        let age = self.ages.iter().find(|a| a.name == age)?;
        let variant = pick % age.variants.max(1);
        Some(format!(
            "models/vegetation/{0}/{0}_{1}_{variant:02}.glb",
            self.name, age.name
        ))
    }
}

/// Every species, by file name order.
#[derive(Resource, Clone, Debug, Default)]
pub struct SpeciesTable(pub Vec<Species>);

impl SpeciesTable {
    pub fn get(&self, name: &str) -> Option<&Species> {
        self.0.iter().find(|s| s.name == name)
    }
}

/// Reads the surfaces file, see [`SurfaceSets`].
pub fn load_surfaces() -> SurfaceSets {
    sets::load()
}

/// Reads the species files. A file that cannot be read is reported and
/// left out: its plants do not appear.
pub fn load() -> SpeciesTable {
    let dir = on_disk(SPECIES_DIR);
    let mut paths: Vec<_> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "ron"))
            .collect(),
        Err(err) => {
            warn!("no plant species: cannot read {}: {err}", dir.display());
            return SpeciesTable::default();
        }
    };
    paths.sort();
    let mut species = Vec::new();
    for path in paths {
        let parsed = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| ron::from_str::<Species>(&text).map_err(|e| e.to_string()));
        match parsed {
            Ok(s) => species.push(s),
            Err(err) => warn!("plant species {}: {err}", path.display()),
        }
    }
    SpeciesTable(species)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_species_parse_and_have_surfaces() {
        let table = load();
        let sets = load_surfaces();
        assert!(table.0.len() >= 9, "species files missing");
        for s in &table.0 {
            assert!(!s.ages.is_empty(), "{}", s.name);
            assert!(
                sets.bark.contains_key(&s.bark),
                "{}: bark {}",
                s.name,
                s.bark
            );
            assert!(
                sets.leaf.contains_key(&s.leaf),
                "{}: leaf {}",
                s.name,
                s.leaf
            );
        }
        assert!(table.get("silver_birch").is_some());
    }
}
