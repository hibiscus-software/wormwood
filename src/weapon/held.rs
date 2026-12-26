/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A rifle on a character (handoff 11c, W3). In the hands, the rifle is
//! where the take being played has it in the right wrist's space, and
//! its moving parts (the bolt, the charging handle, the magazine, the
//! trigger, the selector) are where the same take has them, at the same
//! moment: one clock, the character's rifle layer, runs the body and the
//! rifle.
//!
//! Two kinds of rifle are shown:
//!
//! - The weapons a [`Bearer`] carries: the instances in its holder's two
//!   weapon slots, each put together from its own parts by
//!   `inventory::model` and kept as the instance is. One hangs in its
//!   slot (`weapon::carry`), goes to the hands when its holder raises
//!   it and back when it is put away, along a solved path.
//! - The rifle of the takes, given to a character that is to have one
//!   and has none of its own up ([`WantsRifle`]): the character panel's
//!   review.
//!
//! The model is a child of the character, placed in the character's own
//! space after the feet have moved the body and before the arms are bent
//! to it (`character::ik::IkSystems`), so a rifle placed from somewhere
//! other than the hand (a slot, the sight line) carries the hands with
//! it.
//!
//! The takes only show: when one ends, the rifle's parts are back where
//! its own states have them. The weapon logic that makes a take's events
//! mean something comes later.

use bevy::prelude::*;

use super::{
    Corrections,
    aim::{AimTuning, AimView, SightLine, aimed, brought},
    carry::{CarryTuning, Torso, on_the_way},
    fire::Triggers,
    grip::LeftReach,
    muzzle::{Bore, HeldFree, MuzzleBlock, cleared},
    reach::{Bring, ReachTuning, ToHand, bring, brought as brought_to_hand},
    recoil::{Kick, kicked},
    stuck,
    sway::{Unsteady, unsteadied},
    wear::WearTuning,
};
use crate::{
    character::{
        animation::{
            AnimationRig, AnimationStages,
            rifle::{Grips, RifleLayer, RifleMotion, RifleSystems, WantsRifle, layer::Share},
        },
        ik::IkSystems,
        skeleton::{BodyJoints, Bone, CharacterSkeleton, Joints, Side, Socket},
    },
    inventory::{
        Definitions, Items,
        defs::{
            Rig,
            rig::{Clip, Keys},
        },
        fitting::{Builds, assemble},
        instance::{Holder, ItemId, Location, WeaponSlot},
        model::{HeldNode, ModelSystems, PartModel, Spec, assembly},
    },
};

/// Giving characters their rifles and carrying them.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeldSystems;

/// When the held weapons are put where they are for the frame, in
/// `PostUpdate`: after the feet are placed, before the hands are.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeldPlaced;

/// The model of a rifle on a character: in its hands, in one of its
/// weapon slots, or on the way between them.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(HeldFree, ToHand)]
pub struct HeldRifle {
    /// The character that has it.
    pub holder: Entity,
    /// The instance it shows and the slot it is of; none for the rifle
    /// of the takes, which is nobody's.
    pub weapon: Option<(ItemId, WeaponSlot)>,
    /// How much of the way up to the hands it is: 0 in its slot, 1 in
    /// the hands.
    pub up: f32,
}

/// A character that shows the weapons a holder carries.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Bearer {
    pub holder: Holder,
    /// The body's key in `characters.ron`, for what is placed per body.
    pub body: String,
}

