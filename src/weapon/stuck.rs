/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a stoppage looks like on a carried weapon (handoff W6): the
//! bolt held a part of the way back (`held_bolt`, which `held::carry`
//! puts on the model with what the hands hold), and the fired case of a
//! stovepipe standing in the ejection port (`case`). What is shown comes
//! from the action as it stands (`faults::shown`), so it is there for as
//! long as the stoppage is and gone when it is cleared.

use bevy::prelude::*;

use super::{
    ballistics::{Rules, cases},
    faults::{self, FaultTuning},
    fire::{self, PORT, Triggers},
    held::HeldRifle,
    wear::WearTuning,
};
use crate::inventory::{
    Definitions, Items,
    defs::{DefId, Motion, ammo::Case},
    fitting,
    instance::ItemId,
    model::{Assembly, HeldNode, contacts},
    scene::item_scene,
};

/// How much of a stovepiped case stands out of the port.
const OUT: f32 = 0.65;

/// The nodes of a weapon's bolt where its stoppage holds them, and the
/// part they are of. Nothing for a weapon that is not stopped, or whose
/// stoppage leaves the bolt where the action has it.
pub fn held_bolt(
    items: &Items,
    defs: &Definitions,
    triggers: &Triggers,
    tuning: &FaultTuning,
    weapon: ItemId,
) -> Option<(DefId, Vec<HeldNode>)> {
    triggers.stopped(weapon)?;
    let action = fire::read(items, defs, triggers, weapon)?;
    let share = faults::shown(tuning, &action).bolt?;
    let of = defs.get(items.get(weapon)?.def);
    let bolt = &of.weapon.as_ref()?.action.as_ref()?.bolt;
    let (part, state, _) = fitting::find_state(items, defs, weapon, bolt)?;
    let part = defs.get(items.get(part)?.def);
    let Motion::Slide { nodes, travel, .. } = &part.states().get(usize::from(state))?.motion else {
        return None;
    };
    let rig = defs.rig_of(part)?;
    let held = nodes
        .iter()
        .filter_map(|name| {
            let node = rig.node(name)?;
            Some(HeldNode {
                node,
                translation: Some(rig.nodes[node].rest.translation + Vec3::from(*travel) * share),
                rotation: None,
                scale: None,
            })
        })
        .collect();
    Some((defs.find(&part.id)?, held))
}

/// Whether a hand has drawn a node of the bolt further back than a
/// stoppage holds it: `taken` is where the hand's take has the node,
/// `held` where the stoppage does, `rest` where it is with the bolt
/// forward. The bolt then follows the hand, from where it stood.
pub fn drawn_past(rest: Vec3, held: Vec3, taken: Vec3) -> bool {
    let back = held - rest;
    (taken - rest).dot(back) >= back.length_squared()
}

/// The case that stands in a rifle's port.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StuckCase(Case);

/// Where a stovepiped case stands, in the weapon's space: its length
/// (the scene's, from its origin along -Z) out of the port, most of it
/// outside.
pub fn in_port(port: bevy::math::Affine3A, length_m: f32) -> Transform {
    let out = port.transform_vector3(Vec3::Y).normalize_or(Vec3::X);
    Transform {
        translation: Vec3::from(port.translation) - out * (1.0 - OUT) * length_m,
        rotation: Quat::from_rotation_arc(Vec3::NEG_Z, out),
        scale: Vec3::ONE,
    }
}

/// Stands the case of a stovepipe in the port of each carried rifle
/// that has one, and takes it away when the stoppage is cleared.
fn case(
    mut commands: Commands,
    (items, defs): (Res<Items>, Res<Definitions>),
    (triggers, tuning, rules): (Res<Triggers>, Res<WearTuning>, Res<Rules>),
    rifles: Query<(Entity, &HeldRifle, &Assembly, Option<&Children>)>,
    stuck: Query<&StuckCase>,
) {
    for (rifle, held, assembly, children) in &rifles {
        let wanted = held
            .weapon
            .filter(|(weapon, _)| triggers.stopped(*weapon).is_some())
            .and_then(|(weapon, _)| fire::read(&items, &defs, &triggers, weapon))
            .and_then(|action| faults::shown(&tuning.faults, &action).case)
            .map(|load| {
                defs.get(load)
                    .ammo
                    .as_ref()
                    .map(|ammo| ammo.case)
                    .unwrap_or_default()
            });
        let mut shown = false;
        for child in children.into_iter().flatten() {
            let Ok(case) = stuck.get(*child) else {
                continue;
            };
            if wanted == Some(case.0) && !shown {
                shown = true;
            } else {
                commands.entity(*child).despawn();
            }
        }
        let (Some(case), false) = (wanted, shown) else {
            continue;
        };
        let Some(port) = contacts(&assembly.spec, &defs)
            .into_iter()
            .find(|reach| reach.name == PORT)
        else {
            continue;
        };
        commands.spawn((
            StuckCase(case),
            Name::new("Stovepiped case"),
            item_scene(cases::scene(case), in_port(port.at, rules.cases.length_m)),
            ChildOf(rifle),
        ));
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(Update, case);
}

/// The system reads what the app has.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(case).initialize(world);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The case stands out of the port the way the port faces, with the
    /// end the bolt has caught inside it.
    #[test]
    fn a_stovepiped_case_stands_out_of_the_port() {
        let port = bevy::math::Affine3A::from_rotation_translation(
            Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2),
            Vec3::new(0.02, 0.05, -0.1),
        );
        let placed = in_port(port, 0.045);
        let out = Vec3::X;
        let foot = placed.translation;
        let mouth = placed.transform_point(Vec3::NEG_Z * 0.045);
        assert!(((mouth - foot).normalize() - out).length() < 1e-4);
        let at = Vec3::new(0.02, 0.05, -0.1);
        assert!((foot - at).dot(out) < 0.0 && (mouth - at).dot(out) > 0.0);
        assert!(((mouth - at).dot(out) - OUT * 0.045).abs() < 1e-5);
    }

    /// The bolt is the stoppage's until a hand has it further back.
    #[test]
    fn a_hand_takes_the_bolt_from_where_it_stood() {
        let (rest, travel) = (Vec3::new(0.0, 0.01, 0.1), Vec3::new(0.0, 0.0, 0.08));
        let held = rest + travel * 0.45;
        assert!(!drawn_past(rest, held, rest));
        assert!(!drawn_past(rest, held, rest + travel * 0.3));
        assert!(!drawn_past(rest, held, rest - travel * 0.5));
        assert!(drawn_past(rest, held, held));
        assert!(drawn_past(rest, held, rest + travel));
    }
}
