/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Reads the definitions: every `.ron` file in `assets/data/items/`, each a
//! list of definitions, in the order of their file names.

use std::path::Path;

use crate::core::tiered_textures::on_disk;

use super::{Bounds, Definitions, ItemDef, Models};

/// The folder of definition files, under `assets/`.
const ITEMS_FOLDER: &str = "data/items";

impl Definitions {
    /// Reads the data files. They are part of the game: a missing folder or
    /// a broken file stops the start with the reason.
    pub fn load() -> Self {
        let folder = on_disk(ITEMS_FOLDER);
        let mut files: Vec<_> = std::fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|extension| extension == "ron"))
            .collect();
        files.sort();
        let mut defs = Vec::new();
        for path in files {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            defs.extend(parse(&text, &path.display().to_string()));
        }
        for def in &mut defs {
            for finish in &mut def.finishes {
                finish.present = on_disk(file_of(&finish.models.inventory)).is_file()
                    && textures_present(&finish.models);
            }
        }
        check(&defs);
        let mut definitions = Self::new(defs);
        let scenes: Vec<String> = definitions.scenes().map(str::to_owned).collect();
        for scene in scenes {
            if let Some(bounds) = Bounds::read(&scene) {
                definitions.bounds.insert(scene, bounds);
            }
        }
        definitions
    }
}

/// A scene path without its label.
fn file_of(scene: &str) -> &str {
    scene.split('#').next().unwrap_or(scene)
}

/// Whether the base colour a finish's scene names is on disk. A finish is
/// its base colour: two of the BB-102's are kept off the repository.
fn textures_present(models: &Models) -> bool {
    let file = on_disk(file_of(&models.inventory));
    let Ok(text) = std::fs::read_to_string(&file) else {
        return false;
    };
    let Some(stem) = base_colour_stem(&text) else {
        return true;
    };
    let folder = textures_folder(&models.inventory);
    std::fs::read_dir(on_disk(&folder)).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(&format!("{stem}."))
        })
    })
}

/// The `base_color` stem in a converted glTF file's material extras.
fn base_colour_stem(gltf: &str) -> Option<String> {
    let after = gltf.split("\"base_color\"").nth(1)?;
    let mut quoted = after.split('"');
    quoted.next()?;
    quoted.next().map(str::to_owned)
}

/// Where the textures of a scene under `models/items/<ID>/` are kept.
pub fn textures_folder(scene: &str) -> String {
    let id = Path::new(file_of(scene))
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("textures/items/{id}")
}

fn parse(text: &str, from: &str) -> Vec<ItemDef> {
    ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"))
}

fn check(defs: &[ItemDef]) {
    for (at, def) in defs.iter().enumerate() {
        let id = &def.id;
        assert!(
            defs[..at].iter().all(|other| other.id != *id),
            "{ITEMS_FOLDER}: {id} is defined twice"
        );
        assert!(
            def.size.0 > 0 && def.size.1 > 0 && def.weight_kg >= 0.0,
            "{ITEMS_FOLDER}: {id} needs a size and a weight"
        );
        assert!(
            def.compartments().all(|(w, h)| w > 0 && h > 0),
            "{ITEMS_FOLDER}: {id} has an empty compartment"
        );
        assert!(
            def.storage.is_empty() || def.is_pack(),
            "{ITEMS_FOLDER}: {id} has storage but is worn nowhere"
        );
        assert!(
            !def.finishes.is_empty() || !def.models.inventory.is_empty(),
            "{ITEMS_FOLDER}: {id} has no inventory scene"
        );
        assert!(
            !def.carried_by_hand() || def.hold.is_some(),
            "{ITEMS_FOLDER}: {id} is carried in the hands and has no hold"
        );
        assert!(
            def.stows() || !def.is_pack(),
            "{ITEMS_FOLDER}: {id} is a pack that cannot be stowed"
        );
        if let Some(holds) = &def.holds {
            assert!(
                holds.litres > 0.0
                    && !holds.fluids.is_empty()
                    && holds.fluids.iter().all(|(_, density)| *density > 0.0),
                "{ITEMS_FOLDER}: {id} holds nothing, or something weightless"
            );
        }
        if let Some(usage) = &def.usage {
            assert!(
                usage.seconds > 0.0 && !usage.effects.is_empty(),
                "{ITEMS_FOLDER}: {id} is used in no time or to no effect"
            );
        }
    }
}

#[cfg(test)]
impl Definitions {
    /// The data files as they are in the repository, for tests.
    pub fn from_repository() -> Self {
        let mut defs = Vec::new();
        for (name, text) in [
            (
                "backpacks.ron",
                include_str!("../../../assets/data/items/backpacks.ron"),
            ),
            (
                "medical.ron",
                include_str!("../../../assets/data/items/medical.ron"),
            ),
            (
                "vehicle.ron",
                include_str!("../../../assets/data/items/vehicle.ron"),
            ),
        ] {
            defs.extend(parse(text, name));
        }
        check(&defs);
        Self::new(defs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped files read, and the two packs hold what Cody gave them
    /// (the RD-54 three cells by four, the Berkut four by five).
    #[test]
    fn the_shipped_definitions_read() {
        let defs = Definitions::from_repository();
        let rd54 = defs.get(defs.find("GEAR_PACK_RD54").unwrap());
        assert_eq!(rd54.capacity(), 12);
        assert_eq!(rd54.size, (3, 3));
        let bb102 = defs.get(defs.find("GEAR_PACK_BB102").unwrap());
        assert_eq!(bb102.capacity(), 20);
        assert_eq!(
            bb102.full_name(1),
            "WARTECH Berkut BB-102 backpack (A-TACS FG)"
        );
        assert_eq!(bb102.finishes.len(), 5);
        assert!(defs.find("MED_DRESS_GAUZE").is_some());
    }

    #[test]
    fn finds_the_base_colour() {
        let gltf = r#"{"extras": {"base_color": "GEAR_PACK_BB102_EMR_BaseColor", "orm": "x"}}"#;
        assert_eq!(
            base_colour_stem(gltf).as_deref(),
            Some("GEAR_PACK_BB102_EMR_BaseColor")
        );
        assert_eq!(
            textures_folder("models/items/GEAR_PACK_BB102/GEAR_PACK_BB102_INV.gltf#Scene0"),
            "textures/items/GEAR_PACK_BB102"
        );
    }
}
