/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! `assets/data/characters.ron`: which files and which parameters make up
//! each character. A new head, hair style or garment is a new entry there
//! and needs no code.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::Deserialize;

use crate::core::tiered_textures::on_disk;

/// The data file, relative to the asset root.
const LIBRARY_FILE: &str = "data/characters.ron";

/// Every character the game knows, by id.
#[derive(Resource, Clone, Debug, Deserialize)]
pub struct CharacterLibrary {
    /// Textures that are the same files for every character.
    pub shared_textures: String,
    pub lod: LodDistances,
    /// Bodies by key (one per sex): several heads share one.
    pub bodies: BTreeMap<String, PartFiles>,
    pub garments: BTreeMap<String, GarmentEntry>,
    /// Name maps for characters whose files name their morph targets
    /// otherwise than the engine does, by key.
    #[serde(default)]
    pub morph_maps: BTreeMap<String, MorphMap>,
    pub characters: BTreeMap<String, CharacterEntry>,
}

/// The engine's morph target names in terms of a file's own: each is the
/// sum of the file's targets listed for it, at those weights.
pub type MorphMap = BTreeMap<String, Vec<(String, f32)>>;

/// Where the levels of detail hand over, metres from the camera.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct LodDistances {
    /// First to second level.
    pub near: f32,
    /// Second to third level.
    pub far: f32,
    /// Width of each hand-over, in which the two levels are dithered into
    /// each other.
    pub margin: f32,
}

/// One part of a character: the file of its first level of detail, the
/// file of its other two, and the folder of its textures.
#[derive(Clone, Debug, Deserialize)]
pub struct PartFiles {
    pub near: String,
    pub far: String,
    pub textures: String,
}

/// Hair cards (head hair, brows, beard, moustache) and their colour.
#[derive(Clone, Debug, Deserialize)]
pub struct HairEntry {
    pub files: PartFiles,
    /// Linear RGB: the base colour of the card material.
    pub colour: [f32; 3],
}

/// Iris colour: linear RGB factors on the shared grey iris, at the pupil's
/// edge and at the rim.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct EyeEntry {
    pub iris_inner: [f32; 3],
    pub iris_outer: [f32; 3],
}

#[derive(Clone, Debug, Deserialize)]
pub struct GarmentEntry {
    /// The body parts the garment covers: their `<Part>_under` nodes are
    /// hidden while it is worn.
    pub hides: Vec<String>,
    /// Linear RGB of each of its materials, by name.
    pub colours: BTreeMap<String, [f32; 3]>,
    /// Its fit for each body, by body key.
    pub fits: BTreeMap<String, PartFiles>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CharacterEntry {
    /// Key into [`CharacterLibrary::bodies`].
    pub body: String,
    pub head: PartFiles,
    #[serde(default)]
    pub hair: Option<HairEntry>,
    #[serde(default)]
    pub brows: Option<HairEntry>,
    #[serde(default)]
    pub beard: Option<HairEntry>,
    #[serde(default)]
    pub moustache: Option<HairEntry>,
    /// Linear RGB factor on the body's skin (not the palms, soles and
    /// nails), which brings a shared body to this head's skin tone.
    pub skin_tint: [f32; 3],
    pub eyes: EyeEntry,
    /// Key into [`CharacterLibrary::garments`]: what it wears to start with.
    #[serde(default)]
    pub garment: Option<String>,
    /// Key into [`CharacterLibrary::morph_maps`], for files whose morph
    /// targets are not in the engine's names.
    #[serde(default)]
    pub morphs: Option<String>,
}

/// The kinds of part a character is put together from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PartKind {
    Body,
    Head,
    Hair,
    Brows,
    Beard,
    Moustache,
    Garment,
}

impl PartKind {
    /// Parts of the head: not drawn for the eyes that look out of it.
    pub fn of_head(self) -> bool {
        !matches!(self, Self::Body | Self::Garment)
    }
}

