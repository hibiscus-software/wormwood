/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Loading and putting together a character.
//!
//! Spawn an entity with [`Character`]. Its parts (body, head, hair, brows,
//! beard, moustache, garments: `characters.ron`) are loaded as scenes under
//! it. Every part file carries the whole skeleton; once all are there the
//! parts are bound to the body's skeleton, joint by joint name, and their
//! own copies are removed. [`CharacterReady`] is then triggered on the
//! entity. Changing a [`Character`]'s `id` or `detail` loads it anew.
//!
//! The first level of detail of each part is a file of its own
//! (`<part>.near.glb`), the other two share one (`<part>.far.glb`). A
//! [`Detail::Far`] character loads only the second: nearly all the morph
//! data is in the first.

mod cover;
mod library;
mod lod;

use std::collections::{HashMap, HashSet};

use bevy::{mesh::skinning::SkinnedMesh, prelude::*, world_serialization::WorldInstanceReady};

pub use library::{CharacterLibrary, MorphMap, PartKind};
pub use lod::CharacterLod;

use super::materials::TextureFolders;
use crate::core::loading::required;

/// A character: `id` is its entry in `characters.ron`.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
#[require(Transform, Visibility)]
pub struct Character {
    pub id: String,
    pub detail: Detail,
}

/// How much of a character is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// All three levels of detail, with every morph target.
    Near,
    /// The second and third level only.
    Far,
}

/// Which of a part's two files a scene came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Near,
    Far,
}

/// One part file of a character, as a scene under it.
#[derive(Component, Clone, Debug)]
pub struct CharacterPart {
    pub kind: PartKind,
    pub reach: Reach,
    /// For a garment, its key in `characters.ron`.
    pub garment: Option<String>,
    /// The file, as an asset path.
    pub path: String,
    /// The file itself. A file is only ever asked for whole: asking the
    /// asset server for one labelled piece of a file that is already
    /// loaded (its scene, then later its clip) loads the file again, and
    /// Bevy then respawns every scene made from it, which tears a body out
    /// from under the parts bound to its skeleton.
    pub file: Handle<Gltf>,
}

/// What a character's parts were loaded for.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
struct Loaded(Character);

/// The scene of a part has been spawned.
#[derive(Component, Debug)]
struct PartReady;

/// The character is whole: its parts are bound to one skeleton.
#[derive(Component, Clone, Copy, Debug)]
pub struct Assembled {
    /// The part (a body file) whose skeleton everything is bound to.
    pub skeleton: Entity,
}

/// A mesh of a character: the node `<part>_LOD<lod>` of a part file. Its
/// children are the primitives, one a material.
#[derive(Component, Clone, Debug)]
pub struct MeshNode {
    pub kind: PartKind,
    /// The node's name without the level: `Torso`, `Torso_under_top`,
    /// `Head`.
    pub part: String,
    pub lod: u8,
}

/// Triggered on a [`Character`] when its parts start loading: at first,
/// and again whenever it becomes another character.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct CharacterChosen {
    pub entity: Entity,
}

/// Triggered on a [`Character`] once it is [`Assembled`].
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct CharacterReady {
    pub entity: Entity,
}

/// Loading and putting characters together (`Update`).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AssembleSystems;

pub(super) fn build(app: &mut App) {
    app.insert_resource(CharacterLibrary::load())
        .add_observer(part_ready)
        .add_systems(
            Update,
            (load_parts, spawn_parts, assemble)
                .chain()
                .in_set(AssembleSystems),
        );
    lod::build(app);
    cover::build(app);
}

/// The part and the level of detail a node belongs to, from its name.
fn part_and_level(name: &str) -> Option<(&str, u8)> {
    let (part, level) = name.rsplit_once("_LOD")?;
    Some((part, level.parse().ok()?))
}

/// One of the files a character is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartFile {
    pub kind: PartKind,
    pub reach: Reach,
    /// For a garment, its key in `characters.ron`.
    pub garment: Option<String>,
    pub path: String,
    /// Its texture folder.
    pub textures: String,
}

/// The part files a character is made of.
pub fn part_files(library: &CharacterLibrary, character: &Character) -> Option<Vec<PartFile>> {
    let mut files = Vec::new();
    for (kind, part, garment) in library.parts(&character.id)? {
        let file = |reach, path: &String| PartFile {
            kind,
            reach,
            garment: garment.map(str::to_owned),
            path: path.clone(),
            textures: part.textures.clone(),
        };
        if character.detail == Detail::Near {
            files.push(file(Reach::Near, &part.near));
        }
        files.push(file(Reach::Far, &part.far));
    }
    Some(files)
}

/// A character whose `id` or `detail` may have changed.
type Chosen<'a> = (
    Entity,
    &'a Character,
    Option<&'a Loaded>,
    Option<&'a Children>,
);