/// The rifle a character has most in its hands, if it has one there at
/// all, and how much.
pub fn in_hands<'a>(
    holder: Entity,
    rifles: impl IntoIterator<Item = (Entity, &'a HeldRifle)>,
) -> Option<(Entity, &'a HeldRifle)> {
    rifles
        .into_iter()
        .filter(|(_, held)| held.holder == holder && held.up > 0.0)
        .max_by(|a, b| a.1.up.total_cmp(&b.1.up))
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

/// The rifle of the takes as it was when they were made: the build the
/// grips name, or else the first build of its base item, with its parts
/// set as the takes have them.
pub fn spec_of_takes(
    motion: &RifleMotion,
    made_on: Option<&str>,
    defs: &Definitions,
    builds: &Builds,
) -> Option<Spec> {
    let of_rifle = |build: &&crate::inventory::fitting::Build| build.root == motion.rifle;
    let build = match made_on {
        Some(name) => builds
            .0
            .iter()
            .filter(of_rifle)
            .find(|build| build.name == name)?,
        None => builds.0.iter().find(of_rifle)?,
    };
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

/// A character that is bound to the graph: it can have rifles.
type Bearing<'a> = (Entity, Option<&'a Bearer>, Has<WantsRifle>);

/// Gives each character its rifles and takes them away again: its
/// holder's slot weapons, and the rifle of the takes where it is to have
/// one and has none of its own up.
fn give(
    mut commands: Commands,
    (motion, grips): (Res<RifleMotion>, Res<Grips>),
    (defs, builds, items): (Res<Definitions>, Res<Builds>, Res<Items>),
    characters: Query<Bearing, With<AnimationRig>>,
    rifles: Query<(Entity, &HeldRifle)>,
) {
    // A character's own weapon is up, or still on its way down.
    let own_up = |holder: Entity, bearer: Option<&Bearer>| {
        bearer.is_some_and(|bearer| items.raised(bearer.holder).is_some())
            || rifles
                .iter()
                .any(|(_, held)| held.holder == holder && held.weapon.is_some() && held.up > 0.0)
    };
    for (rifle, held) in &rifles {
        let keep = characters
            .get(held.holder)
            .is_ok_and(|(holder, bearer, wants)| match held.weapon {
                Some((id, slot)) => {
                    bearer.is_some_and(|bearer| items.in_slot(bearer.holder, slot) == Some(id))
                }
                None => wants && !own_up(holder, bearer),
            });
        if !keep {
            commands.entity(rifle).despawn();
        }
    }
    for (holder, bearer, wants) in &characters {
        let has = |weapon: Option<(ItemId, WeaponSlot)>| {
            rifles
                .iter()
                .any(|(_, held)| held.holder == holder && held.weapon == weapon)
        };
        for slot in WeaponSlot::ALL {
            let Some(bearer) = bearer else {
                break;
            };
            let Some(id) = items.in_slot(bearer.holder, slot) else {
                continue;
            };
            if has(Some((id, slot))) {
                continue;
            }
            let up = items
                .raised(bearer.holder)
                .is_some_and(|(raised, _)| raised == id);
            commands.spawn((
                assembly(Spec::of(&items, &defs, id), Some(id), Transform::IDENTITY),
                HeldRifle {
                    holder,
                    weapon: Some((id, slot)),
                    up: f32::from(u8::from(up)),
                },
                Name::new("Carried weapon"),
                ChildOf(holder),
            ));
        }
        if wants && !has(None) && !own_up(holder, bearer) {
            let Some(spec) = spec_of_takes(&motion, grips.build.as_deref(), &defs, &builds) else {
                continue;
            };
            commands.spawn((
                assembly(spec, None, Transform::IDENTITY),
                HeldRifle {
                    holder,
                    weapon: None,
                    up: 1.0,
                },
                Name::new("Held rifle"),
                ChildOf(holder),
            ));
        }
    }
}

/// Moves each carried weapon on its way: up while its holder has it
/// raised, back down while not.
fn travel(
    time: Res<Time>,
    tuning: Res<CarryTuning>,
    items: Res<Items>,
    bearers: Query<&Bearer>,
    mut rifles: Query<&mut HeldRifle>,
) {
    for mut held in &mut rifles {
        let Some((id, _)) = held.weapon else {
            continue;
        };
        let raised = bearers.get(held.holder).is_ok_and(|bearer| {
            items
                .raised(bearer.holder)
                .is_some_and(|(raised, _)| raised == id)
        });
        let next = step_up(held.up, raised, time.delta_secs(), &tuning);
        if held.up != next {
            held.up = next;
        }
    }
}

/// How far up a weapon is after `dt` seconds more.
pub fn step_up(up: f32, raised: bool, dt: f32, tuning: &CarryTuning) -> f32 {
    if raised {
        (up + dt / tuning.bring_up_s).min(1.0)
    } else {
        (up - dt / tuning.put_away_s).max(0.0)
    }
}

/// Puts the parts of each rifle that is in the hands where its holder's
/// takes have them.
fn carry(
    motion: Res<RifleMotion>,
    handling: Res<Handling>,
    (defs, items): (Res<Definitions>, Res<Items>),
    (triggers, wear): (Res<Triggers>, Res<WearTuning>),
    layers: Query<&RifleLayer>,
    rifles: Query<(&HeldRifle, Option<&Children>)>,
    mut models: Query<&mut PartModel>,
) {
    for (held, children) in &rifles {
        let Ok(layer) = layers.get(held.holder) else {
            continue;
        };
        // A stoppage holds the bolt part open, in the hands or slung.
        let stopped = held.weapon.and_then(|(weapon, _)| {
            stuck::held_bolt(&items, &defs, &triggers, &wear.faults, weapon)
        });
        // In its slot its parts are its own.
        let parts = if held.up > 0.0 {
            handling.parts(&motion, &layer.shares)
        } else {
            Vec::new()
        };
        for child in children.into_iter().flatten() {
            let Ok(mut model) = models.get_mut(*child) else {
                continue;
            };
            let Some(rig) = defs.rig_of(defs.get(model.def())) else {
                continue;
            };
            let mut held: Vec<HeldNode> = parts
                .iter()
                .filter_map(|(name, node)| {
                    Some(HeldNode {
                        node: rig.node(name)?,
                        ..*node
                    })
                })
                .collect();
            // A stoppage holds the bolt where it stopped, until a hand
            // has drawn it further back than that (handoff W4b).
            if let Some((part, bolt)) = &stopped
                && *part == model.def()
            {
                for stuck in bolt {
                    let rest = rig.nodes[stuck.node].rest.translation;
                    let drawn = held.iter().any(|taken| {
                        taken.node == stuck.node
                            && taken
                                .translation
                                .zip(stuck.translation)
                                .is_some_and(|(taken, stuck)| stuck::drawn_past(rest, stuck, taken))
                    });
                    if !drawn {
                        held.push(*stuck);
                    }
                }
            }
            model.bypass_change_detection().hold(held);
        }
    }
}

/// Where a rifle is in its holder's hands, in the character's space:
/// where the takes have it in the right wrist's.
pub fn in_hands_at(hand: bevy::math::Affine3A, in_hand: Transform) -> Transform {
    let (_, rotation, translation) =
        (hand * in_hand.compute_affine()).to_scale_rotation_translation();
    Transform {
        translation,
        rotation,
        scale: Vec3::ONE,
    }
}

/// What places a rifle on its character.
type Placing<'w> = (
    Res<'w, RifleMotion>,
    Res<'w, Handling>,
    Res<'w, CarryTuning>,
    Res<'w, Definitions>,
    Res<'w, Items>,
);