impl CharacterLibrary {
    /// Reads the data file. It is part of the game: a missing or broken
    /// file stops the start with the reason.
    pub fn load() -> Self {
        let path = on_disk(LIBRARY_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let library: Self =
            ron::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for (id, entry) in &library.characters {
            assert!(
                library.bodies.contains_key(&entry.body),
                "{LIBRARY_FILE}: character {id} names the unknown body {:?}",
                entry.body
            );
            if let Some(map) = &entry.morphs {
                assert!(
                    library.morph_maps.contains_key(map),
                    "{LIBRARY_FILE}: character {id} names the unknown morph map {map:?}"
                );
            }
            if let Some(garment) = &entry.garment {
                let fits = library.garments.get(garment).map(|garment| &garment.fits);
                assert!(
                    fits.is_some_and(|fits| fits.contains_key(&entry.body)),
                    "{LIBRARY_FILE}: character {id} wears {garment:?}, which has no fit for body {:?}",
                    entry.body
                );
            }
        }
        library
    }

    /// The garment a character's entry gives it.
    /// The key of a character's body: which fit of a worn thing is its.
    pub fn body_of(&self, id: &str) -> Option<&str> {
        self.characters.get(id).map(|entry| entry.body.as_str())
    }

    /// The name map of a character's morph targets, if its files need one.
    pub fn morph_map_of(&self, id: &str) -> Option<&MorphMap> {
        self.morph_maps
            .get(self.characters.get(id)?.morphs.as_ref()?)
    }

    pub fn garment_of(&self, id: &str) -> Option<&GarmentEntry> {
        self.garments
            .get(self.characters.get(id)?.garment.as_ref()?)
    }

    /// The parts of a character and their files, the body first.
    pub fn parts(&self, id: &str) -> Option<Vec<(PartKind, &PartFiles)>> {
        let entry = self.characters.get(id)?;
        let mut parts = vec![
            (PartKind::Body, self.bodies.get(&entry.body)?),
            (PartKind::Head, &entry.head),
        ];
        for (kind, hair) in [
            (PartKind::Hair, &entry.hair),
            (PartKind::Brows, &entry.brows),
            (PartKind::Beard, &entry.beard),
            (PartKind::Moustache, &entry.moustache),
        ] {
            if let Some(hair) = hair {
                parts.push((kind, &hair.files));
            }
        }
        if let Some(garment) = entry
            .garment
            .as_ref()
            .and_then(|key| self.garments.get(key))
            && let Some(fit) = garment.fits.get(&entry.body)
        {
            parts.push((PartKind::Garment, fit));
        }
        Some(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_file_parses() {
        let text = include_str!("../../../assets/data/characters.ron");
        let library: CharacterLibrary = ron::from_str(text).unwrap();
        for id in library.characters.keys() {
            let parts = library.parts(id).unwrap();
            assert_eq!(parts[0].0, PartKind::Body);
        }
        assert!(library.lod.near < library.lod.far);
    }

    /// A morph map names every one of the engine's targets (the list the
    /// MetaHuman converter bakes), so a caller's names work on every
    /// character.
    #[test]
    fn morph_maps_cover_the_engines_names() {
        let text = include_str!("../../../assets/data/characters.ron");
        let library: CharacterLibrary = ron::from_str(text).unwrap();
        let engine = include_str!("../../../tools/metahuman/blender/expressions.json");
        let names: Vec<&str> = engine
            .lines()
            .filter_map(|line| {
                line.trim()
                    .strip_suffix(": {")?
                    .strip_prefix('"')?
                    .strip_suffix('"')
            })
            .filter(|name| *name != "expressions")
            .collect();
        assert_eq!(names.len(), 40);
        for (key, map) in &library.morph_maps {
            for name in &names {
                assert!(
                    map.get(*name).is_some_and(|parts| !parts.is_empty()),
                    "morph map {key} lacks {name}"
                );
            }
            assert_eq!(map.len(), names.len(), "morph map {key} has unknown names");
        }
    }
}