/// Starts loading the parts of a new character, or of one that has become
/// another, in place of the parts it had.
fn load_parts(
    mut commands: Commands,
    characters: Query<Chosen, Changed<Character>>,
    parts: Query<(), With<CharacterPart>>,
    library: Res<CharacterLibrary>,
    asset_server: Res<AssetServer>,
) {
    for (root, character, loaded, children) in &characters {
        if loaded.is_some_and(|loaded| loaded.0 == *character) {
            continue;
        }
        let Some(files) = part_files(&library, character) else {
            error!("character: no {:?} in characters.ron", character.id);
            continue;
        };
        for old in children.into_iter().flatten() {
            if parts.contains(*old) {
                commands.entity(*old).despawn();
            }
        }
        // Not drawn until it is whole and standing (`skeleton::pose` shows
        // it): a part alone is in the rest pose of its own skeleton.
        commands
            .entity(root)
            .remove::<Assembled>()
            .insert((Loaded(character.clone()), Visibility::Hidden));
        for part in files {
            let file = required(asset_server.load(part.path.clone()));
            commands.spawn((
                Name::new(format!("{:?} {:?}", part.kind, part.reach)),
                CharacterPart {
                    kind: part.kind,
                    reach: part.reach,
                    garment: part.garment,
                    path: part.path,
                    file,
                },
                TextureFolders(vec![part.textures, library.shared_textures.clone()]),
                Transform::default(),
                Visibility::default(),
                ChildOf(root),
            ));
        }
        commands.trigger(CharacterChosen { entity: root });
    }
}

/// Spawns the scene of each part whose file has arrived.
fn spawn_parts(
    mut commands: Commands,
    parts: Query<(Entity, &CharacterPart), Without<WorldAssetRoot>>,
    files: Res<Assets<Gltf>>,
) {
    for (entity, part) in &parts {
        let Some(file) = files.get(&part.file) else {
            continue;
        };
        match file.scenes.first() {
            Some(scene) => {
                commands
                    .entity(entity)
                    .insert(WorldAssetRoot(scene.clone()));
            }
            None => error!("character: {} has no scene", part.path),
        }
    }
}

fn part_ready(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    parts: Query<(), With<CharacterPart>>,
) {
    if parts.contains(ready.entity) {
        commands.entity(ready.entity).insert(PartReady);
    }
}

/// Binds every part to the body's skeleton once all parts are there.
#[allow(clippy::too_many_arguments)]
fn assemble(
    mut commands: Commands,
    characters: Query<(Entity, &Character, &Children), Without<Assembled>>,
    parts: Query<(&CharacterPart, Has<PartReady>)>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    meshes: Query<(), With<Mesh3d>>,
    mut skins: Query<&mut SkinnedMesh>,
) {
    for (root, character, part_entities) in &characters {
        let found: Vec<(Entity, &CharacterPart, bool)> = part_entities
            .iter()
            .filter_map(|entity| {
                let (part, ready) = parts.get(entity).ok()?;
                Some((entity, part, ready))
            })
            .collect();
        if found.is_empty() || found.iter().any(|&(_, _, ready)| !ready) {
            continue;
        }
        let wanted = match character.detail {
            Detail::Near => Reach::Near,
            Detail::Far => Reach::Far,
        };
        let Some(&(skeleton, _, _)) = found
            .iter()
            .find(|(_, part, _)| part.kind == PartKind::Body && part.reach == wanted)
        else {
            continue;
        };
        // The body's joints by name, from the skin of any of its meshes.
        let Some(joints) = children
            .iter_descendants(skeleton)
            .find_map(|entity| skins.get(entity).ok())
            .map(|skin| {
                skin.joints
                    .iter()
                    .filter_map(|&joint| Some((names.get(joint).ok()?.to_string(), joint)))
                    .collect::<HashMap<String, Entity>>()
            })
        else {
            error!("character {}: the body has no skin", character.id);
            continue;
        };

        for &(part_entity, part, _) in &found {
            let descendants: Vec<Entity> = children.iter_descendants(part_entity).collect();
            let mut own_joints = HashSet::new();
            for &entity in &descendants {
                if let Ok(name) = names.get(entity)
                    && !meshes.contains(entity)
                    && let Some((name, lod)) = part_and_level(name.as_str())
                {
                    commands.entity(entity).insert(MeshNode {
                        kind: part.kind,
                        part: name.to_owned(),
                        lod,
                    });
                }
                if part_entity == skeleton {
                    continue;
                }
                let Ok(mut skin) = skins.get_mut(entity) else {
                    continue;
                };
                for joint in &mut skin.joints {
                    own_joints.insert(*joint);
                    match names
                        .get(*joint)
                        .ok()
                        .and_then(|name| joints.get(name.as_str()))
                    {
                        Some(&shared) => *joint = shared,
                        None => error!(
                            "character {}: {:?} has a joint the body lacks",
                            character.id, part.kind
                        ),
                    }
                }
            }
            // The part's own copy of the skeleton is of no use any more:
            // remove it from its topmost joint down.
            for &joint in &own_joints {
                let below_joint = parents
                    .get(joint)
                    .is_ok_and(|parent| own_joints.contains(&parent.parent()));
                if !below_joint {
                    commands.entity(joint).despawn();
                }
            }
        }
        commands.entity(root).insert(Assembled { skeleton });
        commands.trigger(CharacterReady { entity: root });
    }
}
