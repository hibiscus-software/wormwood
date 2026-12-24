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
/// edge and at the rim. For eyes whose map has a grey iris only; an eye
/// that comes with its iris painted has no entry and keeps its colour.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct EyeEntry {
    pub iris_inner: [f32; 3],
    pub iris_outer: [f32; 3],
}

#[derive(Clone, Debug, Deserialize)]
pub struct GarmentEntry {
    /// Where it is worn (`top`, `legs`, `feet`; `body` for one that is
    /// all of them). A character wears one garment to a slot.
    pub slot: String,
    /// The nodes of the body that are not drawn while it is worn, by
    /// their names without the level: the skin it covers, which the
    /// converters put in nodes of its own (`Torso_under`,
    /// `Legs_under_legs`), and whatever else it replaces.
    pub hides: Vec<String>,
    /// Linear RGB of each of its materials, by name. A material not
    /// listed keeps the colour its file gives it.
    #[serde(default)]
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
    #[serde(default)]
    pub eyes: Option<EyeEntry>,
    /// Keys into [`CharacterLibrary::garments`]: what it wears to start
    /// with.
    #[serde(default)]
    pub garments: Vec<String>,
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
            let mut slots = Vec::new();
            for key in &entry.garments {
                let garment = library.garments.get(key);
                assert!(
                    garment.is_some_and(|garment| garment.fits.contains_key(&entry.body)),
                    "{LIBRARY_FILE}: character {id} wears {key:?}, which has no fit for body {:?}",
                    entry.body
                );
                let slot = garment.map(|garment| garment.slot.as_str());
                assert!(
                    !slots.contains(&slot),
                    "{LIBRARY_FILE}: character {id} wears two garments in the slot {slot:?}"
                );
                slots.push(slot);
            }
        }
        library
    }

    /// The key of a character's body: which fit of a worn thing is its.
    pub fn body_of(&self, id: &str) -> Option<&str> {
        self.characters.get(id).map(|entry| entry.body.as_str())
    }

    /// The name map of a character's morph targets, if its files need one.
    pub fn morph_map_of(&self, id: &str) -> Option<&MorphMap> {
        self.morph_maps
            .get(self.characters.get(id)?.morphs.as_ref()?)
    }

    /// The garments a character's entry gives it, by key.
    pub fn garments_of(&self, id: &str) -> Vec<(&str, &GarmentEntry)> {
        self.characters
            .get(id)
            .into_iter()
            .flat_map(|entry| &entry.garments)
            .filter_map(|key| Some((key.as_str(), self.garments.get(key)?)))
            .collect()
    }

    /// The nodes of a character's body that are not drawn while it wears
    /// the garments `worn` (keys), by their names without the level.
    pub fn hidden_by<'a>(
        &'a self,
        id: &str,
        worn: impl Fn(&str) -> bool,
    ) -> impl Iterator<Item = &'a str> {
        self.garments_of(id)
            .into_iter()
            .filter(move |(key, _)| worn(key))
            .flat_map(|(_, garment)| garment.hides.iter().map(String::as_str))
    }

    /// The parts of a character and their files, the body first; a
    /// garment with its key.
    pub fn parts(&self, id: &str) -> Option<Vec<(PartKind, &PartFiles, Option<&str>)>> {
        let entry = self.characters.get(id)?;
        let mut parts = vec![
            (PartKind::Body, self.bodies.get(&entry.body)?, None),
            (PartKind::Head, &entry.head, None),
        ];
        for (kind, hair) in [
            (PartKind::Hair, &entry.hair),
            (PartKind::Brows, &entry.brows),
            (PartKind::Beard, &entry.beard),
            (PartKind::Moustache, &entry.moustache),
        ] {
            if let Some(hair) = hair {
                parts.push((kind, &hair.files, None));
            }
        }
        for (key, garment) in self.garments_of(id) {
            if let Some(fit) = garment.fits.get(&entry.body) {
                parts.push((PartKind::Garment, fit, Some(key)));
            }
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

    /// The JSON of a .glb, or `None` where the file is only a Git LFS
    /// pointer (a checkout without the models).
    fn glb_json(path: &str) -> Option<serde_json::Value> {
        let bytes = std::fs::read(on_disk(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
        if bytes.starts_with(b"version https://git-lfs") {
            return None;
        }
        assert_eq!(&bytes[..4], b"glTF", "{path} is not a .glb");
        let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        Some(serde_json::from_slice(&bytes[20..20 + length]).unwrap())
    }

    fn names(value: &serde_json::Value, pointer: &str) -> Vec<String> {
        value
            .pointer(pointer)
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect()
    }

    /// The joints of a part file's skin, by name.
    fn joints(file: &serde_json::Value) -> Vec<String> {
        let nodes = file["nodes"].as_array().unwrap();
        file["skins"][0]["joints"]
            .as_array()
            .unwrap()
            .iter()
            .map(|joint| {
                nodes[joint.as_u64().unwrap() as usize]["name"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }

    /// Every character's files keep the contract the engine reads them
    /// by: the same joints in every part as in its body, mesh nodes named
    /// `<Part>_LOD<n>`, every map a material names there at every tier,
    /// and, where a morph map is named, every one of the engine's morph
    /// names present on the first level of the head.
    #[test]
    fn part_files_keep_the_contract() {
        let library = CharacterLibrary::load();
        for (id, entry) in &library.characters {
            let mut body_joints: Option<Vec<String>> = None;
            let mut head_targets: Vec<String> = Vec::new();
            for (kind, part, _) in library.parts(id).unwrap() {
                for (path, levels) in [(&part.near, &[0][..]), (&part.far, &[1, 2][..])] {
                    let Some(file) = glb_json(path) else {
                        return;
                    };
                    let mut found = joints(&file);
                    found.sort();
                    match &body_joints {
                        None => body_joints = Some(found),
                        Some(body) => {
                            assert_eq!(&found, body, "{path}: joints differ from the body's")
                        }
                    }
                    for node in file["nodes"].as_array().unwrap() {
                        let Some(mesh) = node.get("mesh").and_then(serde_json::Value::as_u64)
                        else {
                            continue;
                        };
                        let name = node["name"].as_str().unwrap();
                        let level = name
                            .rsplit_once("_LOD")
                            .and_then(|(_, level)| level.parse::<u8>().ok());
                        assert!(
                            level.is_some_and(|level| levels.contains(&level)),
                            "{path}: node {name} is not a level of this file"
                        );
                        if kind == PartKind::Head && level == Some(0) {
                            let mesh = &file["meshes"][mesh as usize];
                            head_targets.extend(names(mesh, "/extras/targetNames"));
                        }
                    }
                    for material in file["materials"].as_array().into_iter().flatten() {
                        let Some(maps) = material
                            .get("extras")
                            .and_then(serde_json::Value::as_object)
                        else {
                            continue;
                        };
                        for (key, stem) in maps {
                            if key.starts_with("iris_") {
                                continue;
                            }
                            let stem = stem.as_str().unwrap();
                            for tier in ["low", "medium", "high", "ultra"] {
                                let there = [&part.textures, &library.shared_textures].iter().any(
                                    |folder| {
                                        on_disk(&format!("{folder}/{stem}.{tier}.ktx2")).exists()
                                    },
                                );
                                assert!(there, "{path}: {key} map {stem}.{tier}.ktx2 is missing");
                            }
                        }
                    }
                }
            }
            assert_eq!(body_joints.map(|joints| joints.len()), Some(101), "{id}");
            if let Some(map) = library.morph_map_of(id) {
                for (name, parts) in map {
                    assert!(
                        parts
                            .iter()
                            .any(|(target, _)| head_targets.contains(target)),
                        "{id}: no target of {name} is in the head"
                    );
                }
            }
        }
    }

    /// The mesh nodes of a file by their names without the level, for
    /// one level.
    fn nodes_of_level(file: &serde_json::Value, level: u8) -> Vec<String> {
        file["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|node| node.get("mesh").is_some())
            .filter_map(|node| {
                let (part, found) = node["name"].as_str()?.rsplit_once("_LOD")?;
                (found.parse() == Ok(level)).then(|| part.to_owned())
            })
            .collect()
    }

    /// What a garment hides is there to hide on some body that wears it
    /// (the bodies of one garment need not be cut alike), and no skin a
    /// converter set aside as covered is left to no garment: it would be
    /// drawn under the cloth for good.
    #[test]
    fn garments_hide_what_the_body_has() {
        let library = CharacterLibrary::load();
        let mut there: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (id, entry) in &library.characters {
            let body = &library.bodies[&entry.body];
            let hidden: Vec<&str> = library.hidden_by(id, |_| true).collect();
            for (path, levels) in [(&body.near, &[0][..]), (&body.far, &[1, 2][..])] {
                let Some(file) = glb_json(path) else {
                    return;
                };
                for &level in levels {
                    let nodes = nodes_of_level(&file, level);
                    for node in nodes.iter().filter(|node| node.contains("_under")) {
                        assert!(
                            hidden.contains(&node.as_str()),
                            "{id}: no garment hides {node} of {path}"
                        );
                    }
                    for key in &entry.garments {
                        there.entry(key).or_default().extend(nodes.iter().cloned());
                    }
                }
            }
        }
        for (key, nodes) in there {
            for node in &library.garments[key].hides {
                assert!(
                    nodes.contains(node),
                    "{key} hides {node}, which no body that wears it has"
                );
            }
        }
    }

    /// Each garment hides its own skin and leaves the rest.
    #[test]
    fn a_garment_hides_only_what_it_covers() {
        let library = CharacterLibrary::load();
        let hidden = |worn: &[&str]| -> Vec<&str> {
            library
                .hidden_by("char_male_01", |key| worn.contains(&key))
                .collect()
        };
        assert!(hidden(&[]).is_empty());
        let trousers = hidden(&["r4_trousers"]);
        assert!(trousers.contains(&"Briefs"));
        assert!(trousers.contains(&"Legs_under_legs"));
        assert!(!trousers.iter().any(|node| node.ends_with("_under_top")));
        let sweater = hidden(&["r4_sweater"]);
        assert!(sweater.contains(&"Torso_under_top"));
        assert!(!sweater.contains(&"Briefs"));
    }

    /// Bevy's own loader takes every part file: a headless app loads each
    /// one whole, as the game does.
    #[test]
    fn the_loader_reads_every_part_file() {
        use bevy::{
            animation::AnimationClip,
            asset::LoadState,
            gltf::{Gltf, GltfPlugin},
            image::ImagePlugin,
            mesh::{MeshPlugin, skinning::SkinnedMeshInverseBindposes},
            world_serialization::WorldSerializationPlugin,
        };

        let library = CharacterLibrary::load();
        let mut paths = Vec::new();
        for id in library.characters.keys() {
            for (_, part, _) in library.parts(id).unwrap() {
                for path in [&part.near, &part.far] {
                    if glb_json(path).is_none() {
                        return;
                    }
                    if !paths.contains(path) {
                        paths.push(path.clone());
                    }
                }
            }
        }
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            MeshPlugin,
            ImagePlugin::default(),
            WorldSerializationPlugin,
            GltfPlugin::default(),
        ))
        .init_asset::<StandardMaterial>()
        .init_asset::<AnimationClip>()
        .init_asset::<SkinnedMeshInverseBindposes>();
        app.finish();
        app.cleanup();
        let server = app.world().resource::<AssetServer>().clone();
        let files: Vec<(String, Handle<Gltf>)> = paths
            .into_iter()
            .map(|path| (path.clone(), server.load(path)))
            .collect();
        let started = std::time::Instant::now();
        loop {
            app.update();
            let mut waiting = false;
            for (path, file) in &files {
                match server.load_state(file) {
                    LoadState::Loaded => {}
                    LoadState::Failed(error) => panic!("{path}: {error}"),
                    _ => waiting = true,
                }
            }
            if !waiting {
                break;
            }
            assert!(
                started.elapsed().as_secs() < 120,
                "the part files did not load"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let files_loaded = app.world().resource::<Assets<Gltf>>();
        for (path, file) in &files {
            let file = files_loaded.get(file).unwrap();
            assert_eq!(file.scenes.len(), 1, "{path}");
            assert!(!file.meshes.is_empty(), "{path}");
        }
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
