/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The pack on the player's back: the worn scene of whatever pack the
//! inventory says is worn, the one fitted to the player's body, hung on
//! the body's pack mount (`character::wearables`).
//!
//! The first-person camera does not draw it: it sits behind the eyes, and
//! would only ever show as a slab at the edge of the view when the spine
//! bends. The lights and the free-fly camera do, so the shadow and the
//! body seen from outside carry it (`render::layers`).

use bevy::{camera::visibility::RenderLayers, prelude::*};

use super::PlayerBody;
use crate::{
    character::{
        model::{Character, CharacterLibrary},
        wearables::PackMount,
    },
    inventory::{Definitions, Items, instance::Holder, scene::item_scene},
    player::Player,
    render::OWN_HEAD_LAYER,
};

/// The pack shown on the back, by its scene.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct WornPack(pub String);

/// Hangs the worn pack on the body, takes it off, or changes it.
pub(super) fn wear_pack(
    mut commands: Commands,
    items: Res<Items>,
    defs: Res<Definitions>,
    player: Single<&Holder, With<Player>>,
    library: Res<CharacterLibrary>,
    body: Query<(&PackMount, &Character), With<PlayerBody>>,
    shown: Query<(Entity, &WornPack, &ChildOf)>,
) {
    let body = body.iter().next();
    let mount = body.map(|(mount, _)| mount.0);
    // The scene fitted to this body.
    let fit = body.and_then(|(_, character)| library.body_of(&character.id));
    let wanted = items.worn(**player).and_then(|pack| {
        let models = defs.get(pack.def).models(pack.finish, pack.pose);
        models.worn.get(fit?)
    });
    let mut hangs = false;
    for (entity, pack, parent) in &shown {
        if Some(&pack.0) == wanted && Some(parent.parent()) == mount {
            hangs = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if let (false, Some(scene), Some(mount)) = (hangs, wanted, mount) {
        commands.spawn((
            Name::new("Worn pack"),
            WornPack(scene.clone()),
            item_scene(scene, Transform::IDENTITY),
            ChildOf(mount),
        ));
    }
}

/// Takes the pack out of the first-person camera's sight as its meshes
/// arrive.
pub(super) fn hide_own_pack(
    mut commands: Commands,
    packs: Query<Entity, With<WornPack>>,
    children: Query<&Children>,
    meshes: Query<(), (With<Mesh3d>, Without<RenderLayers>)>,
) {
    for pack in &packs {
        for entity in children.iter_descendants(pack) {
            if meshes.contains(entity) {
                commands
                    .entity(entity)
                    .insert(RenderLayers::layer(OWN_HEAD_LAYER));
            }
        }
    }
}
