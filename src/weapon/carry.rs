/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How a weapon is carried when it is not in the hands, and how it comes
//! up and goes back (`assets/data/weapon_carry.ron`).
//!
//! A carried weapon is put against the torso's own frame ([`Torso`]),
//! which is found from the body's landmarks as they are posed, so it
//! goes where the chest goes. Between a slot and the hands it follows a
//! solved path ([`on_the_way`]): eased from one place to the other and
//! swung out in front to clear the chest. That path stands in for clips
//! of the move, which there are none of yet.

use std::collections::HashMap;

use bevy::{math::Affine3A, prelude::*};
use serde::Deserialize;

use crate::{
    character::skeleton::{Bone, Joints, SPINE_JOINTS, Side, Socket},
    core::tiered_textures::on_disk,
    inventory::{defs::Bounds, instance::WeaponSlot},
};

const CARRY_FILE: &str = "data/weapon_carry.ron";

/// Where a carried weapon is against the torso: metres and directions
/// as (right, up, forward).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarriedAt {
    pub at: Vec3,
    /// The way the barrel points.
    pub muzzle: Vec3,
    /// The way the top of the weapon faces.
    pub top: Vec3,
}

/// The two carried places of one body.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyCarry {
    pub sling: CarriedAt,
    pub back: CarriedAt,
}

impl BodyCarry {
    pub fn of(&self, slot: WeaponSlot) -> &CarriedAt {
        match slot {
            WeaponSlot::Sling => &self.sling,
            WeaponSlot::Back => &self.back,
        }
    }
}

#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarryTuning {
    /// Seconds from the slot to the hands.
    pub bring_up_s: f32,
    /// Seconds from the hands to the slot.
    pub put_away_s: f32,
    /// How far in front of the straight way the weapon swings at the
    /// middle of the move, metres.
    pub clear_chest: f32,
    /// How far behind a worn pack a weapon on the back is, metres.
    pub pack_clearance: f32,
    /// The carried places, by the body's key in `characters.ron`.
    pub bodies: HashMap<String, BodyCarry>,
}

impl CarryTuning {
    pub fn load() -> Self {
        let path = on_disk(CARRY_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.bring_up_s > 0.0 && tuning.put_away_s > 0.0,
            "{CARRY_FILE}: bringing a weapon up and putting it away take time"
        );
        assert!(
            tuning.clear_chest >= 0.0 && tuning.pack_clearance >= 0.0,
            "{CARRY_FILE}: clearances are distances"
        );
        for (body, carry) in &tuning.bodies {
            for place in [carry.sling, carry.back] {
                assert!(
                    place.muzzle.length() > 0.1 && place.top.length() > 0.1,
                    "{CARRY_FILE}: {body}: muzzle and top are directions"
                );
            }
        }
        tuning
    }
}

#[cfg(test)]
impl CarryTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../assets/data/weapon_carry.ron"),
            CARRY_FILE,
        )
    }
}

/// The torso's own frame in the character's space, as the body is posed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Torso {
    /// The chest socket and the back socket.
    pub chest: Vec3,
    pub back: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
}

impl Torso {
    /// Found from the spine, the chest and back sockets and the
    /// shoulders: nothing of the joints' own axes is taken for granted.
    pub fn of(joints: &impl Joints) -> Option<Self> {
        let chest = joints.position(Bone::Socket(Socket::Chest))?;
        let back = joints.position(Bone::Socket(Socket::Back))?;
        let up = (joints.position(Bone::Spine(SPINE_JOINTS))? - joints.position(Bone::Spine(1))?)
            .try_normalize()?;
        let forward = (chest - back).reject_from_normalized(up).try_normalize()?;
        let across = joints.position(Bone::UpperArm(Side::Right))?
            - joints.position(Bone::UpperArm(Side::Left))?;
        let mut right = up.cross(forward);
        if right.dot(across) < 0.0 {
            right = -right;
        }
        Some(Self {
            chest,
            back,
            right,
            up,
            forward,
        })
    }

