/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! An item's model in the world: put [`item_scene`] on an entity and the
//! scene of that file is spawned under it with its textures bound.
//!
//! A file is only ever loaded whole and its scene taken out of it: asking
//! Bevy for one labelled piece of a file that is already loaded loads the
//! file again (see `docs/decisions/0020-character-body.md`).

use std::collections::HashMap;

use bevy::{prelude::*, world_serialization::WorldAssetRoot};

use crate::{character::materials::TextureFolders, core::loading::required};

use super::defs::load::textures_folder;

/// The scene an entity shows: an asset path, `<file>.gltf#Scene0`.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct ItemScene(pub String);

/// Nodes of the entity's scene, by name, that are not shown: rounds
/// gone from a heap, clips gone from a carton (handoff W4). It can be
/// changed while the scene stands.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct Hidden(pub Vec<String>);

/// What of an entity's [`Hidden`] has been done: the names, and how
/// many nodes the scene had brought then.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
struct HiddenDone(Vec<String>, usize);

/// The glTF files asked for so far, by path.
#[derive(Resource, Default)]
struct SceneFiles(HashMap<String, Handle<Gltf>>);

/// Shows the scene at `path`, placed at `at` under its parent, with the
/// maps of its item's folder.
pub fn item_scene(path: &str, at: Transform) -> impl Bundle {
    (
        ItemScene(path.to_owned()),
        TextureFolders(vec![textures_folder(path)]),
        at,
        Visibility::default(),
    )
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<SceneFiles>()
        .add_systems(Update, (spawn_scenes, hide));
}

/// Spawns the scene of each entity whose file has arrived.
fn spawn_scenes(
    mut commands: Commands,
    waiting: Query<(Entity, &ItemScene), Without<WorldAssetRoot>>,
    mut files: ResMut<SceneFiles>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
) {
    for (entity, scene) in &waiting {
        let file = scene.0.split('#').next().unwrap_or(&scene.0);
        if !files.0.contains_key(file) {
            files.0.insert(
                file.to_owned(),
                required(asset_server.load(file.to_owned())),
            );
        }
        let Some(gltf) = gltfs.get(&files.0[file]) else {
            continue;
        };
        match gltf.scenes.first() {
            Some(scene) => {
                commands
                    .entity(entity)
                    .insert(WorldAssetRoot(scene.clone()));
            }
            None => error!("inventory: {file} has no scene"),
        }
    }
}

/// Hides the nodes an entity's [`Hidden`] names and shows those it no
/// longer does, whenever the list changes or the scene brings more.
fn hide(
    mut commands: Commands,
    mut scenes: Query<(Entity, &Hidden, Option<&mut HiddenDone>)>,
    children: Query<&Children>,
    mut nodes: Query<(&Name, &mut Visibility)>,
) {
    for (entity, hidden, done) in &mut scenes {
        let brought = children.iter_descendants(entity).count();
        let before = match &done {
            Some(done) if done.0 == hidden.0 && done.1 == brought => continue,
            Some(done) => done.0.clone(),
            None => Vec::new(),
        };
        for node in children.iter_descendants(entity) {
            let Ok((name, mut shown)) = nodes.get_mut(node) else {
                continue;
            };
            let name = name.as_str();
            if hidden.0.iter().any(|other| other == name) {
                *shown = Visibility::Hidden;
            } else if before.iter().any(|other| other == name) {
                *shown = Visibility::Inherited;
            }
        }
        let now = HiddenDone(hidden.0.clone(), brought);
        match done {
            Some(mut done) => *done = now,
            None => {
                commands.entity(entity).insert(now);
            }
        }
    }
}
