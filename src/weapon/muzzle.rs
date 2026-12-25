/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The muzzle and the world (handoff W3): a rifle in the hands does not
//! go through walls, doors, trunks or vehicles.
//!
//! A ball the width of the handguard is cast along the bore of each
//! rifle in the hands, from its butt (which is by the shoulder, never
//! in a wall) to the muzzle end of what is fitted (the `muzzle` contact
//! of the deepest part: a suppressor makes it longer). What is in the
//! way of the part ahead of the receiver blocks it by a share
//! ([`MuzzleBlock`]). The rifle is then drawn back by what is blocked,
//! as far as it goes, and tipped up about the receiver for the rest,
//! by as much as takes its muzzle end back out of a wall square to it
//! ([`response`], [`cleared`]); past a share from data the aim is
//! refused.
//!
//! A block that grows is taken at once, so the rifle is never in the
//! wall; one that goes is eased out, so the rifle does not snap up and
//! down in a doorway. The cast is where the rifle would be with
//! nothing in its way, as it was placed last frame.

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::Deserialize;

use super::{
    MuzzleBlocked,
    aim::AimTuning,
    held::{Bearer, HeldRifle, HeldSystems},
};
use crate::{
    character::animation::rifle::RifleLayer,
    inventory::{
        Definitions,
        model::{Assembly, ModelSystems, Spec, contacts},
    },
    physics::GameLayer,
};

/// The contact points the bore is found by (`items/weapons.ron`).
const MUZZLE: &str = "muzzle";
const BUTT: &str = "shoulder";

/// `muzzle` in `weapon_aim.ron`. Metres, seconds, shares.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MuzzleTuning {
    /// The ball that is cast: half the width of the handguard.
    pub radius: f32,
    /// How far a rifle is drawn back at the most.
    pub max_back: f32,
    /// The share of the fore-end that is blocked past which the aim is
    /// refused, and under which it is allowed again.
    pub refuse_aim: f32,
    pub allow_aim: f32,
    /// Seconds a block that has gone takes to ease out.
    pub clear_s: f32,
}

impl MuzzleTuning {
    pub fn check(&self, file: &str) {
        assert!(
            self.radius > 0.0 && self.max_back >= 0.0 && self.clear_s > 0.0,
            "{file}: muzzle: radius and clear_s are above zero"
        );
        assert!(
            0.0 < self.allow_aim && self.allow_aim <= self.refuse_aim && self.refuse_aim <= 1.0,
            "{file}: muzzle: allow_aim is no more than refuse_aim, both shares"
        );
    }
}

/// The bore of a rifle in its own space.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Bore {
    /// The butt end, on the bore's line.
    pub butt: Vec3,
    /// Where the receiver ends and the fore-end begins, on the line:
    /// the rifle tips about it.
    pub pivot: Vec3,
    /// The muzzle end of what is fitted.
    pub muzzle: Vec3,
    /// The butt pad's `shoulder` contact, where the stock meets the
    /// shoulder; none without a stock.
    pub shoulder: Option<Vec3>,
}

impl Bore {
    /// The bore of what is fitted; none without a `muzzle` contact.
    pub fn of(spec: &Spec, defs: &Definitions) -> Option<Self> {
        let all = contacts(spec, defs);
        let at = |name: &str| {
            all.iter()
                .find(|reach| reach.name == name)
                .map(|reach| Vec3::from(reach.at.translation))
        };
        let muzzle = at(MUZZLE)?;
        // Without a stock, or with it folded forward, the line starts
        // at the receiver.
        let shoulder = at(BUTT);
        let behind = shoulder.map_or(0.0, |butt| butt.z.max(0.0));
        Some(Self {
            shoulder,
            butt: Vec3::new(muzzle.x, muzzle.y, behind),
            pivot: Vec3::new(muzzle.x, muzzle.y, 0.0),
            muzzle,
        })
    }

    /// The length ahead of the receiver.
    pub fn fore(&self) -> f32 {
        self.muzzle.distance(self.pivot)
    }
}

/// Where a rifle in the hands would be with nothing in its muzzle's
/// way, in its character's own space, as it was last placed
/// (`held::place`); nothing while it is not in the hands.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldFree(pub Option<Transform>);

