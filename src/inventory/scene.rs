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
        .add_systems(Update, spawn_scenes);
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
