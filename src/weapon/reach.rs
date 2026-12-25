/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rifle comes to the hand (handoff W3a). The left hand goes to a
//! part of the rifle to work it (`grip::LeftReach`: a sight, the stock;
//! later the magazine and the charging handle). Where the part is
//! further than the arm is long, the rifle is drawn back along its own
//! axis by what is needed, and for the rest tipped about the receiver so
//! that the part swings toward the shoulder, each as far as a limit from
//! data (`reach` in `weapon_aim.ron`); it goes with the hand, and comes
//! back with it.
//!
//! What is needed is found from the rifle as it would be with no hand
//! reaching ([`bring`]), so it is the same all through a reach, and is
//! laid on by the share the hand has gone ([`brought`]). It is kept on
//! the rifle for whoever asked for the reach ([`ToHand`]): the player
//! lowers a weapon from the eye before a reach that moves it
//! (`player::weapon`).

use bevy::prelude::*;
use serde::Deserialize;

/// `reach` in `weapon_aim.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReachTuning {
    /// How far a rifle is drawn back to a reaching hand at the most,
    /// metres.
    pub max_back: f32,
    /// How far it is tipped toward the hand at the most, degrees.
    pub max_tip: f32,
    /// The share of the arm's length a wrist is brought within: short of
    /// straight.
    pub arm: f32,
}

impl ReachTuning {
    pub fn check(&self, file: &str) {
        assert!(
            self.max_back >= 0.0 && (0.0..=45.0).contains(&self.max_tip),
            "{file}: reach: max_back is a distance, max_tip degrees up to 45"
        );
        assert!(
            (0.5..=1.0).contains(&self.arm),
            "{file}: reach: arm is a share of the arm's length, 0.5 to 1"
        );
    }
}

/// How a rifle is moved to bring a part of it to a hand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bring {
    /// Drawn back along its own axis, metres.
    pub back: f32,
    /// Tipped by this much, radians, about `axis`, in the space the
    /// rifle is placed in.
    pub tip: f32,
    pub axis: Vec3,
    /// How far the part is still past the arm's reach, metres.
    pub short: f32,
}

impl Bring {
    /// The rifle is moved at all.
    pub fn moves(&self) -> bool {
        self.back > 0.0 || self.tip > 0.0
    }
}

/// On a rifle in the hands: what a reach of the left hand asks of it,
/// as last placed (`held::place`); nothing while no hand reaches.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ToHand(pub Option<Bring>);

/// A rifle at `rifle`, drawn back and tipped about `pivot` (a point of
/// it, in its own space) by `share` of `bring`.
pub fn brought(rifle: Transform, pivot: Vec3, bring: &Bring, share: f32) -> Transform {
    let share = share.clamp(0.0, 1.0);
    if share <= 0.0 || !bring.moves() {
        return rifle;
    }
    let back = rifle.rotation * Vec3::Z * bring.back * share;
    let turn = match bring.axis.try_normalize() {
        Some(axis) => Quat::from_axis_angle(axis, bring.tip * share),
        None => Quat::IDENTITY,
    };
    let about = rifle.transform_point(pivot) + back;
    Transform {
        translation: about + turn * (rifle.translation + back - about),
        rotation: (turn * rifle.rotation).normalize(),
        scale: Vec3::ONE,
    }
}