type PlacedOn<'a> = (
    &'a CharacterSkeleton,
    &'a RifleLayer,
    Option<&'a Bearer>,
    Option<&'a AimView>,
    Option<&'a MuzzleBlock>,
    Option<&'a LeftReach>,
    Option<&'a Unsteady>,
);

type Placed<'a> = (
    Entity,
    &'a HeldRifle,
    Option<&'a SightLine>,
    Option<&'a Bore>,
    &'a mut HeldFree,
    &'a mut ToHand,
    Option<&'a Kick>,
);

/// What a reach of the left hand for a part asks of a rifle at
/// `in_hands`: how it is to come to the hand, by the arm as it is posed.
pub fn to_hand(
    joints: &impl Joints,
    in_hands: Transform,
    pivot: Vec3,
    reach: &LeftReach,
    tuning: &ReachTuning,
) -> Option<Bring> {
    let [shoulder, elbow, wrist] = [
        Bone::UpperArm(Side::Left),
        Bone::LowerArm(Side::Left),
        Bone::Hand(Side::Left),
    ]
    .map(|bone| joints.position(bone));
    let (shoulder, elbow, wrist) = (shoulder?, elbow?, wrist?);
    let arm = (shoulder.distance(elbow) + elbow.distance(wrist)) * tuning.arm;
    Some(bring(
        in_hands,
        reach.on_part().translation,
        pivot,
        shoulder,
        arm,
        tuning,
    ))
}