    /// A direction given as (right, up, forward), in the character's
    /// space.
    pub fn direction(&self, of: Vec3) -> Vec3 {
        self.right * of.x + self.up * of.y + self.forward * of.z
    }

    /// How far behind the back socket a box in `mount`'s space reaches.
    pub fn behind(&self, mount: Affine3A, bounds: &Bounds) -> f32 {
        let (min, max) = (bounds.min, bounds.max);
        let mut depth = 0.0_f32;
        for corner in 0..8 {
            let at = Vec3::new(
                if corner & 1 == 0 { min.x } else { max.x },
                if corner & 2 == 0 { min.y } else { max.y },
                if corner & 4 == 0 { min.z } else { max.z },
            );
            depth = depth.max((self.back - mount.transform_point3(at)).dot(self.forward));
        }
        depth
    }

    /// Where a weapon hangs in a slot, in the character's space, with
    /// `pack` metres of worn pack behind the back.
    pub fn carried(&self, slot: WeaponSlot, place: &CarriedAt, pack: f32) -> Transform {
        let origin = match slot {
            WeaponSlot::Sling => self.chest,
            WeaponSlot::Back => self.back - self.forward * pack,
        };
        Transform::from_translation(origin + self.direction(place.at))
            .looking_to(self.direction(place.muzzle), self.direction(place.top))
    }
}

