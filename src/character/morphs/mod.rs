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

use std::collections::BTreeMap;

use bevy::{mesh::morph::MorphWeights, prelude::*};

use super::model::{AssembleSystems, CharacterReady};

/// A character's morph targets and their weights, by name.
#[derive(Component, Clone, Debug, Default)]
pub struct CharacterMorphs {
    /// Weight of each target, and where it is: the entities whose
    /// [`MorphWeights`] hold it and its index there.
    targets: BTreeMap<String, (f32, Vec<(Entity, usize)>)>,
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
}

pub(super) fn build(app: &mut App) {
    app.add_observer(find_targets)
        .add_systems(Update, apply.after(AssembleSystems));
}

/// Lists the targets of a character that has just been put together.
/// Weights set before (on a character that has since changed) carry over
/// where the name still exists.
fn find_targets(
    ready: On<CharacterReady>,
    mut commands: Commands,
    children: Query<&Children>,
    weights: Query<&MorphWeights>,
    meshes: Res<Assets<Mesh>>,
    earlier: Query<&CharacterMorphs>,
) {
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
            morphs
                .targets
                .entry(name.clone())
                .or_default()
                .1
                .push((entity, index));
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
        for (weight, places) in morphs.targets.values() {
            for &(entity, index) in places {
                let Ok(mut weights) = weights.get_mut(entity) else {
                    continue;
                };
                if let Some(slot) = weights.weights_mut().get_mut(index) {
                    *slot = *weight;
                }
            }
        }
    }
}