/// Puts each rifle where it is on its character, in the character's own
/// space: in the hands, in its slot or between the two.
fn place(
    (motion, handling, tuning, defs, items): Placing,
    (aim, corrections): (Res<AimTuning>, Res<Corrections>),
    bodies: Query<PlacedOn>,
    mut rifles: Query<Placed>,
    parents: Query<&ChildOf>,
    mut transforms: Query<&'static mut Transform>,
) {
    for (rifle, held, line, bore, mut free, mut to_hand_now, kick) in &mut rifles {
        let Ok((skeleton, layer, bearer, view, block, reach, unsteady)) = bodies.get(held.holder)
        else {
            continue;
        };
        let Some(joints) = BodyJoints::new(held.holder, skeleton, &parents, &mut transforms) else {
            continue;
        };
        let Some(hand) = joints.placed(Bone::Hand(Side::Right)) else {
            continue;
        };
        let taken = in_hands_at(hand, handling.in_hand(&motion, &layer.shares));
        // In first person the ready hold is where the view has it, low
        // and to the right, not where the take's hand does.
        let in_hands = match view.filter(|view| view.low > 0.0 && corrections.ready) {
            Some(view) => {
                let ready = aim.ready_offset.at(view.crouch).place(view);
                // A shot that is not aimed is fired from higher up, the
                // bore on the view's middle.
                let ready = if view.point > 0.0 {
                    brought(ready, aim.point_fire.place(view, bore), view.point)
                } else {
                    ready
                };
                // At a sprint it is where the `SprintHold` take has it in
                // the hands, across the body (handoff W4b).
                let ready = match unsteady.filter(|unsteady| unsteady.sprint > 0.0) {
                    Some(unsteady) => brought(ready, taken, unsteady.sprint),
                    None => ready,
                };
                brought(taken, ready, view.low)
            }
            None => taken,
        };
        // At the eye the rifle is where the view has it, not where the
        // hand does: the hands are then solved to it. It is turned to
        // the view from the way the take's hand has it.
        let in_hands = match (view, line) {
            (Some(view), Some(line))
                if view.blend > 0.0 && held.up >= 1.0 && corrections.sight_line =>
            {
                brought(in_hands, aimed(taken, line, view), view.blend)
            }
            _ => in_hands,
        };
        // A hand that reaches for a part further than the arm is long
        // has the rifle come to it. Not at the eye: that would take the
        // sights off the view, and whoever asked lowers it first.
        let pivot = bore.map_or(Vec3::ZERO, |bore| bore.pivot);
        let needs = reach
            .filter(|_| held.up >= 1.0 && corrections.reach)
            .and_then(|reach| Some((reach, to_hand(&joints, in_hands, pivot, reach, &aim.reach)?)));
        let asked = needs.map(|(_, bring)| bring);
        if to_hand_now.0 != asked {
            to_hand_now.0 = asked;
        }
        let in_hands = match needs {
            Some((reach, bring)) => {
                let lowered = 1.0 - view.map_or(0.0, |view| view.blend);
                brought_to_hand(in_hands, pivot, &bring, reach.share * lowered)
            }
            None => in_hands,
        };
        // Where it would be with nothing in the way is kept for the
        // muzzle's cast; what is in the way draws it back and tips it.
        let wanted = (held.up >= 1.0).then_some(in_hands);
        if free.0 != wanted {
            free.0 = wanted;
        }
        let in_hands = match (block, bore) {
            (Some(block), Some(bore)) if held.up >= 1.0 && corrections.muzzle => {
                cleared(in_hands, bore.pivot, block.back, block.tip)
            }
            _ => in_hands,
        };
        // The breath, the step and the turn of the view move it about
        // the butt, and the hands follow.
        let in_hands = match (unsteady, bore) {
            (Some(unsteady), Some(bore)) if held.up >= 1.0 => {
                unsteadied(in_hands, bore.butt, unsteady, &corrections)
            }
            _ => in_hands,
        };
        // The kick of a shot is laid on last, about the butt, where the
        // shoulder holds the rifle: the hands follow, and the next
        // bullet leaves along the bore as it then is.
        let in_hands = match (kick, bore) {
            (Some(kick), Some(bore)) if held.up >= 1.0 && corrections.recoil => {
                kicked(in_hands, bore.butt, kick.back, kick.rise, kick.turn)
            }
            _ => in_hands,
        };
        let carried =
            held.weapon
                .filter(|_| held.up < 1.0)
                .zip(bearer)
                .and_then(|((_, slot), bearer)| {
                    let torso = Torso::of(&joints)?;
                    let place = tuning.bodies.get(&bearer.body)?.of(slot);
                    let pack = worn_pack_depth(&joints, &torso, bearer, &items, &defs)
                        .map_or(0.0, |depth| depth + tuning.pack_clearance);
                    Some((torso.carried(slot, place, pack), torso.forward))
                });
        let at = match carried {
            Some((carried, forward)) => {
                on_the_way(carried, in_hands, held.up, forward, tuning.clear_chest)
            }
            None => in_hands,
        };
        if let Ok(mut transform) = transforms.get_mut(rifle)
            && *transform != at
        {
            *transform = at;
        }
    }
}

