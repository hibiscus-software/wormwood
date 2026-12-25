/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A rifle in a character's hands (handoff 11c). The rifle's model is a
//! child of the right wrist joint, where the take being played has it,
//! and its moving parts (the bolt, the charging handle, the magazine,
//! the trigger, the selector) are where the same take has them, at the
//! same moment: one clock, the character's rifle layer, runs the body
//! and the rifle.
//!
//! This only shows. Nothing on the rifle changes for it: when a take
//! ends, its parts are back where the rifle's own states have them (the
//! magazine that was taken out is in again). The weapon logic that makes
//! a take's events mean something comes later.

use bevy::prelude::*;

use crate::{
    character::{
        animation::{
            AnimationRig,
            rifle::{RifleLayer, RifleMotion, RifleSystems, WantsRifle, layer::Share},
        },
        skeleton::{Bone, CharacterSkeleton, Side},
    },
    inventory::{
        Definitions, Items,
        defs::{
            Rig,
            rig::{Clip, Keys},
        },
        fitting::{Builds, assemble},
        instance::Location,
        model::{HeldNode, ModelSystems, PartModel, Spec, assembly},
    },
};

/// Giving characters their rifles and carrying them.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeldSystems;

/// The model of a rifle in the hands of a character.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldRifle {
    /// The character that holds it.
    pub holder: Entity,
}

/// What the rifle and its parts do in each take
/// (`animations/weapons/brn180/handling.gltf`): the rifle itself in the
/// space of the right wrist joint, its parts in their own.
#[derive(Resource, Clone, Debug)]
pub struct Handling {
    rig: Rig,
    /// The node of the rifle itself.
    root: usize,
}

impl Handling {
    pub fn load(motion: &RifleMotion) -> Self {
        let rig = Rig::read(&motion.parts).unwrap_or_else(|| {
            panic!(
                "weapon: {} could not be read (tools/player_motion/import_pilot.py makes it)",
                motion.parts
            )
        });
        Self::new(rig, motion).unwrap_or_else(|error| panic!("weapon: {}: {error}", motion.parts))
    }

    pub fn new(rig: Rig, motion: &RifleMotion) -> Result<Self, String> {
        let root = rig
            .node(&motion.rifle)
            .ok_or_else(|| format!("no node {}", motion.rifle))?;
        for take in &motion.takes {
            let clip = rig
                .clip(&take.name)
                .ok_or_else(|| format!("no clip {}", take.name))?;
            if (clip.duration - take.duration).abs() > 1e-3 {
                return Err(format!(
                    "{} is {} s long, the take {} s",
                    take.name, clip.duration, take.duration
                ));
            }
        }
        Ok(Self { rig, root })
    }

    #[cfg(test)]
    pub fn rig(&self) -> &Rig {
        &self.rig
    }

    fn clip(&self, motion: &RifleMotion, share: &Share) -> Option<&Clip> {
        self.rig.clip(&motion.get(share.take).name)
    }

    /// Where the rifle is in the space of the right wrist joint, for the
    /// takes a character is in.
    pub fn in_hand(&self, motion: &RifleMotion, shares: &[Share]) -> Transform {
        let mut total = 0.0;
        let mut place = Transform::IDENTITY;
        for share in shares {
            let Some(clip) = self.clip(motion, share) else {
                continue;
            };
            let mut pose = self.rig.rest();
            clip.apply(share.time, &mut pose);
            total += share.weight;
            let part = share.weight / total;
            place.translation = place.translation.lerp(pose[self.root].translation, part);
            place.rotation = place.rotation.slerp(pose[self.root].rotation, part);
        }
        if total == 0.0 {
            // In no take: as the first of them starts.
            let mut pose = self.rig.rest();
            if let Some(clip) = self.rig.clips.first() {
                clip.apply(0.0, &mut pose);
            }
            place = pose[self.root];
        }
        place.scale = Vec3::ONE;
        place
    }

    /// Where the takes a character is in have the rifle's moving parts:
    /// each by its node's name, with what of its place the take keys.
    /// Where two takes move one part, the one with more of the pose has
    /// it.
    pub fn parts(&self, motion: &RifleMotion, shares: &[Share]) -> Vec<(&str, HeldNode)> {
        let mut order: Vec<&Share> = shares.iter().collect();
        order.sort_by(|a, b| a.weight.total_cmp(&b.weight));
        let mut held: Vec<(&str, HeldNode)> = Vec::new();
        for share in order {
            let Some(clip) = self.clip(motion, share) else {
                continue;
            };
            let mut pose = self.rig.rest();
            clip.apply(share.time, &mut pose);
            for track in clip.tracks.iter().filter(|track| track.node != self.root) {
                let name = self.rig.nodes[track.node].name.as_str();
                let at = match held.iter().position(|(other, _)| *other == name) {
                    Some(at) => at,
                    None => {
                        let node = HeldNode {
                            node: track.node,
                            translation: None,
                            rotation: None,
                            scale: None,
                        };
                        held.push((name, node));
                        held.len() - 1
                    }
                };
                let (place, node) = (&pose[track.node], &mut held[at].1);
                match track.keys {
                    Keys::Translation(_) => node.translation = Some(place.translation),
                    Keys::Rotation(_) => node.rotation = Some(place.rotation),
                    Keys::Scale(_) => node.scale = Some(place.scale),
                }
            }
        }
        held
    }
}

