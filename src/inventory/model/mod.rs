/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The model of a thing put together from parts (handoff W1): one builder
//! for the world item, the cell picture, the inspector and the hands. Put
//! [`assembly`] on an entity and each part's scene is spawned under it,
//! placed where its definition says, with its moving nodes where its
//! states say.
//!
//! A [`Spec`] is what is shown: the tree of parts and the value of each
//! of their states. When it changes, only what changed is rebuilt: a part
//! that came off is despawned, one that went on is spawned, one whose
//! state changed plays the move to it. The nodes are put where the clips
//! say by this module (`defs::rig`), not by an animation player, so the
//! same arithmetic gives the box the whole fills ([`Spec::bounds`]) and
//! where its sockets and contact points are ([`Spec::places`]).

mod pose;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use bevy::{math::Affine3A, prelude::*};

use super::{
    defs::{Bounds, DefId, Definitions, Hand, Placement, Rig},
    fitting,
    instance::{ItemId, Items},
    scene::item_scene,
};

pub use pose::Moving;

/// One part of a [`Spec`].
#[derive(Clone, PartialEq, Debug)]
pub struct SpecPart {
    pub def: DefId,
    /// Its place in the list of what it is fitted to; the root has none.
    pub parent: Option<usize>,
    /// The slot of its parent it is in.
    pub slot: u8,
    pub states: Vec<u8>,
    /// The instance it shows, if it shows one.
    pub item: Option<ItemId>,
}

/// What an assembled model shows: a tree of parts, each after what it is
/// fitted to, and their states.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Spec {
    pub parts: Vec<SpecPart>,
}

/// A part of a spec in the space of its root: where its scene sits, the
/// pose of its nodes, and the nodes of it that are hidden.
#[derive(Clone, Debug)]
pub struct Placed {
    pub at: Affine3A,
    /// Where each node of its rig is, in its parent's space; nothing if
    /// its model could not be read.
    pub pose: Option<Vec<Transform>>,
    pub hidden: Vec<usize>,
}

impl Spec {
    /// An instance and all that is fitted to it, as they are now.
    pub fn of(items: &Items, defs: &Definitions, root: ItemId) -> Self {
        let ids = fitting::parts(items, defs, root);
        let parts = ids
            .iter()
            .filter_map(|id| items.get(*id))
            .map(|item| {
                let fitted = items.fitted(item.id).filter(|_| item.id != root);
                SpecPart {
                    def: item.def,
                    parent: fitted.and_then(|(parent, _)| ids.iter().position(|id| *id == parent)),
                    slot: fitted.map_or(0, |(_, slot)| slot),
                    states: item.states.clone(),
                    item: Some(item.id),
                }
            })
            .collect();
        Self { parts }
    }

    /// What tells one look from another: the parts, where each is fitted
    /// and its states. Two specs with one key are drawn alike.
    pub fn key(&self, defs: &Definitions) -> String {
        let mut key = String::new();
        for part in &self.parts {
            if !key.is_empty() {
                key.push('|');
            }
            key.push_str(&defs.get(part.def).id);
            if let Some(parent) = part.parent {
                key.push_str(&format!("@{parent}.{}", part.slot));
            }
            for state in &part.states {
                key.push_str(&format!(":{state}"));
            }
        }
        key
    }

    /// The slots from the root down to a part: what a part is known by
    /// from one spec to the next.
    fn path(&self, index: usize) -> Vec<u8> {
        let mut path = Vec::new();
        let mut at = index;
        while let Some(parent) = self.parts[at].parent {
            path.push(self.parts[at].slot);
            at = parent;
        }
        path.reverse();
        path
    }

    /// The nodes of each part that are hidden by what is fitted to it.
    fn hidden(&self, defs: &Definitions) -> Vec<Vec<usize>> {
        let mut hidden = vec![Vec::new(); self.parts.len()];
        for part in &self.parts {
            let (Some(parent), Some(def)) = (part.parent, &defs.get(part.def).part) else {
                continue;
            };
            let Some(rig) = defs.rig_of(defs.get(self.parts[parent].def)) else {
                continue;
            };
            hidden[parent].extend(def.hides.iter().filter_map(|name| rig.node(name)));
        }
        hidden
    }

