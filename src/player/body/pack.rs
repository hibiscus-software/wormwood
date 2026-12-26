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
    inventory::{
        Definitions, Items,
        instance::{Holder, ItemId, WeaponSlot},
        scene::item_scene,
    },
    player::Player,
    render::OWN_HEAD_LAYER,
    weapon::held::HeldRifle,
};

/// Whether a weapon the player's body carries is out of the
/// first-person camera's sight: the one on the back, while it is all
/// the way there. A stock or a muzzle over the shoulder is otherwise in
/// the corner of a level view.
pub fn weapon_out_of_sight(weapon: Option<(ItemId, WeaponSlot)>, up: f32) -> bool {
    weapon.is_some_and(|(_, slot)| slot == WeaponSlot::Back) && up <= 0.0
}

/// Takes the weapon on the player's back out of the first-person
/// camera's sight, and gives it back as it comes to the hands (handoff
/// 12c). As the pack, it moves to the layer the lights still draw, so
/// the shadow keeps it.
pub(super) fn hide_weapon_on_back(
    mut commands: Commands,
    body: Query<Entity, With<PlayerBody>>,
    rifles: Query<(Entity, &HeldRifle)>,
    children: Query<&Children>,
    meshes: Query<Option<&RenderLayers>, With<Mesh3d>>,
) {
    let Some(body) = body.iter().next() else {
        return;
    };
    for (rifle, held) in rifles.iter().filter(|(_, held)| held.holder == body) {
        let hidden = weapon_out_of_sight(held.weapon, held.up);
        for entity in children.iter_descendants(rifle) {
            let Ok(now) = meshes.get(entity) else {
                continue;
            };
            let is_hidden = now.is_some_and(|layers| !layers.intersects(&RenderLayers::layer(0)));
            if hidden && !is_hidden {
                commands
                    .entity(entity)
                    .insert(RenderLayers::layer(OWN_HEAD_LAYER));
            } else if !hidden && is_hidden {
                commands.entity(entity).remove::<RenderLayers>();
            }
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// Handoff 12c, step 8. The weapon on the back is out of the view
    /// out of the body while it is there; on its way to the hands, in
    /// them, and on the sling it is drawn.
    #[test]
    fn the_weapon_on_the_back_is_not_in_the_view() {
        let weapon = ItemId(3);
        assert!(weapon_out_of_sight(Some((weapon, WeaponSlot::Back)), 0.0));
        assert!(!weapon_out_of_sight(Some((weapon, WeaponSlot::Back)), 0.01));
        assert!(!weapon_out_of_sight(Some((weapon, WeaponSlot::Back)), 1.0));
        assert!(!weapon_out_of_sight(Some((weapon, WeaponSlot::Sling)), 0.0));
        // The rifle of the takes is nobody's.
        assert!(!weapon_out_of_sight(None, 0.0));
    }
}
