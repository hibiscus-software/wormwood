/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Reads the definitions: every `.ron` file in `assets/data/items/`, each a
//! list of definitions, in the order of their file names.

use std::path::Path;

use crate::core::tiered_textures::on_disk;

use super::{Bounds, Definitions, ItemDef, Models, Motion, Placement, Rig, StateDef};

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
        definitions.read_rigs();
        for problem in definitions.rig_problems() {
            bevy::log::error!("{ITEMS_FOLDER}: {problem}");
        }
        definitions
    }

    /// Reads the nodes and clips of the models that are put together
    /// from parts, where their files are there.
    fn read_rigs(&mut self) {
        let scenes: Vec<String> = self
            .iter()
            .filter(|(_, def)| def.assembles())
            .map(|(_, def)| def.models.inventory.clone())
            .collect();
        for scene in scenes {
            if let Some(rig) = Rig::read(&scene) {
                self.rigs.insert(scene, rig);
            }
        }
    }

    /// Every node and clip the data names that its model does not have,
    /// among the models that were there to be read.
    pub fn rig_problems(&self) -> Vec<String> {
        fn node(out: &mut Vec<String>, id: &str, of: &ItemDef, rig: &Rig, name: &str, what: &str) {
            if rig.node(name).is_none() {
                out.push(format!(
                    "{id}: {what} node {name} is not in the model of {}",
                    of.id
                ));
            }
        }
        fn clip(out: &mut Vec<String>, id: &str, of: &ItemDef, rig: &Rig, name: &str) {
            if rig.clip(name).is_none() {
                out.push(format!(
                    "{id}: clip {name} is not in the model of {}",
                    of.id
                ));
            }
        }
        let mut out = Vec::new();
        for (_, def) in self.iter().filter(|(_, def)| def.assembles()) {
            let id = &def.id;
            let Some(rig) = self.rig_of(def) else {
                continue;
            };
            let mut with = Vec::new();
            for state in def.states() {
                match &state.motion {
                    Motion::Clips {
                        to_moved,
                        to_rest,
                        with: partner,
                        ..
                    } => {
                        clip(&mut out, id, def, rig, to_moved);
                        clip(&mut out, id, def, rig, to_rest);
                        if let Some((moved, rest)) = partner {
                            with.extend([moved, rest]);
                        }
                    }
                    Motion::Slide { nodes, .. } => {
                        for name in nodes {
                            node(&mut out, id, def, rig, name, "slide");
                        }
                    }
                    Motion::Turn { node: name, .. } => node(&mut out, id, def, rig, name, "turn"),
                }
            }
            for contact in def.contacts() {
                if let Some(name) = &contact.node {
                    node(&mut out, id, def, rig, name, "contact");
                }
            }
            for cycle in def.cycles() {
                clip(&mut out, id, def, rig, &cycle.clip);
            }
            for slot in &def.slots {
                if let Some(name) = &slot.anchor.node {
                    node(&mut out, id, def, rig, name, "slot anchor");
                }
            }
            if let Some(name) = def.part.as_ref().and_then(|part| part.anchor.node.as_ref()) {
                node(&mut out, id, def, rig, name, "anchor");
            }
            // What it names on the part it is fitted to is looked for on
            // everything that could be that part.
            let Some(part) = &def.part else {
                continue;
            };
            let hosts = self.iter().filter(|(_, host)| {
                host.slots
                    .iter()
                    .any(|slot| slot.accepts.contains(&part.fits))
            });
            for (_, host) in hosts {
                let Some(host_rig) = self.rig_of(host) else {
                    continue;
                };
                for name in &part.hides {
                    node(&mut out, id, host, host_rig, name, "hidden");
                }
                if let Placement::OnSocket(name) = &part.placement {
                    node(&mut out, id, host, host_rig, name, "socket");
                }
                for name in &with {
                    clip(&mut out, id, host, host_rig, name);
                }
            }
        }
        out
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

/// Where the textures of a scene are kept: the folder of its file, under
/// `textures/` where the file is under `models/`
/// (`models/items/<ID>/` has its maps in `textures/items/<ID>/`).
pub fn textures_folder(scene: &str) -> String {
    let folder = Path::new(file_of(scene))
        .parent()
        .map(|folder| folder.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let under = folder.strip_prefix("models/").unwrap_or(&folder);
    format!("textures/{under}")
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
        check_parts(def);
    }
    check_ammo(defs);
}

/// What a round, a carton and a magazine must have right.
fn check_ammo(defs: &[ItemDef]) {
    for def in defs {
        let id = &def.id;
        if let Some(ammo) = &def.ammo {
            assert!(
                ammo.stack > 0 && def.size == (1, 1) && !ammo.pile.inventory.is_empty(),
                "{ITEMS_FOLDER}: {id} is a round: one cell, a stack and a heap"
            );
            assert!(
                ammo.mass_g > 0.0 && ammo.velocity_ms > 0.0 && ammo.bc_g7 > 0.0,
                "{ITEMS_FOLDER}: {id} needs a mass, a speed and a ballistic coefficient"
            );
            assert!(
                ammo.tracer.is_none_or(|tracer| tracer.to_m > tracer.from_m),
                "{ITEMS_FOLDER}: {id} burns out before it lights"
            );
        }
        if let Some(carton) = &def.carton {
            let round = defs.iter().find(|other| other.id == carton.round);
            assert!(
                round.is_some_and(|round| round.ammo.is_some()) && carton.holds > 0,
                "{ITEMS_FOLDER}: {id} holds no round that is defined"
            );
            assert!(
                def.ammo.is_none() && def.usage.is_none() && def.poses.is_empty(),
                "{ITEMS_FOLDER}: {id} is a carton and nothing else"
            );
        }
        if let Some(magazine) = &def.magazine {
            assert!(
                magazine.capacity > 0 && !magazine.calibre.is_empty(),
                "{ITEMS_FOLDER}: {id} holds no rounds of no calibre"
            );
        }
    }
}

/// What a weapon or a part must have right for the rules to hold.
fn check_parts(def: &ItemDef) {
    let id = &def.id;
    assert!(
        def.weapon.is_none() || def.part.is_none(),
        "{ITEMS_FOLDER}: {id} is a weapon and a part of one"
    );
    assert!(
        !def.assembles() || (def.poses.is_empty() && def.finishes.is_empty() && !def.is_pack()),
        "{ITEMS_FOLDER}: {id} is put together from parts: it has no poses, finishes or storage"
    );
    for (at, slot) in def.slots.iter().enumerate() {
        assert!(
            !slot.accepts.is_empty() && def.slots[..at].iter().all(|other| other.id != slot.id),
            "{ITEMS_FOLDER}: {id} slot {} takes nothing, or is there twice",
            slot.id
        );
    }
    for requirement in def.part.iter().flat_map(|part| &part.requires) {
        assert!(
            !requirement.tag.is_empty() && !requirement.reason.is_empty(),
            "{ITEMS_FOLDER}: {id} requires something without a tag or a reason"
        );
    }
    assert!(
        def.slots.len() < usize::from(u8::MAX) && def.states().len() < usize::from(u8::MAX),
        "{ITEMS_FOLDER}: {id} has too many slots or states"
    );
    if let Some(part) = &def.part {
        assert!(
            !part.fits.is_empty(),
            "{ITEMS_FOLDER}: {id} fits no interface"
        );
    }
    let states = def.states();
    for (at, state) in states.iter().enumerate() {
        assert!(
            states[..at].iter().all(|other| other.id != state.id),
            "{ITEMS_FOLDER}: {id} has the state {} twice",
            state.id
        );
        check_state(id, state);
    }
    let known = |state: &String| def.state(state).is_some();
    for cycle in def.cycles() {
        assert!(
            cycle
                .needs
                .iter()
                .chain(&cycle.sets)
                .all(|(state, _)| known(state)),
            "{ITEMS_FOLDER}: {id} cycle {} names a state it has not got",
            cycle.id
        );
    }
    if let Some(weapon) = &def.weapon {
        assert!(
            !weapon.fire_modes.is_empty() && !weapon.calibre.is_empty(),
            "{ITEMS_FOLDER}: {id} needs a calibre and a fire mode"
        );
        if let Some(selector) = &weapon.selector {
            let values = def
                .state(selector)
                .map(|state| states[usize::from(state)].values.len());
            assert!(
                values == Some(weapon.fire_modes.len()),
                "{ITEMS_FOLDER}: {id} selector needs a value for each fire mode"
            );
        }
    }
}

fn check_state(id: &str, state: &StateDef) {
    let values = state.values.len();
    let right = match &state.motion {
        Motion::Clips { .. } => values == 2,
        Motion::Slide { nodes, seconds, .. } => values == 2 && !nodes.is_empty() && *seconds > 0.0,
        Motion::Turn {
            degrees, seconds, ..
        } => values >= 2 && degrees.len() == values && *seconds > 0.0,
    };
    assert!(
        right && values < usize::from(u8::MAX),
        "{ITEMS_FOLDER}: {id} state {} has the wrong number of values for how it moves",
        state.id
    );
    assert!(
        state.menu.as_ref().is_none_or(|menu| menu.len() == values),
        "{ITEMS_FOLDER}: {id} state {} needs a menu label for each value",
        state.id
    );
    assert!(
        state.stands.is_none() || (values == 2 && state.menu.is_none() && state.handled.is_none()),
        "{ITEMS_FOLDER}: {id} state {} stands by itself: two values, no menu, no key",
        state.id
    );
}

#[cfg(test)]
impl Definitions {
    /// The data files as they are in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::from_repository_with("[]")
    }

    /// The repository's data files and, after them, the definitions of
    /// `more` (a list written as the files are): for what a test needs
    /// that the game has not got.
    pub fn from_repository_with(more: &str) -> Self {
        let mut defs = Vec::new();
        for (name, text) in [
            (
                "ammo.ron",
                include_str!("../../../assets/data/items/ammo.ron"),
            ),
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
            (
                "weapons.ron",
                include_str!("../../../assets/data/items/weapons.ron"),
            ),
        ] {
            defs.extend(parse(text, name));
        }
        defs.extend(parse(more, "a test's own definitions"));
        check(&defs);
        let mut definitions = Self::new(defs);
        // The models are large files kept in LFS: where they are there,
        // the tests that need them run.
        definitions.read_rigs();
        definitions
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
        assert_eq!(
            textures_folder("models/weapons/brn180/WPN_AR_BRN180.gltf#Scene0"),
            "textures/weapons/brn180"
        );
    }
}