/// The rifle of the takes as it was when they were made: the build of
/// its base item, with its parts set as the takes have them.
pub fn spec_of_takes(motion: &RifleMotion, defs: &Definitions, builds: &Builds) -> Option<Spec> {
    let build = builds.0.iter().find(|build| build.root == motion.rifle)?;
    // Put together on the side: it is nobody's, and only its look is
    // kept.
    let mut items = Items::default();
    let root = assemble(&mut items, defs, build, Location::World);
    let mut spec = Spec::of(&items, defs, root);
    for part in &mut spec.parts {
        let def = defs.get(part.def);
        for set in motion.states.iter().filter(|set| set.item == def.id) {
            let state = def.state(&set.state)?;
            let value = def.states()[usize::from(state)]
                .values
                .iter()
                .position(|value| *value == set.value)?;
            part.states[usize::from(state)] = value as u8;
        }
        part.item = None;
    }
    Some(spec)
}

/// A character that is bound to the graph and is to have a rifle.
type Wanting = (With<WantsRifle>, With<AnimationRig>);

/// Gives the rifle of the takes to each character that is to have one
/// and has none, and takes it away again.
fn give(
    mut commands: Commands,
    motion: Res<RifleMotion>,
    (defs, builds): (Res<Definitions>, Res<Builds>),
    wanting: Query<(Entity, &CharacterSkeleton), Wanting>,
    rifles: Query<(Entity, &HeldRifle)>,
) {
    for (rifle, held) in &rifles {
        if !wanting.contains(held.holder) {
            commands.entity(rifle).despawn();
        }
    }
    for (holder, skeleton) in &wanting {
        if rifles.iter().any(|(_, held)| held.holder == holder) {
            continue;
        }
        let (Some(hand), Some(spec)) = (
            skeleton.get(Bone::Hand(Side::Right)),
            spec_of_takes(&motion, &defs, &builds),
        ) else {
            continue;
        };
        commands.spawn((
            assembly(spec, None, Transform::IDENTITY),
            HeldRifle { holder },
            Name::new("Held rifle"),
            ChildOf(hand),
        ));
    }
}

/// Puts each held rifle and its parts where its holder's takes have
/// them.
fn carry(
    motion: Res<RifleMotion>,
    handling: Res<Handling>,
    defs: Res<Definitions>,
    layers: Query<&RifleLayer>,
    mut rifles: Query<(&HeldRifle, &mut Transform, Option<&Children>)>,
    mut models: Query<&mut PartModel>,
) {
    for (held, mut at, children) in &mut rifles {
        let Ok(layer) = layers.get(held.holder) else {
            continue;
        };
        let place = handling.in_hand(&motion, &layer.shares);
        if *at != place {
            *at = place;
        }
        let parts = handling.parts(&motion, &layer.shares);
        for child in children.into_iter().flatten() {
            let Ok(mut model) = models.get_mut(*child) else {
                continue;
            };
            let Some(rig) = defs.rig_of(defs.get(model.def())) else {
                continue;
            };
            let held: Vec<HeldNode> = parts
                .iter()
                .filter_map(|(name, node)| {
                    Some(HeldNode {
                        node: rig.node(name)?,
                        ..*node
                    })
                })
                .collect();
            model.bypass_change_detection().hold(held);
        }
    }
}

pub(super) fn build(app: &mut App) {
    let handling = Handling::load(app.world().resource::<RifleMotion>());
    app.insert_resource(handling).add_systems(
        Update,
        (give, carry)
            .chain()
            .in_set(HeldSystems)
            .after(RifleSystems)
            .before(ModelSystems),
    );
}