/// How far behind the back the pack its holder wears reaches, by the
/// bounds of the pack's worn model for this body.
fn worn_pack_depth(
    joints: &impl Joints,
    torso: &Torso,
    bearer: &Bearer,
    items: &Items,
    defs: &Definitions,
) -> Option<f32> {
    let pack = items.worn(bearer.holder)?;
    let scene = defs
        .get(pack.def)
        .models(pack.finish, pack.pose)
        .worn
        .get(&bearer.body)?;
    let mount = joints.placed(Bone::Socket(Socket::Pack))?;
    Some(torso.behind(mount, &defs.bounds(scene)?))
}

pub(super) fn build(app: &mut App) {
    let handling = Handling::load(app.world().resource::<RifleMotion>());
    app.insert_resource(handling)
        .add_systems(
            Update,
            (give, travel, carry)
                .chain()
                .in_set(HeldSystems)
                .after(RifleSystems)
                .before(ModelSystems),
        )
        .add_systems(
            PostUpdate,
            place
                .in_set(HeldPlaced)
                .in_set(AnimationStages::Ik)
                .after(IkSystems::Feet)
                .before(IkSystems::Shoulder),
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

    /// A weapon comes up in the time the data gives and goes back in
    /// its own, wherever on the way it is turned round; of a character's
    /// rifles the one most in its hands is the one its hands are on.
    #[test]
    fn a_weapon_travels_between_its_slot_and_the_hands() {
        let tuning = CarryTuning::from_repository();
        let run = |mut up: f32, raised: bool, seconds: f32| {
            let frames = (seconds * 120.0).round() as usize;
            for _ in 0..frames {
                up = step_up(up, raised, 1.0 / 120.0, &tuning);
            }
            up
        };
        assert!(run(0.0, true, tuning.bring_up_s - 0.02) < 1.0);
        assert_eq!(run(0.0, true, tuning.bring_up_s + 0.02), 1.0);
        assert!(run(1.0, false, tuning.put_away_s - 0.02) > 0.0);
        assert_eq!(run(1.0, false, tuning.put_away_s + 0.02), 0.0);
        // Put away half way up, it goes back from where it is.
        let half = run(0.0, true, tuning.bring_up_s * 0.5);
        assert!((half - 0.5).abs() < 0.02);
        assert_eq!(run(half, false, tuning.put_away_s * 0.5 + 0.02), 0.0);

        let mut world = World::new();
        let [holder, other, a, b, c] = [(); 5].map(|()| world.spawn_empty().id());
        let rifle = |holder, slot, up| HeldRifle {
            holder,
            weapon: Some((ItemId(1), slot)),
            up,
        };
        let down = rifle(holder, WeaponSlot::Back, 0.0);
        let going = rifle(holder, WeaponSlot::Sling, 0.4);
        let theirs = rifle(other, WeaponSlot::Sling, 1.0);
        let rifles = [(a, &down), (b, &going), (c, &theirs)];
        assert_eq!(in_hands(holder, rifles).map(|(rifle, _)| rifle), Some(b));
        assert_eq!(in_hands(holder, [(a, &down)]), None);
        // In the hands it is where the take has it in the wrist's space.
        let hand = bevy::math::Affine3A::from_rotation_translation(
            Quat::from_rotation_y(1.0),
            Vec3::new(0.2, 1.3, 0.3),
        );
        let in_hand = Transform::from_xyz(0.0, 0.05, -0.1);
        let at = in_hands_at(hand, in_hand);
        assert!(
            at.translation
                .distance(hand.transform_point3(in_hand.translation))
                < 1e-6
        );
        assert_eq!(at.scale, Vec3::ONE);
    }

    /// The parts file has every take, and in each the rifle stays in the
    /// right hand: it does not move in the wrist's space by more than
    /// the hand shifts on the grip. The takes that bring it from a slot
    /// or put it there have it in the hand at the end they have it in
    /// the hands at, and those of the selector let the hand turn on the
    /// grip for the thumb to reach.
    #[test]
    fn the_rifle_stays_in_the_right_hand() {
        let motion = RifleMotion::from_repository();
        let Some(handling) = Handling::from_repository(&motion) else {
            eprintln!("skipped: the rifle's part clips are not on disk (git lfs pull)");
            return;
        };
        assert_eq!(handling.rig().clips.len(), motion.takes.len());
        let ready = handling.in_hand(&motion, &whole(motion.find("Ready").unwrap(), 0.0));
        for (name, at_end) in [
            ("Raise", true),
            ("FromBack", true),
            ("Lower", false),
            ("ToBack", false),
        ] {
            let take = motion.find(name).unwrap();
            let at = if at_end {
                motion.get(take).duration
            } else {
                0.0
            };
            let held = handling.in_hand(&motion, &whole(take, at));
            let off = held.translation.distance(ready.translation);
            assert!(off < 0.005, "{name}: {off} m from the ready hold's");
        }
        for (id, take) in motion.takes.iter().enumerate() {
            if ["Raise", "FromBack", "Lower", "ToBack"].contains(&take.name.as_str()) {
                continue;
            }
            // The selector is worked with the grip let go a little.
            let (reach, turn) = if take.name.starts_with("SafeOff") {
                (0.045, 35.0)
            } else {
                (0.03, 25.0)
            };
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
                assert!(moved < reach, "{} at {at}: {moved} m", take.name);
                assert!(turned < turn, "{} at {at}: {turned} degrees", take.name);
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
        for take in motion.takes.iter().filter(|take| take.is_hold()) {
            assert!(names(&take.name).is_empty(), "{}", take.name);
        }
        assert_eq!(names("SightShot"), ["trigger_02"]);
        assert_eq!(names("MagOut"), ["PMAG_Travel", "mag.release_010"]);
        assert_eq!(names("MagIn"), ["PMAG_Travel"]);
        assert_eq!(names("MagOutDrop"), ["PMAG_Travel", "mag.release_010"]);
        assert_eq!(names("MagCheck"), ["PMAG_Travel", "mag.release_010"]);
        assert_eq!(names("Cycle"), ["BCG", "Charging_handle"]);
        assert_eq!(names("ChamberCheck"), ["BCG", "Charging_handle"]);
        assert_eq!(
            names("BoltRelease"),
            ["BCG", "Charging_handle", "bolt.release_013"]
        );
        // The selector's lever and the stock are the game's to set from
        // the rifle's own states: no take moves them.
        for take in ["SafeOff", "SafeOff_SemiToAuto", "StockAdjust", "Raise"] {
            assert!(names(take).is_empty(), "{take}");
        }

        // The bolt is drawn back the length of its travel and let go.
        let bolt = |time: f32| -> Vec3 {
            let parts = moved("Cycle", time);
            parts[0].1.translation.unwrap()
        };
        let travel = bolt(0.9).distance(bolt(0.0));
        assert!((0.06..0.085).contains(&travel), "{travel}");
        assert!(bolt(1.6).distance(bolt(0.0)) < 1e-3);
        // Only its place is keyed: its turn is left to the rifle.
        assert!(moved("Cycle", 0.8)[0].1.rotation.is_none());
        // Let go of a bolt held open, it starts at the back.
        let held_open = moved("BoltRelease", 0.0)[0].1.translation.unwrap();
        assert!((0.06..0.085).contains(&held_open.distance(bolt(0.0))));

        // The magazine goes to the pouch and is not seen there.
        let magazine = |name: &str, time: f32| moved(name, time)[0].1;
        let gone = magazine("MagOut", 1.4667);
        let gone_by = gone
            .translation
            .unwrap()
            .distance(magazine("MagOut", 0.0).translation.unwrap());
        assert!(gone_by > 0.2, "{gone_by}");
        // And comes back to where it was.
        let back = magazine("MagIn", 1.6).translation.unwrap();
        assert!(back.distance(magazine("MagOut", 0.0).translation.unwrap()) < 2e-3);
    }

    /// The rifle given for the takes is the one they were made with: the
    /// default build with its sights up.
    #[test]
    fn the_rifle_of_the_takes_has_its_sights_up() {
        let motion = RifleMotion::from_repository();
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let spec = spec_of_takes(&motion, None, &defs, &builds).unwrap();
        let named = Grips::from_repository();
        // The grips name the build they were made on, and it is that
        // one.
        assert_eq!(named.build.as_deref(), Some("BRN-180 default"));
        assert_eq!(
            spec_of_takes(&motion, named.build.as_deref(), &defs, &builds),
            Some(spec.clone())
        );
        assert_eq!(
            spec_of_takes(&motion, Some("no such"), &defs, &builds),
            None
        );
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

/// Initializes the systems of the held weapons in a world, for a test:
/// a clash of their parameters would stop the game as it starts.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(give).initialize(world);
    IntoSystem::into_system(travel).initialize(world);
    IntoSystem::into_system(carry).initialize(world);
    IntoSystem::into_system(place).initialize(world);
    super::grip::check_systems(world);
    super::shoulder::check_systems(world);
    super::muzzle::check_systems(world);
    super::aim::check_systems(world);
    super::wear::check_systems(world);
    super::stuck::check_systems(world);
    super::recoil::check_systems(world);
    super::effects::check_systems(world);
}