/// Eases 0 to 1 with no speed at either end.
pub fn ease(amount: f32) -> f32 {
    let t = amount.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A weapon on its way between its slot and the hands: `up` is how much
/// of the way up it is, 0 in the slot and 1 in the hands. It swings
/// `clear` metres out along `forward` at the middle.
pub fn on_the_way(
    carried: Transform,
    in_hands: Transform,
    up: f32,
    forward: Vec3,
    clear: f32,
) -> Transform {
    let part = ease(up);
    Transform {
        translation: carried.translation.lerp(in_hands.translation, part)
            + forward * clear * (part * std::f32::consts::PI).sin(),
        rotation: carried.rotation.slerp(in_hands.rotation, part),
        scale: Vec3::ONE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        character::bench,
        inventory::{
            Definitions, Items,
            fitting::{Builds, assemble},
            instance::Location,
            model::Spec,
        },
    };

    /// The corners of the default rifle's box, in its own space.
    fn rifle_corners() -> Vec<Vec3> {
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let mut items = Items::default();
        let root = assemble(&mut items, &defs, &builds.0[0], Location::World);
        let bounds = Spec::of(&items, &defs, root).bounds(&defs).unwrap();
        (0..8)
            .map(|corner| {
                Vec3::new(
                    if corner & 1 == 0 {
                        bounds.min.x
                    } else {
                        bounds.max.x
                    },
                    if corner & 2 == 0 {
                        bounds.min.y
                    } else {
                        bounds.max.y
                    },
                    if corner & 4 == 0 {
                        bounds.min.z
                    } else {
                        bounds.max.z
                    },
                )
            })
            .collect()
    }

    /// On both bodies, standing, crouched and prone, a slung rifle lies
    /// across the chest and in front of it, its muzzle down and to the
    /// left; a rifle on the back lies behind the back, and behind a pack
    /// by the pack's depth; and on the way to the hands no part of the
    /// rifle comes within 5 mm of the chest.
    #[test]
    fn a_carried_rifle_is_clear_of_the_body() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let tuning = CarryTuning::from_repository();
        let corners = rifle_corners();
        let muzzle = Vec3::new(0.0, 0.086, -0.504);
        let butt = Vec3::new(0.0, 0.04, 0.342);
        for (name, body) in &bodies {
            let carry = &tuning.bodies[*name];
            for legs in ["idle", "crouch_idle", "prone_idle", "walk_f"] {
                let pose = clips.pose(body, legs, 0.2);
                let torso = Torso::of(&pose).unwrap();
                // The frame is square and the right way round.
                assert!(torso.right.cross(torso.up).dot(torso.forward).abs() > 0.999);
                assert!(
                    torso.right.dot(
                        pose.position(Bone::Hand(Side::Right)).unwrap()
                            - pose.position(Bone::Hand(Side::Left)).unwrap()
                    ) > 0.0
                );
                let sling = torso.carried(WeaponSlot::Sling, &carry.sling, 0.0);
                let front = corners
                    .iter()
                    .map(|corner| (sling.transform_point(*corner) - torso.chest).dot(torso.forward))
                    .fold(f32::MAX, f32::min);
                println!(
                    "{name} {legs}: slung rifle {:.0} mm in front of the chest",
                    front * 1e3
                );
                assert!((0.005..0.06).contains(&front), "{name} {legs}: {front}");
                let along = sling.transform_point(muzzle) - sling.transform_point(butt);
                assert!(along.dot(torso.up) < -0.5, "{name} {legs}: muzzle down");
                assert!(along.dot(torso.right) < -0.3, "{name} {legs}: muzzle left");
                // The grip is on the right hand's side of the chest.
                let grip = sling.transform_point(Vec3::new(0.016, -0.009, 0.083));
                assert!((grip - torso.chest).dot(torso.right) > 0.0, "{name} {legs}");

                for pack in [0.0, 0.18] {
                    let back = torso.carried(WeaponSlot::Back, &carry.back, pack);
                    let behind = corners
                        .iter()
                        .map(|corner| {
                            (torso.back - back.transform_point(*corner)).dot(torso.forward)
                        })
                        .fold(f32::MAX, f32::min);
                    assert!(
                        (pack + 0.005..pack + 0.06).contains(&behind),
                        "{name} {legs} pack {pack}: {behind}"
                    );
                }

                // To a place in front of the chest, as the hands have
                // it: clear of the chest all the way.
                // The butt is then beside the chest, at the shoulder.
                let hands = Transform::from_translation(
                    torso.chest + torso.forward * 0.3 + torso.right * 0.2 + torso.up * 0.1,
                )
                .looking_to(torso.forward, torso.up);
                for step in 0..=20 {
                    let at = on_the_way(
                        sling,
                        hands,
                        step as f32 / 20.0,
                        torso.forward,
                        tuning.clear_chest,
                    );
                    // Of what is in front of the chest, not beside it.
                    let near = corners
                        .iter()
                        .map(|corner| at.transform_point(*corner) - torso.chest)
                        .filter(|from| from.dot(torso.right).abs() < 0.12)
                        .map(|from| from.dot(torso.forward))
                        .fold(f32::MAX, f32::min);
                    assert!(near >= 0.005, "{name} {legs} step {step}: {near}");
                }
                let hanging = on_the_way(sling, hands, 0.0, torso.forward, 0.1);
                assert!(hanging.translation.distance(sling.translation) < 1e-5);
                assert!(hanging.rotation.angle_between(sling.rotation) < 1e-3);
                let arrived = on_the_way(sling, hands, 1.0, torso.forward, 0.1);
                assert!(arrived.translation.distance(hands.translation) < 1e-5);
            }
        }
    }

    /// A pack's box behind the back is measured along the torso.
    #[test]
    fn a_pack_is_as_deep_as_its_box() {
        let torso = Torso {
            chest: Vec3::new(0.0, 1.2, 0.1),
            back: Vec3::new(0.0, 1.2, -0.1),
            right: Vec3::NEG_X,
            up: Vec3::Y,
            forward: Vec3::Z,
        };
        let bounds = Bounds {
            min: Vec3::new(-0.15, -0.2, -0.22),
            max: Vec3::new(0.15, 0.2, 0.0),
        };
        let mount = Affine3A::from_translation(Vec3::new(0.0, 1.2, -0.1));
        assert!((torso.behind(mount, &bounds) - 0.22).abs() < 1e-6);
        // Nothing of it behind the back: no depth.
        let front = Affine3A::from_translation(Vec3::new(0.0, 1.2, 0.5));
        assert_eq!(torso.behind(front, &bounds), 0.0);
    }
}