#[cfg(test)]
impl Handling {
    /// The file as it is in the repository, or nothing where it is not
    /// on disk (`git lfs pull`).
    pub fn from_repository(motion: &RifleMotion) -> Option<Self> {
        let rig = Rig::read(&motion.parts)?;
        Some(Self::new(rig, motion).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::animation::rifle::TakeId;

    fn whole(take: TakeId, time: f32) -> [Share; 1] {
        [Share {
            take,
            weight: 1.0,
            time,
        }]
    }

    /// The parts file has every take, and in each the rifle stays in the
    /// right hand: it does not move in the wrist's space by more than
    /// the hand shifts on the grip.
    #[test]
    fn the_rifle_stays_in_the_right_hand() {
        let motion = RifleMotion::from_repository();
        let Some(handling) = Handling::from_repository(&motion) else {
            eprintln!("skipped: the rifle's part clips are not on disk (git lfs pull)");
            return;
        };
        assert_eq!(handling.rig().clips.len(), motion.takes.len());
        for (id, take) in motion.takes.iter().enumerate() {
            let start = handling.in_hand(&motion, &whole(TakeId(id), 0.0));
            // The grip is a hand's breadth from the wrist.
            let from_wrist = start.translation.length();
            assert!(
                (0.03..0.2).contains(&from_wrist),
                "{}: {from_wrist}",
                take.name
            );
            for step in 0..=30 {
                let at = take.duration * step as f32 / 30.0;
                let now = handling.in_hand(&motion, &whole(TakeId(id), at));
                let moved = now.translation.distance(start.translation);
                let turned = now.rotation.angle_between(start.rotation).to_degrees();
                assert!(moved < 0.03, "{} at {at}: {moved} m", take.name);
                assert!(turned < 25.0, "{} at {at}: {turned} degrees", take.name);
            }
        }
        // In no take at all it is where the first take starts.
        let none = handling.in_hand(&motion, &[]);
        let first = handling.in_hand(&motion, &whole(TakeId(0), 0.0));
        assert!(none.translation.distance(first.translation) < 1e-6);
        assert!(none.rotation.angle_between(first.rotation) < 2e-3);
    }

    /// The takes move the parts they are about, and no others.
    #[test]
    fn each_take_moves_its_parts() {
        let motion = RifleMotion::from_repository();
        let Some(handling) = Handling::from_repository(&motion) else {
            return;
        };
        let moved = |name: &str, time: f32| -> Vec<(String, HeldNode)> {
            let take = motion.find(name).unwrap();
            let mut parts: Vec<(String, HeldNode)> = handling
                .parts(&motion, &whole(take, time))
                .into_iter()
                .map(|(name, node)| (name.to_owned(), node))
                .collect();
            parts.sort_by(|a, b| a.0.cmp(&b.0));
            parts
        };
        let names = |name: &str| -> Vec<String> {
            moved(name, 0.0).into_iter().map(|(name, _)| name).collect()
        };
        for hold in ["Ready", "Sight", "CrouchSight", "ProneSight"] {
            assert!(names(hold).is_empty(), "{hold}");
        }
        assert_eq!(names("SightShot"), ["trigger_02"]);
        assert_eq!(names("MagOut"), ["PMAG_Travel", "mag.release_010"]);
        assert_eq!(names("MagIn"), ["PMAG_Travel"]);
        assert_eq!(names("Cycle"), ["BCG", "Charging_handle"]);
        assert_eq!(names("SafeOff"), ["selector_011"]);

        // The bolt is drawn back the length of its travel and let go.
        let bolt = |time: f32| -> Vec3 {
            let parts = moved("Cycle", time);
            parts[0].1.translation.unwrap()
        };
        let travel = bolt(0.5635).distance(bolt(0.0));
        assert!((0.06..0.085).contains(&travel), "{travel}");
        assert!(bolt(1.15).distance(bolt(0.0)) < 1e-3);
        // Only its place is keyed: its turn is left to the rifle.
        assert!(moved("Cycle", 0.5)[0].1.rotation.is_none());

        // The magazine goes to the pouch and is not seen there.
        let magazine = |name: &str, time: f32| moved(name, time)[0].1;
        let gone = magazine("MagOut", 1.33);
        let gone_by = gone
            .translation
            .unwrap()
            .distance(magazine("MagOut", 0.0).translation.unwrap());
        assert!(gone_by > 0.2, "{gone_by}");
        // And comes back to where it was.
        let back = magazine("MagIn", 1.37).translation.unwrap();
        assert!(back.distance(magazine("MagOut", 0.0).translation.unwrap()) < 2e-3);
    }

    /// The rifle given for the takes is the one they were made with: the
    /// default build with its sights up.
    #[test]
    fn the_rifle_of_the_takes_has_its_sights_up() {
        let motion = RifleMotion::from_repository();
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let spec = spec_of_takes(&motion, &defs, &builds).unwrap();
        assert_eq!(defs.get(spec.parts[0].def).id, motion.rifle);
        assert!(spec.parts.iter().all(|part| part.item.is_none()));
        let mut raised = 0;
        for part in &spec.parts {
            let def = defs.get(part.def);
            if let Some(state) = def.state("leaf") {
                let value = usize::from(part.states[usize::from(state)]);
                assert_eq!(def.states()[usize::from(state)].values[value], "Raised");
                raised += 1;
            }
        }
        assert_eq!(raised, 2);
    }
}