    /// Where each part's scene sits in the root's space, given the pose
    /// of each part's nodes.
    fn seats(&self, defs: &Definitions, poses: &[Option<Vec<Transform>>]) -> Vec<Affine3A> {
        // A fixed place is given from the base item of a weapon: under
        // another root it is taken from that root's own.
        let origin = self
            .parts
            .first()
            .and_then(|root| defs.get(root.def).part.as_ref())
            .and_then(|part| match &part.placement {
                Placement::OnRoot(at) => Some(Vec3::from(*at)),
                Placement::OnSocket(_) => None,
            })
            .unwrap_or(Vec3::ZERO);
        let mut seats: Vec<Affine3A> = Vec::with_capacity(self.parts.len());
        for part in &self.parts {
            let placement = defs.get(part.def).part.as_ref().map(|def| &def.placement);
            let seat = match (part.parent, placement) {
                (Some(_), Some(Placement::OnRoot(at))) => {
                    Affine3A::from_translation(Vec3::from(*at) - origin)
                }
                (Some(parent), Some(Placement::OnSocket(name))) => {
                    let rig = defs.rig_of(defs.get(self.parts[parent].def));
                    let socket = rig
                        .zip(poses[parent].as_ref())
                        .and_then(|(rig, pose)| Some(rig.world(pose)[rig.node(name)?]));
                    seats[parent] * socket.unwrap_or(Affine3A::IDENTITY)
                }
                _ => Affine3A::IDENTITY,
            };
            seats.push(seat);
        }
        seats
    }

    /// Every part where it is once nothing is moving.
    pub fn places(&self, defs: &Definitions) -> Vec<Placed> {
        let poses: Vec<Option<Vec<Transform>>> = self
            .parts
            .iter()
            .map(|part| {
                let def = defs.get(part.def);
                defs.rig_of(def)
                    .map(|rig| pose::settled(rig, def, &part.states))
            })
            .collect();
        let seats = self.seats(defs, &poses);
        let hidden = self.hidden(defs);
        seats
            .into_iter()
            .zip(poses)
            .zip(hidden)
            .map(|((at, pose), hidden)| Placed { at, pose, hidden })
            .collect()
    }

    /// The box the whole fills in the root's space, once nothing is
    /// moving.
    pub fn bounds(&self, defs: &Definitions) -> Option<Bounds> {
        let mut bounds: Option<Bounds> = None;
        for (part, placed) in self.parts.iter().zip(self.places(defs)) {
            let def = defs.get(part.def);
            let own = match (defs.rig_of(def), &placed.pose) {
                (Some(rig), Some(pose)) => rig.bounds(pose, &placed.hidden),
                _ => defs.bounds(&def.models.inventory),
            };
            let Some(own) = own else {
                continue;
            };
            let here = own.moved(&placed.at);
            bounds = Some(bounds.map_or(here, |so_far| so_far.with(&here)));
        }
        bounds
    }
}

/// A contact point of an assembled thing: where a hand goes on it.
#[derive(Clone, Debug)]
pub struct Reach {
    pub name: String,
    pub hand: Hand,
    /// The part of the spec that offers it.
    pub part: usize,
    /// Its frame in the root's space (`defs::Contact`).
    pub at: Affine3A,
}

/// The contact points of a spec, once nothing is moving. Where two parts
/// offer one name, the part deeper in the tree has it (a foregrip's
/// `support` over the handguard's); of two as deep, the later.
pub fn contacts(spec: &Spec, defs: &Definitions) -> Vec<Reach> {
    let places = spec.places(defs);
    let depth = |index: usize| spec.path(index).len();
    let mut found: Vec<Reach> = Vec::new();
    for (index, part) in spec.parts.iter().enumerate() {
        let def = defs.get(part.def);
        for contact in def.contacts() {
            let node = contact.node.as_ref().and_then(|name| {
                let rig = defs.rig_of(def)?;
                Some(rig.world(places[index].pose.as_ref()?)[rig.node(name)?])
            });
            let reach = Reach {
                name: contact.name.clone(),
                hand: contact.hand,
                part: index,
                at: places[index].at
                    * node.unwrap_or(Affine3A::IDENTITY)
                    * contact.frame().compute_affine(),
            };
            match found.iter_mut().find(|other| other.name == reach.name) {
                Some(other) if depth(other.part) <= depth(index) => *other = reach,
                Some(_) => {}
                None => found.push(reach),
            }
        }
    }
    found
}

/// One part's own contact point in the root's space, once nothing is
/// moving, whatever other part offers one of the same name.
pub fn contact_of(spec: &Spec, defs: &Definitions, part: usize, name: &str) -> Option<Affine3A> {
    let def = defs.get(spec.parts.get(part)?.def);
    let contact = def.contacts().iter().find(|contact| contact.name == name)?;
    let placed = spec.places(defs).into_iter().nth(part)?;
    let node = contact.node.as_ref().and_then(|name| {
        let rig = defs.rig_of(def)?;
        Some(rig.world(placed.pose.as_ref()?)[rig.node(name)?])
    });
    Some(placed.at * node.unwrap_or(Affine3A::IDENTITY) * contact.frame().compute_affine())
}

