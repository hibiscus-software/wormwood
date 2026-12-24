/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Morph targets by name. [`CharacterMorphs`] sits on a character once it
//! is ready; `set("jaw_open", 0.6)` moves that shape on every mesh that has
//! it (head, brows, beard, moustache, at every level of detail that kept
//! it), so nothing outside this file deals in weight indices.
//!
//! Which names exist is the converter's business
//! (`tools/metahuman/blender/contract.py`): it drops a target from a mesh
//! the target does not move, and the lower levels of detail keep only the
//! few that read at a distance.
//!
//! A character whose files bring targets under other names (the ARKit set
//! of the imported characters) names a map in `characters.ron`
//! (`morph_maps`): each of the engine's names is then a sum of the file's
//! own targets, so `set("jaw_open", 0.6)` means the same on every
//! character. The file's own names stay settable too.

use std::collections::BTreeMap;

use bevy::{mesh::morph::MorphWeights, prelude::*};

use super::model::{AssembleSystems, Character, CharacterLibrary, CharacterReady, MorphMap};

/// A character's morph targets and their weights, by name.
#[derive(Component, Clone, Debug, Default)]
pub struct CharacterMorphs {
    /// Weight of each target, and what it moves: places in `slots` and how
    /// much of the weight each gets.
    targets: BTreeMap<String, (f32, Vec<(usize, f32)>)>,
    /// Every morph weight of the character's meshes: the entity whose
    /// [`MorphWeights`] hold it and its index there.
    slots: Vec<(Entity, usize)>,
}

impl CharacterMorphs {
    /// Sets a target's weight (0 is the rest shape, 1 the full shape).
    /// False if the character has no such target.
    pub fn set(&mut self, name: &str, weight: f32) -> bool {
        match self.targets.get_mut(name) {
            Some(target) => {
                target.0 = weight;
                true
            }
            None => false,
        }
    }

    pub fn get(&self, name: &str) -> Option<f32> {
        self.targets.get(name).map(|target| target.0)
    }

    /// Every target the character has, in name order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.targets.keys().map(String::as_str)
    }

    /// Adds the target a mesh holds at `index` under the file's name
    /// `name`: settable by that name, and part of every name of `map`
    /// that lists it.
    fn add(&mut self, entity: Entity, index: usize, name: &str, map: Option<&MorphMap>) {
        let slot = self.slots.len();
        self.slots.push((entity, index));
        let mut share = |name: &str, share: f32| {
            self.targets
                .entry(name.to_owned())
                .or_default()
                .1
                .push((slot, share));
        };
        share(name, 1.0);
        for (engine_name, parts) in map.into_iter().flatten() {
            for (part, weight) in parts {
                if part == name && engine_name != name {
                    share(engine_name, *weight);
                }
            }
        }
    }

    /// What each of `slots` comes to: the sum over the names that move it.
    fn slot_weights(&self) -> Vec<f32> {
        let mut weights = vec![0.0; self.slots.len()];
        for (weight, shares) in self.targets.values() {
            for &(slot, share) in shares {
                weights[slot] += weight * share;
            }
        }
        weights
    }
}

pub(super) fn build(app: &mut App) {
    app.add_observer(find_targets)
        .add_systems(Update, apply.after(AssembleSystems));
}

/// Lists the targets of a character that has just been put together.
/// Weights set before (on a character that has since changed) carry over
/// where the name still exists.
#[allow(clippy::too_many_arguments)]
fn find_targets(
    ready: On<CharacterReady>,
    mut commands: Commands,
    characters: Query<&Character>,
    library: Res<CharacterLibrary>,
    children: Query<&Children>,
    weights: Query<&MorphWeights>,
    meshes: Res<Assets<Mesh>>,
    earlier: Query<&CharacterMorphs>,
) {
    let map = characters
        .get(ready.entity)
        .ok()
        .and_then(|character| library.morph_map_of(&character.id));
    let mut morphs = CharacterMorphs::default();
    for entity in children.iter_descendants(ready.entity) {
        let Ok(weights) = weights.get(entity) else {
            continue;
        };
        let names = weights
            .first_mesh()
            .and_then(|mesh| meshes.get(mesh))
            .and_then(Mesh::morph_target_names);
        for (index, name) in names.into_iter().flatten().enumerate() {
            morphs.add(entity, index, name, map);
        }
    }
    if let Ok(earlier) = earlier.get(ready.entity) {
        for (name, target) in &mut morphs.targets {
            target.0 = earlier.get(name).unwrap_or(0.0);
        }
    }
    commands.entity(ready.entity).insert(morphs);
}

fn apply(
    characters: Query<&CharacterMorphs, Changed<CharacterMorphs>>,
    mut weights: Query<&mut MorphWeights>,
) {
    for morphs in &characters {
        for (&(entity, index), weight) in morphs.slots.iter().zip(morphs.slot_weights()) {
            let Ok(mut weights) = weights.get_mut(entity) else {
                continue;
            };
            if let Some(slot) = weights.weights_mut().get_mut(index) {
                *slot = weight;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> MorphMap {
        ron::from_str(
            r#"{
                "jaw_open": [("jawOpen", 1.0)],
                "viseme_aa": [("jawOpen", 0.6), ("mouthLowerDownLeft", 0.2)],
                "viseme_dd": [("tongueUp", 0.7)],
            }"#,
        )
        .unwrap()
    }

    /// Without a map a file's names are the names, as before.
    #[test]
    fn a_file_in_the_engines_names_needs_no_map() {
        let mut morphs = CharacterMorphs::default();
        morphs.add(Entity::PLACEHOLDER, 0, "jaw_open", None);
        morphs.add(Entity::PLACEHOLDER, 1, "blink_l", None);
        assert!(morphs.set("jaw_open", 0.5));
        assert!(!morphs.set("jawOpen", 0.5));
        assert_eq!(morphs.slot_weights(), vec![0.5, 0.0]);
    }

    /// Names that share a target of the file add up on it, and a name
    /// none of whose targets the file has does not exist.
    #[test]
    fn mapped_names_add_up_on_the_files_targets() {
        let map = map();
        let mut morphs = CharacterMorphs::default();
        morphs.add(Entity::PLACEHOLDER, 0, "jawOpen", Some(&map));
        morphs.add(Entity::PLACEHOLDER, 1, "mouthLowerDownLeft", Some(&map));
        assert!(morphs.set("jaw_open", 0.5));
        assert!(morphs.set("viseme_aa", 1.0));
        assert!(!morphs.set("viseme_dd", 1.0));
        let weights = morphs.slot_weights();
        assert!((weights[0] - 1.1).abs() < 1e-6);
        assert!((weights[1] - 0.2).abs() < 1e-6);
        // The file's own name still works, on top.
        assert!(morphs.set("jawOpen", 0.1));
        assert!((morphs.slot_weights()[0] - 1.2).abs() < 1e-6);
    }

    /// The same target on two meshes (head and brows, or two levels of
    /// detail) moves on both.
    #[test]
    fn a_name_moves_every_mesh_that_has_it() {
        let map = map();
        let mut morphs = CharacterMorphs::default();
        morphs.add(Entity::PLACEHOLDER, 3, "jawOpen", Some(&map));
        morphs.add(Entity::PLACEHOLDER, 0, "jawOpen", Some(&map));
        morphs.set("jaw_open", 0.25);
        assert_eq!(morphs.slot_weights(), vec![0.25, 0.25]);
    }
}
