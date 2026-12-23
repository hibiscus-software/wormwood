/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a character wears: the one garment its entry in `characters.ron`
//! names, on or off ([`Wearing`]), and a place on its back for a pack
//! ([`PackMount`]).
//!
//! The pack mount is an entity on `socket_back`, at the socket itself.
//! The worn scenes of packs are made for it: each is fitted to one body,
//! bag, straps and all, and hangs there untouched. Which scene that is,
//! is for whoever owns the character to say.
//!
//! A garment lists the body parts it covers (`hides`). The converter has
//! cut each of those in two: the skin that still shows, and the skin under
//! the cloth, in nodes named `<Part>_under`. While the garment is on, the
//! covered skin is not drawn (it would poke through the cloth and costs
//! triangles nobody sees); taken off, the whole body is there.

use std::collections::HashMap;

use bevy::{gltf::GltfMaterialName, prelude::*};

use super::{
    model::{
        AssembleSystems, Character, CharacterChosen, CharacterLibrary, CharacterPart,
        CharacterReady, MeshNode, PartKind,
    },
    skeleton::{Bone, CharacterSkeleton, Socket},
};

/// The suffix of a node that holds skin a garment covers.
const COVERED_SUFFIX: &str = "_under";

/// Whether the character has its garment on.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wearing(pub bool);

/// Where a pack hangs on the character: make it the parent of the pack.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackMount(pub Entity);

/// Marks the entity a [`PackMount`] points at.
#[derive(Component, Clone, Copy, Debug)]
struct PackMountPoint;

pub(super) fn build(app: &mut App) {
    app.add_observer(dress)
        .add_observer(colour_garment)
        .add_systems(Update, (show_worn, mount_pack).after(AssembleSystems));
}

/// Gives every character its pack mount, and a new one when its
/// skeleton has been put together again.
fn mount_pack(
    mut commands: Commands,
    characters: Query<(Entity, &CharacterSkeleton, Option<&PackMount>)>,
    points: Query<&ChildOf, With<PackMountPoint>>,
) {
    for (root, skeleton, mount) in &characters {
        let Some(socket) = skeleton.get(Bone::Socket(Socket::Back)) else {
            continue;
        };
        let hangs = mount
            .and_then(|mount| points.get(mount.0).ok())
            .is_some_and(|parent| parent.parent() == socket);
        if hangs {
            continue;
        }
        if let Some(old) = mount
            && points.contains(old.0)
        {
            commands.entity(old.0).despawn();
        }
        let point = commands
            .spawn((
                Name::new("Pack mount"),
                PackMountPoint,
                Transform::IDENTITY,
                Visibility::default(),
                ChildOf(socket),
            ))
            .id();
        commands.entity(root).insert(PackMount(point));
    }
}

/// A character starts out wearing what its entry gives it.
fn dress(chosen: On<CharacterChosen>, mut commands: Commands, wearing: Query<(), With<Wearing>>) {
    if !wearing.contains(chosen.entity) {
        commands.entity(chosen.entity).insert(Wearing(true));
    }
}

/// Gives the garment the colours `characters.ron` lists for its materials.
#[allow(clippy::too_many_arguments)]
fn colour_garment(
    ready: On<CharacterReady>,
    mut commands: Commands,
    characters: Query<&Character>,
    library: Res<CharacterLibrary>,
    children: Query<&Children>,
    parts: Query<&CharacterPart>,
    primitives: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(garment) = characters
        .get(ready.entity)
        .ok()
        .and_then(|character| library.garment_of(&character.id))
    else {
        return;
    };
    // The character's own copy of each material, so that the same garment
    // can be another colour on someone else.
    let mut copies: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>> = HashMap::new();
    for part in children.get(ready.entity).into_iter().flatten() {
        if parts.get(*part).map(|part| part.kind) != Ok(PartKind::Garment) {
            continue;
        }
        for entity in children.iter_descendants(*part) {
            let Ok((name, material)) = primitives.get(entity) else {
                continue;
            };
            let Some(&[r, g, b]) = garment.colours.get(&name.0) else {
                continue;
            };
            let copy = match copies.get(&material.id()) {
                Some(copy) => copy.clone(),
                None => {
                    let Some(mut base) = materials.get(material.id()).cloned() else {
                        continue;
                    };
                    base.base_color = Color::linear_rgb(r, g, b);
                    let copy = materials.add(base);
                    copies.insert(material.id(), copy.clone());
                    copy
                }
            };
            commands.entity(entity).insert(MeshMaterial3d(copy));
        }
    }
}

/// A character whose garment went on or off, or that was just put together.
type ChangedDress = Or<(Changed<Wearing>, Added<super::model::Assembled>)>;

/// Shows the garment and hides the skin under it, or the other way round.
fn show_worn(
    characters: Query<(Entity, &Character, &Wearing), ChangedDress>,
    library: Res<CharacterLibrary>,
    children: Query<&Children>,
    parts: Query<&CharacterPart>,
    nodes: Query<&MeshNode>,
    mut visibility: Query<&mut Visibility>,
) {
    for (root, character, wearing) in &characters {
        let Some(garment) = library.garment_of(&character.id) else {
            continue;
        };
        let worn = wearing.0;
        for part in children.get(root).into_iter().flatten() {
            let Ok(kind) = parts.get(*part).map(|part| part.kind) else {
                continue;
            };
            if kind == PartKind::Garment {
                if let Ok(mut visibility) = visibility.get_mut(*part) {
                    *visibility = shown(worn);
                }
                continue;
            }
            for entity in children.iter_descendants(*part) {
                let Ok(node) = nodes.get(entity) else {
                    continue;
                };
                let covered = node
                    .part
                    .strip_suffix(COVERED_SUFFIX)
                    .is_some_and(|part| garment.hides.iter().any(|hidden| hidden == part));
                if covered && let Ok(mut visibility) = visibility.get_mut(entity) {
                    *visibility = shown(!worn);
                }
            }
        }
    }
}

fn shown(shown: bool) -> Visibility {
    if shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}