/// Shows a spec. With `follow` it is kept as that instance is: its parts
/// as they are fitted and taken off, its states as they change.
#[derive(Component, Clone, Debug)]
pub struct Assembly {
    pub spec: Spec,
    pub follow: Option<ItemId>,
}

/// One part's scene under an [`Assembly`].
#[derive(Component, Debug)]
pub struct PartModel {
    /// Its place in the assembly's spec.
    index: usize,
    def: DefId,
    path: Vec<u8>,
    /// The entity of each node of its rig, once its scene is there.
    nodes: Vec<Option<Entity>>,
    mapped: bool,
    /// How each of its states is moving, in their order.
    moving: Vec<Moving>,
    /// Clips being played once over the states, each with its time.
    playing: Vec<(String, f32)>,
    /// Strokes of its slides, out and back: the state, the seconds it
    /// has gone and the seconds it takes.
    strokes: Vec<(u8, f32, f32)>,
    pose: Vec<Transform>,
    hidden: Vec<usize>,
    /// Its nodes are to be put where its pose says.
    dirty: bool,
    /// Where whoever holds the thing has some of its nodes, over its
    /// states and clips.
    held: Vec<HeldNode>,
}

/// A node of a part where a hand has it: what of its place is given is
/// taken, the rest is as the part's own states have it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldNode {
    /// The node, by its place in the part's rig.
    pub node: usize,
    pub translation: Option<Vec3>,
    pub rotation: Option<Quat>,
    pub scale: Option<Vec3>,
}

impl PartModel {
    /// Its place in its assembly's spec.
    #[cfg(test)]
    pub fn index(&self) -> usize {
        self.index
    }

    /// What it is a model of.
    pub fn def(&self) -> DefId {
        self.def
    }

    /// Puts some of its nodes where a hand has them, until told
    /// otherwise; with none, they go back to where its states have them.
    pub fn hold(&mut self, held: Vec<HeldNode>) {
        if self.held != held {
            self.held = held;
            self.dirty = true;
        }
    }

    /// Whether anything on it is still moving.
    pub fn busy(&self) -> bool {
        !self.playing.is_empty()
            || !self.strokes.is_empty()
            || self.moving.iter().any(|moving| moving.active)
    }

    /// Whether its scene is there and its nodes are where they are to
    /// stay: it can have its picture taken.
    pub fn settled(&self) -> bool {
        self.mapped && !self.dirty && !self.busy()
    }
}

/// Plays one of an instance's cycles (`defs::CycleDef`) on every model
/// that shows it.
#[derive(Message, Clone, Copy, Debug)]
pub struct PlayCycle {
    pub item: ItemId,
    pub cycle: u8,
}

/// The bundle that shows `spec` at `at` under its parent.
/// Throws a slide of an instance (a state whose motion is a `Slide`) out
/// to its far end and back in `seconds`, on every model that shows it,
/// without its value changing: the bolt of a shot.
#[derive(Message, Clone, Copy, Debug)]
pub struct PlayStroke {
    pub item: ItemId,
    pub state: u8,
    pub seconds: f32,
}

pub fn assembly(spec: Spec, follow: Option<ItemId>, at: Transform) -> impl Bundle {
    (Assembly { spec, follow }, at, Visibility::default())
}

/// When the models are brought in step with what they show.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModelSystems;

pub(super) fn build(app: &mut App) {
    app.add_message::<PlayCycle>()
        .add_message::<PlayStroke>()
        .add_systems(Update, systems());
}

/// The model's systems alone, for a test's app.
#[cfg(test)]
pub fn build_for_tests(app: &mut App) {
    build(app);
}

fn systems() -> bevy::ecs::schedule::ScheduleConfigs<bevy::ecs::system::ScheduleSystem> {
    (
        follow.run_if(resource_changed::<Items>),
        rebuild,
        start_cycles,
        start_strokes,
        map_nodes,
        animate,
    )
        .chain()
        .in_set(ModelSystems)
}

/// Keeps the spec of each assembly that follows an instance.
fn follow(items: Res<Items>, defs: Res<Definitions>, mut assemblies: Query<&mut Assembly>) {
    for mut assembly in &mut assemblies {
        let Some(id) = assembly.follow.filter(|id| items.get(*id).is_some()) else {
            continue;
        };
        let spec = Spec::of(&items, &defs, id);
        if assembly.spec != spec {
            assembly.spec = spec;
        }
    }
}

