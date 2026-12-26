/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a hot weapon looks like (handoff W6): smoke rising off the
//! handguard and off the suppressor, a shot's own smoke thicker and
//! longer in the air, and the barrel and the suppressor glowing dull
//! red when they are hot enough.
//!
//! The smoke is wisps in the dust pool of [`super`], so there is never
//! more of it than the pool holds. The glow is the parts' own materials
//! with a colour they give off: each glowing mesh has a copy of its
//! material while it glows and its own back when it has cooled.
//!
//! Only a weapon somebody carries shows any of it (`held::HeldRifle`):
//! one lying on the ground is as hot and shows nothing.

use std::collections::HashMap;

use bevy::prelude::*;

use super::{Effects, EffectsTuning, Wisp, muzzle::wisp, rgb};
use crate::{
    inventory::{Definitions, instance::ItemId, model::PartModel},
    weapon::{
        Corrections,
        held::HeldRifle,
        wear::{HotTuning, Kept, Role, WearTuning},
    },
};

/// How far to either side of a handguard's middle its smoke rises,
/// metres along the bore.
const ALONG: f32 = 0.09;

/// A shot's own wisp from a barrel that smokes `hot` of its most: how
/// many times as thick, and the wisp with its longer life.
pub fn hotter(hot: &HotTuning, of: &Wisp, smokes: f32) -> (f32, Wisp) {
    let more = |most: f32| 1.0 + (most - 1.0) * smokes.clamp(0.0, 1.0);
    let life = more(hot.muzzle_life);
    (
        more(hot.muzzle_thick),
        Wisp {
            life_s: (of.life_s.0 * life, of.life_s.1 * life),
            ..*of
        },
    )
}

/// How many wisps a body that smokes `smokes` of its most gives off in
/// `seconds`, with what it still owed from before; what is left over is
/// owed to the next.
pub fn wisps(hot: &HotTuning, smokes: f32, seconds: f32, owed: &mut f32) -> u32 {
    if smokes <= 0.0 {
        *owed = 0.0;
        return 0;
    }
    *owed += hot.wisps_per_s * smokes * seconds;
    let now = owed.floor();
    *owed -= now;
    now as u32
}

/// Lets smoke rise off the hot handguards and suppressors of the
/// weapons that are carried.
pub(super) fn smoke(
    time: Res<Time>,
    (tuning, wear, corrections): (Res<EffectsTuning>, Res<WearTuning>, Res<Corrections>),
    (kept, defs): (Res<Kept>, Res<Definitions>),
    mut effects: ResMut<Effects>,
    rifles: Query<(&HeldRifle, &GlobalTransform, Option<&Children>)>,
    models: Query<(&PartModel, &GlobalTransform)>,
    mut owed: Local<HashMap<(ItemId, bool), f32>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || !corrections.smoke {
        return;
    }
    let mut smoking = false;
    for (held, placed, children) in &rifles {
        let Some(worn) = held.weapon.and_then(|(weapon, _)| kept.get(weapon)) else {
            continue;
        };
        let Some((weapon, _)) = held.weapon else {
            continue;
        };
        // Off the handguard by the barrel inside it, off the muzzle's
        // body by its own heat.
        let barrel = wear.heat.smoke(worn.heat.barrel);
        let device = worn
            .heat
            .device
            .map_or(0.0, |device| wear.heat.smoke(device));
        if barrel <= 0.0 && device <= 0.0 {
            continue;
        }
        smoking = true;
        let part = |roles: &[Role]| {
            roles.iter().find_map(|role| {
                children
                    .into_iter()
                    .flatten()
                    .filter_map(|child| models.get(*child).ok())
                    .find(|(model, _)| wear.role(&defs, model.def()) == Some(*role))
                    .map(|(_, at)| at.translation())
            })
        };
        let along = placed.forward().as_vec3();
        let up = placed.up().as_vec3();
        let bodies = [
            (false, barrel, part(&[Role::Handguard, Role::Barrel]), ALONG),
            (true, device, part(&[Role::Suppressor, Role::Muzzle]), 0.02),
        ];
        for (muzzle, smokes, at, spread) in bodies {
            let Some(at) = at else {
                continue;
            };
            let owed = owed.entry((weapon, muzzle)).or_default();
            let effects = &mut *effects;
            for _ in 0..wisps(&wear.hot, smokes, dt, owed) {
                let from = at + along * effects.dice.between((-spread, spread)) + up * 0.025;
                wisp(
                    &tuning.smoke,
                    &wear.hot.wisp,
                    (from, Vec3::Y),
                    0.5 + 0.5 * smokes,
                    &mut effects.dice,
                    &mut effects.dust,
                );
            }
        }
    }
    if !smoking && !owed.is_empty() {
        owed.clear();
    }
}

/// On the model of a part that glows: how much, and each of its meshes
/// with the material it had and the copy that glows.
#[derive(Component, Debug)]
pub struct Glowing {
    level: f32,
    swapped: Vec<(Entity, Handle<StandardMaterial>, Handle<StandardMaterial>)>,
}

/// What a body that glows `level` of its most gives off.
pub fn glow_of(hot: &HotTuning, level: f32) -> LinearRgba {
    let colour = rgb(hot.glow) * hot.glow_most * level.clamp(0.0, 1.0);
    LinearRgba::rgb(colour.x, colour.y, colour.z)
}