/// What brings the point `wrist` of a rifle at `rifle` (the wrist of a
/// hand on the part, in the rifle's own space) within `arm` metres of
/// `shoulder`: nothing where it is in reach already, or else the least
/// draw back that does it, and the least tip on top of the most draw
/// back, each within its limit.
pub fn bring(
    rifle: Transform,
    wrist: Vec3,
    pivot: Vec3,
    shoulder: Vec3,
    arm: f32,
    tuning: &ReachTuning,
) -> Bring {
    let from = rifle.transform_point(wrist) - shoulder;
    let far = from.length();
    if far <= arm {
        return Bring::default();
    }
    // Back along the rifle's own +Z: the nearest the point comes is
    // where it is abreast of the shoulder.
    let axis = rifle.rotation * Vec3::Z;
    let along = from.dot(axis);
    let nearest = (-along).clamp(0.0, tuning.max_back);
    let aside = (from.length_squared() - along * along).max(0.0);
    let reach = arm * arm - aside;
    let back = if reach >= 0.0 && -along - reach.sqrt() <= nearest {
        // The first place on the way back that is within the arm.
        (-along - reach.sqrt()).max(0.0)
    } else {
        nearest
    };
    let mut out = Bring { back, ..default() };
    let drawn = brought(rifle, pivot, &out, 1.0);
    let off = |rifle: Transform| (rifle.transform_point(wrist) - shoulder).length() - arm;
    out.short = off(drawn).max(0.0);
    if out.short <= 1e-5 {
        out.short = 0.0;
        return out;
    }
    // Tipped about the receiver, the way that swings the point toward
    // the shoulder.
    let about = drawn.transform_point(pivot);
    let point = drawn.transform_point(wrist);
    let Some(axis) = (point - about).cross(shoulder - point).try_normalize() else {
        return out;
    };
    out.axis = axis;
    let most = tuning.max_tip.to_radians();
    let tipped = |tip: f32| off(brought(rifle, pivot, &Bring { tip, ..out }, 1.0));
    if tipped(most) > 0.0 {
        out.tip = most;
        out.short = tipped(most);
        return out;
    }
    let (mut low, mut high) = (0.0, most);
    for _ in 0..16 {
        let middle = (low + high) * 0.5;
        if tipped(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    out.tip = high;
    out.short = 0.0;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUNING: ReachTuning = ReachTuning {
        max_back: 0.14,
        max_tip: 12.0,
        arm: 1.0,
    };

    /// A part in reach leaves the rifle alone; one a little out of reach
    /// draws it back by just what is needed; one further out tips it as
    /// well, by no more than the limits, and what is left is told. It
    /// goes there and back with the share, with no jump.
    #[test]
    fn a_rifle_comes_to_a_hand_as_far_as_its_limits() {
        // A rifle held level in front of the chest, pointing along -Z;
        // the left shoulder up and behind.
        let rifle = Transform::from_xyz(0.1, 1.3, -0.3);
        let shoulder = Vec3::new(-0.2, 1.45, 0.0);
        let far = |rifle: Transform, wrist: Vec3| rifle.transform_point(wrist).distance(shoulder);
        let near = Vec3::new(0.0, 0.05, -0.1);
        assert!(far(rifle, near) < 0.6);
        assert_eq!(
            bring(rifle, near, Vec3::ZERO, shoulder, 0.6, &TUNING),
            Bring::default()
        );

        // 5 cm past the arm along the barrel.
        let front = Vec3::new(0.0, 0.08, -0.33);
        let arm = far(rifle, front) - 0.04;
        let needs = bring(rifle, front, Vec3::ZERO, shoulder, arm, &TUNING);
        assert!(needs.back > 0.04 && needs.back < 0.07, "{needs:?}");
        assert_eq!((needs.tip, needs.short), (0.0, 0.0));
        let there = brought(rifle, Vec3::ZERO, &needs, 1.0);
        assert!((far(there, front) - arm).abs() < 1e-4);
        assert!(there.rotation.angle_between(rifle.rotation) < 1e-6);

        // Further: all the way back, and tipped for the rest.
        let arm = far(rifle, front) - 0.15;
        let needs = bring(rifle, front, Vec3::ZERO, shoulder, arm, &TUNING);
        assert_eq!(needs.back, TUNING.max_back);
        assert!(
            needs.tip > 0.0 && needs.tip < TUNING.max_tip.to_radians(),
            "{needs:?}"
        );
        assert_eq!(needs.short, 0.0);
        let there = brought(rifle, Vec3::ZERO, &needs, 1.0);
        assert!((far(there, front) - arm).abs() < 1e-3);

        // Out of all reach: both limits, and the rest is told.
        let needs = bring(rifle, front, Vec3::ZERO, shoulder, 0.2, &TUNING);
        assert_eq!(needs.back, TUNING.max_back);
        assert!((needs.tip - TUNING.max_tip.to_radians()).abs() < 1e-6);
        let there = brought(rifle, Vec3::ZERO, &needs, 1.0);
        assert!((far(there, front) - 0.2 - needs.short).abs() < 1e-4);
        assert!(needs.short > 0.05);

        // There and back by the share.
        let mut last = rifle;
        for step in 0..=50 {
            let now = brought(rifle, Vec3::ZERO, &needs, step as f32 / 50.0);
            assert!(now.translation.distance(last.translation) < 0.01);
            assert!(now.rotation.angle_between(last.rotation) < 0.01);
            last = now;
        }
        assert_eq!(brought(rifle, Vec3::ZERO, &needs, 0.0), rifle);

        // A part behind the shoulder's line is not chased backwards.
        let behind = Vec3::new(0.0, 0.0, 0.6);
        let needs = bring(rifle, behind, Vec3::ZERO, shoulder, 0.2, &TUNING);
        assert_eq!(needs.back, 0.0);
    }
}