/// Brings the part models of each changed assembly in step with its spec.
fn rebuild(
    mut commands: Commands,
    defs: Res<Definitions>,
    assemblies: Query<(Entity, &Assembly, Option<&Children>), Changed<Assembly>>,
    mut models: Query<&mut PartModel>,
) {
    for (entity, assembly, children) in &assemblies {
        let spec = &assembly.spec;
        let hidden = spec.hidden(&defs);
        let mut kept = vec![false; spec.parts.len()];
        // What a transition of one part plays on the one it is fitted to.
        let mut partners: Vec<(usize, String)> = Vec::new();
        let mut of_index: HashMap<usize, Entity> = HashMap::new();
        for child in children.into_iter().flatten() {
            let Ok(mut model) = models.get_mut(*child) else {
                continue;
            };
            let found = (0..spec.parts.len()).find(|index| {
                !kept[*index]
                    && spec.parts[*index].def == model.def
                    && spec.path(*index) == model.path
            });
            let Some(index) = found else {
                commands.entity(*child).despawn();
                continue;
            };
            kept[index] = true;
            of_index.insert(index, *child);
            let part = &spec.parts[index];
            let def = defs.get(part.def);
            let rig = defs.rig_of(def);
            model.index = index;
            for (state, value) in part.states.iter().enumerate() {
                let Some(moving) = model.moving.get_mut(state) else {
                    continue;
                };
                if moving.to == *value {
                    continue;
                }
                let state = &def.states()[state];
                if let (Some(with), Some(parent)) = (pose::partner(state, *value), part.parent) {
                    partners.push((parent, with.to_owned()));
                }
                moving.turn_to(rig, state, *value);
                model.dirty = true;
            }
            if model.hidden != hidden[index] {
                model.hidden = hidden[index].clone();
                model.dirty = true;
            }
        }
        for (index, part) in spec.parts.iter().enumerate() {
            if kept[index] {
                continue;
            }
            let def = defs.get(part.def);
            let rig = defs.rig_of(def);
            let model = PartModel {
                index,
                def: part.def,
                path: spec.path(index),
                nodes: Vec::new(),
                mapped: false,
                moving: part.states.iter().map(|value| Moving::at(*value)).collect(),
                playing: Vec::new(),
                strokes: Vec::new(),
                pose: rig.map(Rig::rest).unwrap_or_default(),
                hidden: hidden[index].clone(),
                dirty: true,
                held: Vec::new(),
            };
            commands.spawn((
                model,
                Name::new(format!("Part {}", def.id)),
                item_scene(&def.models.inventory, Transform::IDENTITY),
                ChildOf(entity),
            ));
        }
        for (parent, clip) in partners {
            if let Some(mut model) = of_index
                .get(&parent)
                .and_then(|entity| models.get_mut(*entity).ok())
            {
                play(&mut model, clip);
            }
        }
    }
}

/// Starts a clip over a part's states, from its beginning.
fn play(model: &mut PartModel, clip: String) {
    model.playing.retain(|(playing, _)| *playing != clip);
    model.playing.push((clip, 0.0));
    model.dirty = true;
}

fn start_cycles(
    mut cycles: MessageReader<PlayCycle>,
    defs: Res<Definitions>,
    assemblies: Query<&Assembly>,
    mut models: Query<(&mut PartModel, &ChildOf)>,
) {
    for cycle in cycles.read() {
        for (mut model, parent) in &mut models {
            let shows = assemblies
                .get(parent.parent())
                .ok()
                .and_then(|assembly| assembly.spec.parts.get(model.index))
                .is_some_and(|part| part.item == Some(cycle.item));
            let clip = defs
                .get(model.def)
                .cycles()
                .get(usize::from(cycle.cycle))
                .map(|cycle| cycle.clip.clone());
            if let (true, Some(clip)) = (shows, clip) {
                play(&mut model, clip);
            }
        }
    }
}

fn start_strokes(
    mut strokes: MessageReader<PlayStroke>,
    assemblies: Query<&Assembly>,
    mut models: Query<(&mut PartModel, &ChildOf)>,
) {
    for stroke in strokes.read() {
        for (mut model, parent) in &mut models {
            let shows = assemblies
                .get(parent.parent())
                .ok()
                .and_then(|assembly| assembly.spec.parts.get(model.index))
                .is_some_and(|part| part.item == Some(stroke.item));
            if shows && stroke.seconds > 0.0 {
                model.strokes.retain(|(state, ..)| *state != stroke.state);
                model.strokes.push((stroke.state, 0.0, stroke.seconds));
                model.dirty = true;
            }
        }
    }
}