/// On a character: how much the muzzle of the rifle in its hands is
/// blocked, and what is done about it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct MuzzleBlock {
    /// The share of the fore-end that something is in the way of, as
    /// last cast.
    pub share: f32,
    /// How far the rifle is drawn back, metres, and tipped up, radians,
    /// as they have eased.
    pub back: f32,
    pub tip: f32,
    /// The aim is refused.
    pub blocked: bool,
}

/// How far a rifle whose fore-end is `fore` metres long is drawn back
/// and tipped up, radians, when `open` metres of the fore-end are free:
/// back by what is blocked, as far as `max_back`, and tipped for the
/// rest by as much as brings its muzzle end back to where the way is
/// open.
pub fn response(fore: f32, open: f32, max_back: f32) -> (f32, f32) {
    let open = open.clamp(0.0, fore);
    let back = (fore - open).min(max_back);
    let tip = if fore > 1e-4 {
        ((open + back) / fore).clamp(0.0, 1.0).acos()
    } else {
        0.0
    };
    (back, tip)
}

/// A rifle that would be at `free`, drawn back along its bore by `back`
/// and tipped up by `tip` about `pivot` (in its own space).
pub fn cleared(free: Transform, pivot: Vec3, back: f32, tip: f32) -> Transform {
    if back <= 0.0 && tip <= 0.0 {
        return free;
    }
    // About its own X, a turn above zero lifts the muzzle (-Z).
    let turn = Quat::from_rotation_x(tip);
    let own = Transform {
        translation: pivot - turn * pivot + Vec3::Z * back,
        rotation: turn,
        scale: Vec3::ONE,
    };
    free * own
}

type Refitted<'a> = (Entity, &'a Assembly, Option<&'a Bore>);

/// Finds each held rifle's bore when it is given and whenever what is
/// fitted to it changes.
fn find_bores(
    mut commands: Commands,
    defs: Res<Definitions>,
    rifles: Query<Refitted, (With<HeldRifle>, Changed<Assembly>)>,
) {
    for (rifle, assembly, bore) in &rifles {
        match Bore::of(&assembly.spec, &defs) {
            Some(next) if bore != Some(&next) => {
                commands.entity(rifle).insert(next);
            }
            None if bore.is_some() => {
                commands.entity(rifle).remove::<Bore>();
            }
            _ => {}
        }
    }
}

type Cast<'a> = (
    Entity,
    &'a GlobalTransform,
    Option<&'a Bearer>,
    Option<&'a mut MuzzleBlock>,
);

