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
    /// How a pack sits on each body, by body key.
    #[serde(default)]
    pub pack_fits: BTreeMap<String, PackFit>,
    pub garments: BTreeMap<String, GarmentEntry>,
    pub characters: BTreeMap<String, CharacterEntry>,
}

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

/// How a pack sits on a body: where its origin is from the pack socket
/// (metres, in the socket's space), how it is turned there (degrees: yaw,
/// pitch, roll) and how much larger or smaller it is.
///
/// Its shoulder straps are wrapped onto the body
/// (`character::wearables::straps`): `strap_width` first brings them to
/// this share of their distance apart, for shoulders narrower than the
/// pack was made for, and `strap_clearance` is how far off the body
/// their inside lies, metres.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct PackFit {
    pub at: [f32; 3],
    pub turn: [f32; 3],
    pub scale: f32,
    pub strap_width: f32,
    pub strap_clearance: f32,
}

impl Default for PackFit {
    fn default() -> Self {
        Self {
            at: [0.0; 3],
            turn: [0.0; 3],
            scale: 1.0,
            strap_width: 1.0,
            strap_clearance: 0.0,
        }
    }
}

impl PackFit {
    pub fn transform(self) -> Transform {
        let [yaw, pitch, roll] = self.turn.map(f32::to_radians);
        Transform {
            translation: Vec3::from_array(self.at),
            rotation: Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll),
            scale: Vec3::splat(self.scale),
        }
    }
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
    /// How a pack sits on a character's body.
    pub fn pack_fit_of(&self, id: &str) -> PackFit {
        self.characters
            .get(id)
            .and_then(|entry| self.pack_fits.get(&entry.body))
            .copied()
            .unwrap_or_default()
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
}