/// Makes the barrels and suppressors of carried weapons glow as hot as
/// they are, and stop when they have cooled.
pub(super) fn glow(
    mut commands: Commands,
    (wear, kept, defs): (Res<WearTuning>, Res<Kept>, Res<Definitions>),
    mut materials: ResMut<Assets<StandardMaterial>>,
    rifles: Query<(&HeldRifle, Option<&Children>)>,
    mut models: Query<(&PartModel, Option<&mut Glowing>)>,
    children: Query<&Children>,
    mut meshes: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for (held, parts) in &rifles {
        let heat = held
            .weapon
            .and_then(|(weapon, _)| kept.get(weapon))
            .map(|worn| worn.heat);
        let barrel = heat.map_or(0.0, |heat| wear.heat.glow(heat.barrel));
        let device = heat
            .and_then(|heat| heat.device)
            .map_or(0.0, |device| wear.heat.glow(device));
        for part in parts.into_iter().flatten() {
            let Ok((model, glowing)) = models.get_mut(*part) else {
                continue;
            };
            let level = match wear.role(&defs, model.def()) {
                Some(Role::Barrel) => barrel,
                Some(Role::Suppressor | Role::Muzzle) => device,
                _ => 0.0,
            };
            match glowing {
                None if level > 0.0 => {
                    let mut swapped = Vec::new();
                    for mesh in children.iter_descendants(*part) {
                        let Ok(mut material) = meshes.get_mut(mesh) else {
                            continue;
                        };
                        let Some(source) = materials.get(&material.0).cloned() else {
                            continue;
                        };
                        let lit = materials.add(StandardMaterial {
                            emissive: glow_of(&wear.hot, level),
                            ..source
                        });
                        let own = std::mem::replace(&mut material.0, lit.clone());
                        swapped.push((mesh, own, lit));
                    }
                    // A scene that is not there yet is tried again.
                    if !swapped.is_empty() {
                        commands.entity(*part).insert(Glowing { level, swapped });
                    }
                }
                Some(mut glowing) if level > 0.0 => {
                    if (glowing.level - level).abs() > 0.02 {
                        glowing.level = level;
                        for (_, _, lit) in &glowing.swapped {
                            if let Some(mut material) = materials.get_mut(lit) {
                                material.emissive = glow_of(&wear.hot, level);
                            }
                        }
                    }
                }
                Some(glowing) => {
                    for (mesh, own, _) in &glowing.swapped {
                        if let Ok(mut material) = meshes.get_mut(*mesh) {
                            material.0 = own.clone();
                        }
                    }
                    commands.entity(*part).remove::<Glowing>();
                }
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body gives off wisps by how hot it is, the same number in a
    /// second however the second is cut, and none when it is not hot.
    #[test]
    fn hot_bodies_smoke_by_their_heat() {
        let hot = WearTuning::from_repository().hot;
        for hertz in [30.0_f32, 60.0, 144.0] {
            let mut owed = 0.0;
            let made: u32 = (0..(hertz as u32 * 10))
                .map(|_| wisps(&hot, 1.0, 1.0 / hertz, &mut owed))
                .sum();
            let most = (hot.wisps_per_s * 10.0).round() as u32;
            assert!(made.abs_diff(most) <= 1, "{hertz}: {made}");
            let mut owed = 0.0;
            let half: u32 = (0..(hertz as u32 * 10))
                .map(|_| wisps(&hot, 0.5, 1.0 / hertz, &mut owed))
                .sum();
            assert!(half.abs_diff(most / 2) <= 1, "{hertz}: {half}");
        }
        let mut owed = 0.7;
        assert_eq!(wisps(&hot, 0.0, 1.0, &mut owed), 0);
        assert_eq!(owed, 0.0);
        // Both bodies of one weapon at their smokiest stay far inside
        // the dust pool.
        let live = 2.0 * hot.wisps_per_s * hot.wisp.life_s.1;
        assert!(live < 64.0, "{live}");
    }

    /// A shot's own smoke from a hot barrel is thicker and lasts
    /// longer; from a cold one it is as W5 has it.
    #[test]
    fn a_hot_barrel_smokes_more_at_the_muzzle() {
        let hot = WearTuning::from_repository().hot;
        let of = EffectsTuning::from_repository().smoke.muzzle;
        assert_eq!(hotter(&hot, &of, 0.0), (1.0, of));
        let (thick, wisp) = hotter(&hot, &of, 1.0);
        assert_eq!(thick, hot.muzzle_thick);
        assert!(thick > 1.0 && wisp.life_s.1 > of.life_s.1);
        assert_eq!(wisp.size_m, of.size_m);
        let (half, _) = hotter(&hot, &of, 0.5);
        assert!(half > 1.0 && half < thick);
    }

    /// The glow is dull red, and none below its temperature.
    #[test]
    fn the_glow_is_dull_red() {
        let tuning = WearTuning::from_repository();
        assert_eq!(glow_of(&tuning.hot, 0.0), LinearRgba::rgb(0.0, 0.0, 0.0));
        let full = glow_of(&tuning.hot, tuning.heat.glow(700.0));
        assert!(full.red > 1.0 && full.green < full.red * 0.2 && full.blue < full.green);
        let dim = glow_of(&tuning.hot, tuning.heat.glow(600.0));
        assert!(dim.red > 0.0 && dim.red < full.red);
    }
}