/// Finds the entity of each node of a part's rig once its scene is there.
fn map_nodes(
    defs: Res<Definitions>,
    mut models: Query<(Entity, &mut PartModel)>,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    for (entity, mut model) in &mut models {
        if model.mapped {
            continue;
        }
        let Some(rig) = defs.rig_of(defs.get(model.def)) else {
            // Nothing of it moves: there is nothing to find.
            model.mapped = true;
            continue;
        };
        let mut nodes = vec![None; rig.nodes.len()];
        let mut found = false;
        for descendant in children.iter_descendants(entity) {
            let Some(place) = names.get(descendant).ok().and_then(|name| rig.node(name)) else {
                continue;
            };
            if nodes[place].is_none() {
                nodes[place] = Some(descendant);
                found = true;
            }
        }
        if found {
            model.nodes = nodes;
            model.mapped = true;
            model.dirty = true;
        }
    }
}

/// Moves what is moving, puts each part's nodes where its pose says, and
/// seats each part on what it is fitted to.
fn animate(
    time: Res<Time>,
    defs: Res<Definitions>,
    assemblies: Query<(&Assembly, &Children)>,
    mut models: Query<(&mut PartModel, &mut Transform)>,
    mut nodes: Query<(&mut Transform, &mut Visibility), Without<PartModel>>,
) {
    let step = time.delta_secs();
    for (assembly, children) in &assemblies {
        let spec = &assembly.spec;
        let mut any = false;
        let mut poses: Vec<Option<Vec<Transform>>> = vec![None; spec.parts.len()];
        let mut entities: Vec<Option<Entity>> = vec![None; spec.parts.len()];
        for child in children {
            let Ok((mut model, _)) = models.get_mut(*child) else {
                continue;
            };
            let def = defs.get(model.def);
            let Some(rig) = defs.rig_of(def) else {
                any |= std::mem::take(&mut model.dirty);
                if let Some(seat) = entities.get_mut(model.index) {
                    *seat = Some(*child);
                }
                continue;
            };
            let model = &mut *model;
            if model.busy() {
                for (moving, state) in model.moving.iter_mut().zip(def.states()) {
                    moving.advance(rig, state, step);
                }
                model.playing.retain_mut(|(clip, seconds)| {
                    *seconds += step;
                    rig.clip(clip).is_some_and(|clip| *seconds < clip.duration)
                });
                model.strokes.retain_mut(|(_, seconds, takes)| {
                    *seconds += step;
                    *seconds < *takes
                });
                model.dirty = true;
            }
            if model.dirty {
                let mut pose = rig.rest();
                for (moving, state) in model.moving.iter().zip(def.states()) {
                    moving.apply(rig, state, &mut pose);
                }
                for (clip, seconds) in &model.playing {
                    if let Some(clip) = rig.clip(clip) {
                        clip.apply(*seconds, &mut pose);
                    }
                }
                for (state, seconds, takes) in &model.strokes {
                    let at = usize::from(*state);
                    if let (Some(moving), Some(state)) =
                        (model.moving.get(at), def.states().get(at))
                    {
                        let share = (std::f32::consts::PI * seconds / takes).sin();
                        moving.apply_stroke(rig, state, share, &mut pose);
                    }
                }
                for held in &model.held {
                    let Some(place) = pose.get_mut(held.node) else {
                        continue;
                    };
                    place.translation = held.translation.unwrap_or(place.translation);
                    place.rotation = held.rotation.unwrap_or(place.rotation);
                    place.scale = held.scale.unwrap_or(place.scale);
                }
                model.pose = pose;
                if model.mapped {
                    for (place, entity) in model.nodes.iter().enumerate() {
                        let Some((mut at, mut shown)) =
                            entity.and_then(|entity| nodes.get_mut(entity).ok())
                        else {
                            continue;
                        };
                        if *at != model.pose[place] {
                            *at = model.pose[place];
                        }
                        let wanted = if model.hidden.contains(&place) {
                            Visibility::Hidden
                        } else {
                            Visibility::Inherited
                        };
                        if *shown != wanted {
                            *shown = wanted;
                        }
                    }
                    model.dirty = false;
                }
                any = true;
            }
            if let (Some(pose), Some(seat)) =
                (poses.get_mut(model.index), entities.get_mut(model.index))
            {
                *pose = Some(model.pose.clone());
                *seat = Some(*child);
            }
        }
        if !any {
            continue;
        }
        let seats = spec.seats(&defs, &poses);
        for (seat, entity) in seats.into_iter().zip(entities) {
            let Some((_, mut at)) = entity.and_then(|entity| models.get_mut(entity).ok()) else {
                continue;
            };
            let seat = Transform::from_matrix(Mat4::from(seat));
            if *at != seat {
                *at = seat;
            }
        }
    }
}
