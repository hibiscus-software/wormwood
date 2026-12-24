/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a character wears: the garments its entry in `characters.ron`
//! names, each on or off ([`Wearing`]), and a place on its back for a
//! pack ([`PackMount`]).
//!
//! The pack mount is an entity on `socket_back`, at the socket itself.
//! The worn scenes of packs are made for it: each is fitted to one body,
//! bag, straps and all, and hangs there untouched. Which scene that is,
//! is for whoever owns the character to say.
//!
//! A garment lists the nodes of the body it hides (`hides`). The
//! converters have cut each body part it covers in two: the skin that
//! still shows, and the skin under the cloth, in nodes of its own
//! (`Torso_under`; `Torso_under_top`, `Legs_under_legs_feet` where
//! several garments each cover some). While a garment is on, the skin it
//! covers is not drawn (it would poke through the cloth and costs
//! triangles nobody sees); taken off, the whole body is there.

use std::collections::{BTreeSet, HashMap};

use bevy::{gltf::GltfMaterialName, prelude::*};

use super::{
    model::{
        AssembleSystems, Character, CharacterChosen, CharacterLibrary, CharacterPart,
        CharacterReady, MeshNode, PartKind,
    },
    skeleton::{Bone, CharacterSkeleton, Socket},
};

/// The garments the character has on, by their keys in `characters.ron`.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct Wearing(pub BTreeSet<String>);

impl Wearing {
    /// Everything a character's entry gives it.
    pub fn all(library: &CharacterLibrary, id: &str) -> Self {
        Self(
            library
                .garments_of(id)
                .into_iter()
                .map(|(key, _)| key.to_owned())
                .collect(),
        )
    }
}

/// On a character, takes its hair off: the other hair style there is.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Bald;

/// Where a pack hangs on the character: make it the parent of the pack.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackMount(pub Entity);

/// Marks the entity a [`PackMount`] points at.
#[derive(Component, Clone, Copy, Debug)]
struct PackMountPoint;

pub(super) fn build(app: &mut App) {
    app.add_observer(dress)
        .add_observer(colour_garment)
        .add_systems(
            Update,
            (show_worn, show_hair, mount_pack).after(AssembleSystems),
        );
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

/// A character starts out wearing what its entry gives it, and so does
/// one that becomes another; one that was bare stays bare.
fn dress(
    chosen: On<CharacterChosen>,
    mut commands: Commands,
    characters: Query<(&Character, Option<&Wearing>)>,
    library: Res<CharacterLibrary>,
) {
    let Ok((character, wearing)) = characters.get(chosen.entity) else {
        return;
    };
    let all = Wearing::all(&library, &character.id);
    match wearing {
        Some(wearing) if wearing.0.is_empty() || *wearing == all => {}
        _ => {
            commands.entity(chosen.entity).insert(all);
        }
    }
}

/// Gives each garment the colours `characters.ron` lists for its materials.
#[allow(clippy::too_many_arguments)]
fn colour_garment(
    ready: On<CharacterReady>,
    mut commands: Commands,
    characters: Query<(), With<Character>>,
    library: Res<CharacterLibrary>,
    children: Query<&Children>,
    parts: Query<&CharacterPart>,
    primitives: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !characters.contains(ready.entity) {
        return;
    }
    // The character's own copy of each material, so that the same garment
    // can be another colour on someone else.
    let mut copies: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>> = HashMap::new();
    for part in children.get(ready.entity).into_iter().flatten() {
        let Some(garment) = parts
            .get(*part)
            .ok()
            .and_then(|part| library.garments.get(part.garment.as_ref()?))
        else {
            continue;
        };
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

/// A character a garment of which went on or off, or that was just put
/// together.
type ChangedDress = Or<(Changed<Wearing>, Added<super::model::Assembled>)>;

/// Shows the garments that are on and hides the skin under them, and the
/// other way round for those that are off.
fn show_worn(
    characters: Query<(Entity, &Character, &Wearing), ChangedDress>,
    library: Res<CharacterLibrary>,
    children: Query<&Children>,
    parts: Query<&CharacterPart>,
    nodes: Query<&MeshNode>,
    mut visibility: Query<&mut Visibility>,
) {
    for (root, character, wearing) in &characters {
        // What any of its garments can hide, and what those on do hide.
        let hideable: BTreeSet<&str> = library.hidden_by(&character.id, |_| true).collect();
        if hideable.is_empty() {
            continue;
        }
        let hidden: BTreeSet<&str> = library
            .hidden_by(&character.id, |key| wearing.0.contains(key))
            .collect();
        for part in children.get(root).into_iter().flatten() {
            let Ok(found) = parts.get(*part) else {
                continue;
            };
            if found.kind == PartKind::Garment {
                let worn = found
                    .garment
                    .as_ref()
                    .is_some_and(|key| wearing.0.contains(key));
                if let Ok(mut visibility) = visibility.get_mut(*part) {
                    *visibility = shown(worn);
                }
                continue;
            }
            for entity in children.iter_descendants(*part) {
                let Ok(node) = nodes.get(entity) else {
                    continue;
                };
                if hideable.contains(node.part.as_str())
                    && let Ok(mut visibility) = visibility.get_mut(entity)
                {
                    *visibility = shown(!hidden.contains(node.part.as_str()));
                }
            }
        }
    }
}

/// Draws the hair of every character but the bald.
fn show_hair(
    characters: Query<(&Children, Has<Bald>), With<Character>>,
    mut parts: Query<(&CharacterPart, &mut Visibility)>,
) {
    for (children, bald) in &characters {
        for &part in children {
            if let Ok((found, mut visibility)) = parts.get_mut(part)
                && found.kind == PartKind::Hair
                && *visibility != shown(!bald)
            {
                *visibility = shown(!bald);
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