/// Casts along the bore of every rifle in the hands and works out what
/// is done about what is in the way.
fn cast(
    mut commands: Commands,
    (time, tuning): (Res<Time>, Res<AimTuning>),
    spatial: SpatialQuery,
    rifles: Query<(&HeldRifle, &HeldFree, &Bore)>,
    mut holders: Query<Cast, With<RifleLayer>>,
    parents: Query<&ChildOf>,
    mut told: MessageWriter<MuzzleBlocked>,
) {
    let tuning = &tuning.muzzle;
    let ball = Collider::sphere(tuning.radius);
    for (holder, placed, bearer, block) in &mut holders {
        let rifle = rifles
            .iter()
            .find(|(held, free, _)| held.holder == holder && held.up >= 1.0 && free.0.is_some());
        let found = rifle.and_then(|(held, free, bore)| {
            let free = placed.affine() * free.0?.compute_affine();
            let (from, to) = (
                free.transform_point3(bore.butt),
                free.transform_point3(bore.muzzle),
            );
            let along = Dir3::new(to - from).ok()?;
            // Not the holder's own body, nor what it stands in.
            let own: Vec<Entity> = std::iter::once(holder)
                .chain(parents.iter_ancestors(holder))
                .collect();
            let filter = SpatialQueryFilter::from_mask(GameLayer::player_query_mask())
                .with_excluded_entities(own);
            let length = from.distance(to);
            let hit = spatial.cast_shape(
                &ball,
                from,
                Quat::IDENTITY,
                along,
                &ShapeCastConfig::from_max_distance(length),
                &filter,
            );
            // The ball's middle stops its radius short of what it hits.
            let reached = hit.map_or(length, |hit| (hit.distance + tuning.radius).min(length));
            let fore = bore.fore();
            let open = (fore - (length - reached)).clamp(0.0, fore);
            Some((held.weapon, fore, open))
        });
        let (weapon, fore, open) = found.unwrap_or((None, 0.0, 0.0));
        let share = if fore > 0.0 { 1.0 - open / fore } else { 0.0 };
        let (back, tip) = response(fore, open, tuning.max_back);
        let was = block.as_deref().copied().unwrap_or_default();
        // More in the way is taken at once; less is eased out.
        let follow = 1.0 - (-time.delta_secs() / tuning.clear_s).exp();
        let eased = |was: f32, wanted: f32| {
            if wanted >= was {
                wanted
            } else {
                let next = was + (wanted - was) * follow;
                if next < 1e-4 { 0.0 } else { next }
            }
        };
        let blocked = if was.blocked {
            share >= tuning.allow_aim
        } else {
            share > tuning.refuse_aim
        };
        let next = MuzzleBlock {
            share,
            back: eased(was.back, back),
            tip: eased(was.tip, tip),
            blocked,
        };
        if blocked
            && !was.blocked
            && let (Some(bearer), Some((weapon, _))) = (bearer, weapon)
        {
            told.write(MuzzleBlocked {
                holder: bearer.holder,
                weapon,
            });
        }
        match block {
            Some(mut block) => {
                if *block != next {
                    *block = next;
                }
            }
            None if next != MuzzleBlock::default() => {
                commands.entity(holder).insert(next);
            }
            None => {}
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        (find_bores.after(ModelSystems), cast.after(HeldSystems)),
    );
}

/// As `held::check_systems`.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(find_bores).initialize(world);
    IntoSystem::into_system(cast).initialize(world);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With nothing in the way nothing is done; with something, the
    /// rifle comes back first and tips for the rest, in proportion, and
    /// its muzzle end is then no further forward than the way is open.
    #[test]
    fn a_blocked_rifle_is_drawn_back_and_tipped() {
        let tuning = AimTuning::from_repository().muzzle;
        let bore = Bore {
            butt: Vec3::new(0.001, 0.086, 0.342),
            pivot: Vec3::new(0.001, 0.086, 0.0),
            muzzle: Vec3::new(0.001, 0.086, -0.504),
            shoulder: None,
        };
        let fore = bore.fore();
        assert_eq!(response(fore, fore, tuning.max_back), (0.0, 0.0));
        let free = Transform::from_xyz(0.2, 1.3, 0.1).with_rotation(Quat::from_rotation_y(0.4));
        assert_eq!(cleared(free, bore.pivot, 0.0, 0.0), free);
        let ahead = free.rotation * Vec3::NEG_Z;
        let mut last = (0.0, 0.0);
        for step in 0..=50 {
            let open = fore * (1.0 - step as f32 / 50.0);
            let (back, tip) = response(fore, open, tuning.max_back);
            // More in the way never does less.
            assert!(back >= last.0 && tip >= last.1 - 1e-6);
            assert!(back <= tuning.max_back + 1e-6);
            // Drawn back before it is tipped.
            if fore - open <= tuning.max_back {
                assert!(tip < 1e-3, "{open}: {tip}");
            }
            last = (back, tip);
            // The wall is square to the bore, `open` ahead of the
            // receiver: the muzzle end is not past it.
            let now = cleared(free, bore.pivot, back, tip);
            let wall = free.transform_point(bore.pivot).dot(ahead) + open;
            let muzzle = now.transform_point(bore.muzzle);
            assert!(muzzle.dot(ahead) <= wall + 1e-4, "{open}");
            // And it went up, not down or aside.
            let moved = muzzle - free.transform_point(bore.muzzle);
            assert!(moved.y >= -1e-5 && moved.dot(free.rotation * Vec3::X).abs() < 1e-4);
        }
        // All of it blocked: the rifle stands on end.
        assert!((last.1.to_degrees() - (tuning.max_back / fore).acos().to_degrees()).abs() < 0.01);
    }
}
