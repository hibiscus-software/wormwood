/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Item instances: one thing that exists, of some definition, somewhere.
//! [`Items`] holds every instance in the game and is the authority on
//! where each one is.

use std::collections::BTreeMap;

use bevy::prelude::*;

use super::{
    defs::{Charges, DefId, Definitions, Fluid},
    fitting,
    storage::{Grid, store::Stores},
};

/// The identity of one instance. Never reused in a session.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, serde::Deserialize)]
pub struct ItemId(pub u32);

/// Whoever carries things: the player, later anyone. On a character.
#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Holder(pub u32);

/// What is left in an item that is used up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Charge {
    None,
    Uses(u32),
    Pool(f32),
}

impl Charge {
    pub fn empty(self) -> bool {
        match self {
            Self::None => false,
            Self::Uses(left) => left == 0,
            Self::Pool(left) => left <= 0.0,
        }
    }
}

/// What is in a container: so much of one fluid.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Contents {
    pub fluid: Fluid,
    pub litres: f32,
}

/// The places a holder carries a weapon ready (handoff W3).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum WeaponSlot {
    /// On its sling, across the chest.
    Sling,
    /// Across the back.
    Back,
}

impl WeaponSlot {
    pub const ALL: [Self; 2] = [Self::Sling, Self::Back];
}

/// Where an instance is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Location {
    /// On a holder's backpack mount.
    Worn(Holder),
    /// Carried in a holder's two hands (handoff V6).
    Hands(Holder),
    /// A weapon hanging in one of a holder's weapon slots.
    Slung(Holder, WeaponSlot),
    /// A weapon up in a holder's hands. The slot it came from is still
    /// its own: it goes back there.
    Raised(Holder, WeaponSlot),
    /// At a cell (its top left one) of a grid.
    Cell(Grid, u8, u8),
    /// Lying in the world.
    World,
    /// Fitted to a slot of another instance (a part on a weapon, handoff
    /// W1): it is wherever that one is. `slot` counts the slots of the
    /// parent's definition.
    Fitted { parent: ItemId, slot: u8 },
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub id: ItemId,
    pub def: DefId,
    pub finish: u8,
    /// 0 to 100.
    pub condition: f32,
    pub charge: Charge,
    /// 0 as defined, `n` the definition's `poses[n - 1]`.
    pub pose: u8,
    /// Quarter turns clockwise.
    pub turns: u8,
    pub loc: Location,
    /// What a container holds; nothing in an empty one, or in anything
    /// else.
    pub contents: Option<Contents>,
    /// A battery's charge, 0 to 1.
    pub power: Option<f32>,
    /// The value of each of its definition's states (a stock folded, a
    /// sight raised), in their order; 0 is the model's rest pose.
    pub states: Vec<u8>,
    /// A tyre's puncture: seconds until it is flat, and flat at none.
    /// Nothing in a tyre that holds its air, or in anything else.
    pub puncture: Option<f32>,
    /// How many of it there are in the one cell: rounds of a stack. The
    /// rounds left in a carton. One for everything else.
    pub count: u16,
    /// A carton has been opened.
    pub opened: bool,
    /// The rounds in a magazine by their load, the first at the bottom:
    /// the last one in is the first one out (handoff W4).
    pub rounds: Vec<DefId>,
    /// What is in a weapon's chamber.
    pub chamber: Chamber,
    /// What the holder who last handled it knows of what is in it.
    pub known: Known,
}

/// What is in a weapon's chamber.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Chamber {
    #[default]
    Empty,
    /// A round of this load, ready.
    Live(DefId),
    /// The case of a round of this load, fired.
    Spent(DefId),
}

/// What a holder knows of a magazine's rounds, or of a weapon's
/// chamber: nothing until it is loaded or looked at by them (handoff
/// W4, step 6).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Known {
    #[default]
    Unknown,
    /// Counted, when it held this many; `since` rounds have gone from
    /// it since.
    Counted { rounds: u16, since: u16 },
}

/// Every instance there is.
#[derive(Resource, Default, Clone, Debug)]
pub struct Items {
    items: BTreeMap<ItemId, Instance>,
    next: u32,
    /// Quick Use links: the carried instance a holder's key points at.
    pub(super) quick: BTreeMap<(Holder, u8), ItemId>,
    /// Instances a holder has just put into the world, for whoever gives
    /// them a place there.
    pub drops: Vec<(ItemId, Holder)>,
    /// Instances a holder has just put down out of their hands: stood on
    /// the ground in front of them.
    pub placed: Vec<(ItemId, Holder)>,
    /// States that have just been changed: the instance, which of its
    /// states and the value it has now. For whoever tells the rest of
    /// the game (`weapon::WeaponPartMoved`).
    pub moved: Vec<(ItemId, u8, u8)>,
    /// The stores that are not items (`storage::store`).
    pub(super) stores: Stores,
}

impl Items {
    /// Makes a new instance, full and in perfect condition: one round, a
    /// full carton, an empty magazine.
    pub fn create(&mut self, defs: &Definitions, def: DefId, finish: u8, loc: Location) -> ItemId {
        let id = ItemId(self.next);
        self.next += 1;
        let charge = match defs.get(def).usage.as_ref().map(|usage| usage.charges) {
            None => Charge::None,
            Some(Charges::Uses(uses)) => Charge::Uses(uses),
            Some(Charges::Pool(pool)) => Charge::Pool(pool),
        };
        self.items.insert(
            id,
            Instance {
                id,
                def,
                finish,
                condition: 100.0,
                charge,
                pose: 0,
                turns: 0,
                loc,
                contents: None,
                power: defs.get(def).charged.then_some(1.0),
                states: vec![0; defs.get(def).states().len()],
                puncture: None,
                count: defs
                    .get(def)
                    .carton
                    .as_ref()
                    .map_or(1, |carton| carton.holds),
                opened: false,
                rounds: Vec::new(),
                chamber: Chamber::Empty,
                known: Known::Unknown,
            },
        );
        id
    }

    /// Takes an instance out of the game as it is: for something that
    /// takes it into itself whole (a part fitted to a vehicle) and gives
    /// it back with [`Items::restore`]. Nothing with things inside it or
    /// fitted to it.
    pub fn take(&mut self, id: ItemId) -> Option<Instance> {
        if self.inside(id).next().is_some() || self.fitted_to(id).next().is_some() {
            return None;
        }
        let taken = self.items.remove(&id)?;
        self.quick.retain(|_, linked| *linked != id);
        Some(taken)
    }

    /// Takes an instance out of the game for good with all that is
    /// inside it and all that is fitted to it, and to those: for a store
    /// that goes with what is in it. Says how many instances went.
    pub(super) fn delete_whole(&mut self, id: ItemId) -> usize {
        let mut going = vec![id];
        let mut at = 0;
        while let Some(&next) = going.get(at) {
            let more: Vec<ItemId> = self
                .inside(next)
                .chain(self.fitted_to(next))
                .map(|item| item.id)
                .filter(|id| !going.contains(id))
                .collect();
            going.extend(more);
            at += 1;
        }
        for id in &going {
            self.items.remove(id);
        }
        self.quick.retain(|_, linked| !going.contains(linked));
        going.len()
    }

    /// Unmakes an instance that was only just made and is nowhere yet.
    pub(super) fn discard(&mut self, id: ItemId) {
        self.items.remove(&id);
    }

    /// Puts back an instance that [`Items::take`] took, where `loc` says,
    /// with the state it has now. Refused if its identity is in use.
    pub fn restore(&mut self, mut instance: Instance, loc: Location) -> Option<ItemId> {
        if self.items.contains_key(&instance.id) {
            return None;
        }
        instance.loc = loc;
        instance.turns = 0;
        let id = instance.id;
        self.next = self.next.max(id.0 + 1);
        self.items.insert(id, instance);
        Some(id)
    }

    /// What a holder carries in both hands.
    pub fn in_hands(&self, holder: Holder) -> Option<ItemId> {
        self.iter()
            .find(|item| item.loc == Location::Hands(holder))
            .map(|item| item.id)
    }

    /// The weapon of a holder's slot, hanging there or up in the hands.
    pub fn in_slot(&self, holder: Holder, slot: WeaponSlot) -> Option<ItemId> {
        self.iter()
            .find(|item| {
                item.loc == Location::Slung(holder, slot)
                    || item.loc == Location::Raised(holder, slot)
            })
            .map(|item| item.id)
    }

    /// The weapon a holder has up in the hands, and the slot it is of.
    pub fn raised(&self, holder: Holder) -> Option<(ItemId, WeaponSlot)> {
        self.iter().find_map(|item| match item.loc {
            Location::Raised(by, slot) if by == holder => Some((item.id, slot)),
            _ => None,
        })
    }

    /// Takes the weapon of a slot up into the hands. One weapon is up at
    /// most: refused while another is, or while the slot is empty.
    /// Whether the weapon may be raised at all (it is whole, the hands
    /// are free) is for whoever asks (`player::weapon`).
    pub fn raise(&mut self, holder: Holder, slot: WeaponSlot) -> Option<ItemId> {
        if self.raised(holder).is_some() {
            return None;
        }
        let id = self.in_slot(holder, slot)?;
        self.get_mut(id)?.loc = Location::Raised(holder, slot);
        Some(id)
    }

    /// Hangs the weapon in a holder's hands back in its slot.
    pub fn sling(&mut self, holder: Holder) -> Option<(ItemId, WeaponSlot)> {
        let (id, slot) = self.raised(holder)?;
        self.get_mut(id)?.loc = Location::Slung(holder, slot);
        Some((id, slot))
    }

    /// Fills, tops up or empties a container. Refused for what is not a
    /// container, for a fluid it does not take and for more than it
    /// holds; nothing or no litres empties it.
    pub fn set_contents(
        &mut self,
        defs: &Definitions,
        id: ItemId,
        contents: Option<Contents>,
    ) -> bool {
        let Some(item) = self.items.get_mut(&id) else {
            return false;
        };
        let Some(holds) = &defs.get(item.def).holds else {
            return false;
        };
        let contents = contents.filter(|contents| contents.litres > 0.0);
        if let Some(contents) = contents
            && (holds.density(contents.fluid).is_none() || contents.litres > holds.litres + 1e-4)
        {
            return false;
        }
        item.contents = contents;
        true
    }

    /// Sets a battery's charge, 0 to 1. Nothing else has one.
    pub fn set_power(&mut self, id: ItemId, power: f32) -> bool {
        match self.items.get_mut(&id) {
            Some(item) if item.power.is_some() => {
                item.power = Some(power.clamp(0.0, 1.0));
                true
            }
            _ => false,
        }
    }

    /// Makes a stack of rounds as large as a cell holds (the spawn
    /// panel's). Nothing else is changed.
    pub fn fill_stack(&mut self, defs: &Definitions, id: ItemId) {
        if let Some(item) = self.items.get_mut(&id)
            && let Some(ammo) = &defs.get(item.def).ammo
        {
            item.count = ammo.stack;
        }
    }

    /// Fills a magazine with so many rounds of one load, counted (the
    /// spawn panel's): what is in it before is replaced.
    pub fn fill_magazine(&mut self, id: ItemId, load: DefId, rounds: u16) {
        if let Some(item) = self.items.get_mut(&id) {
            item.rounds = vec![load; usize::from(rounds)];
            item.known = Known::Counted { rounds, since: 0 };
        }
    }

    /// Puts something in a weapon's chamber, or nothing.
    pub fn set_chamber(&mut self, weapon: ItemId, chamber: Chamber) {
        if let Some(item) = self.items.get_mut(&weapon) {
            item.chamber = chamber;
        }
    }

    /// Lets an action work on a magazine's rounds (the top one last).
    /// Whoever counted the magazine has not counted what leaves it so:
    /// each round that goes is one more they have lost count of.
    pub fn feed<R>(
        &mut self,
        magazine: ItemId,
        work: impl FnOnce(&mut Vec<DefId>) -> R,
    ) -> Option<R> {
        let item = self.items.get_mut(&magazine)?;
        let before = item.rounds.len();
        let done = work(&mut item.rounds);
        let gone = before.saturating_sub(item.rounds.len()) as u16;
        if let Known::Counted { rounds, since } = item.known {
            item.known = Known::Counted {
                rounds,
                since: since.saturating_add(gone),
            };
        }
        Some(done)
    }

    /// So many more rounds have gone through a weapon since its holder
    /// last saw into its chamber.
    pub fn forget(&mut self, id: ItemId, gone: u16) {
        if let Some(item) = self.items.get_mut(&id)
            && let Known::Counted { rounds, since } = item.known
        {
            item.known = Known::Counted {
                rounds,
                since: since.saturating_add(gone),
            };
        }
    }

    /// What its holder knows of what is in it (a magazine's rounds, a
    /// weapon's chamber).
    pub fn set_known(&mut self, id: ItemId, known: Known) {
        if let Some(item) = self.items.get_mut(&id) {
            item.known = known;
        }
    }

    /// Sets an instance's condition, 0 to 100.
    pub fn set_condition(&mut self, id: ItemId, condition: f32) {
        if let Some(item) = self.items.get_mut(&id) {
            item.condition = condition.clamp(0.0, 100.0);
        }
    }

    /// An instance's own weight with what it is filled with, without
    /// what is stored inside it.
    pub fn weight(defs: &Definitions, item: &Instance) -> f32 {
        let def = defs.get(item.def);
        let filled = match (&def.holds, item.contents) {
            (Some(holds), Some(contents)) => {
                contents.litres * holds.density(contents.fluid).unwrap_or(1.0)
            }
            _ => 0.0,
        };
        // A stack weighs as many rounds as it has; a carton, a magazine
        // and a chamber what is in them besides.
        let round = |load: DefId| defs.get(load).weight_kg;
        let own = match &def.ammo {
            Some(_) => def.weight_kg * f32::from(item.count),
            None => def.weight_kg,
        };
        let boxed = def
            .carton
            .as_ref()
            .and_then(|carton| defs.find(&carton.round))
            .map_or(0.0, |load| round(load) * f32::from(item.count));
        let loaded: f32 = item.rounds.iter().map(|load| round(*load)).sum();
        let chambered = match item.chamber {
            Chamber::Live(load) => round(load),
            // A fired case is about half a round.
            Chamber::Spent(load) => round(load) * 0.5,
            Chamber::Empty => 0.0,
        };
        own + filled + boxed + loaded + chambered
    }

    pub fn get(&self, id: ItemId) -> Option<&Instance> {
        self.items.get(&id)
    }

    pub(super) fn get_mut(&mut self, id: ItemId) -> Option<&mut Instance> {
        self.items.get_mut(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Instance> {
        self.items.values()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Takes an emptied item out of the game. Only use does this, and only
    /// to something that holds nothing: a move or a drop never deletes.
    pub fn remove_spent(&mut self, id: ItemId) -> bool {
        let spent = self.get(id).is_some_and(|item| item.charge.empty())
            && self.inside(id).next().is_none();
        if spent {
            self.items.remove(&id);
            self.quick.retain(|_, linked| *linked != id);
        }
        spent
    }

    /// Spends from an item: one use, or so much of its pool. Says what is
    /// left.
    pub fn spend(&mut self, id: ItemId, pool: f32) -> Option<Charge> {
        let item = self.items.get_mut(&id)?;
        item.charge = match item.charge {
            Charge::None => Charge::None,
            Charge::Uses(left) => Charge::Uses(left.saturating_sub(1)),
            Charge::Pool(left) => Charge::Pool((left - pool).max(0.0)),
        };
        Some(item.charge)
    }

    /// The container an instance is inside, if it is in one.
    pub fn parent(&self, id: ItemId) -> Option<ItemId> {
        match self.get(id)?.loc {
            Location::Cell(Grid::Pack { item, .. }, ..) => Some(item),
            _ => None,
        }
    }

    /// The instance itself, or what it is part of, or the container that
    /// is inside: the one thing that has a place of its own.
    pub fn root(&self, id: ItemId) -> ItemId {
        let whole = self.whole(id);
        self.parent(whole).unwrap_or(whole)
    }

    /// The instance and the slot of it that an instance is fitted to.
    pub fn fitted(&self, id: ItemId) -> Option<(ItemId, u8)> {
        match self.get(id)?.loc {
            Location::Fitted { parent, slot } => Some((parent, slot)),
            _ => None,
        }
    }

    /// The instance itself, or the one at the root of the tree of parts
    /// it is fitted into.
    pub fn whole(&self, id: ItemId) -> ItemId {
        let mut at = id;
        // A tree is never deeper than there are instances.
        for _ in 0..self.items.len() {
            match self.fitted(at) {
                Some((parent, _)) => at = parent,
                None => break,
            }
        }
        at
    }

    /// What is fitted to an instance, in no order.
    pub fn fitted_to(&self, parent: ItemId) -> impl Iterator<Item = &Instance> {
        self.iter().filter(
            move |item| matches!(item.loc, Location::Fitted { parent: to, .. } if to == parent),
        )
    }

    /// What a container holds.
    pub fn inside(&self, container: ItemId) -> impl Iterator<Item = &Instance> {
        self.iter().filter(move |item| {
            matches!(item.loc, Location::Cell(Grid::Pack { item, .. }, ..) if item == container)
        })
    }

    /// The pack a holder wears.
    pub fn worn(&self, holder: Holder) -> Option<&Instance> {
        self.iter().find(|item| item.loc == Location::Worn(holder))
    }

    /// Whether a holder has the instance on them: worn, in their hands,
    /// in a weapon slot, in a pocket or a special slot, or inside the
    /// pack they wear.
    pub fn carried(&self, id: ItemId, holder: Holder) -> bool {
        match self.get(self.root(id)).map(|root| root.loc) {
            Some(
                Location::Worn(by)
                | Location::Hands(by)
                | Location::Slung(by, _)
                | Location::Raised(by, _),
            ) => by == holder,
            Some(Location::Cell(Grid::Pocket(by, _) | Grid::Special(by, _), ..)) => by == holder,
            _ => false,
        }
    }

    /// An instance's weight with all it holds and all that is fitted to
    /// it.
    pub fn loaded_weight(&self, defs: &Definitions, id: ItemId) -> f32 {
        fitting::weight(self, defs, id)
            + self
                .inside(id)
                .map(|item| fitting::weight(self, defs, item.id))
                .sum::<f32>()
    }

    /// Everything a holder has on them, in kilograms.
    pub fn carried_weight(&self, defs: &Definitions, holder: Holder) -> f32 {
        self.iter()
            .filter(|item| self.carried(item.id, holder))
            .map(|item| Self::weight(defs, item))
            // An empty sum of floats is -0.0, which prints with its sign.
            .fold(0.0, |total, kg| total + kg)
    }

    /// The cells an instance takes as it is posed, before it is turned:
    /// for what is put together from parts, the cells of the whole.
    pub fn size(&self, defs: &Definitions, id: ItemId) -> (u8, u8) {
        self.get(id).map_or((1, 1), |item| {
            let def = defs.get(item.def);
            if def.assembles() {
                fitting::footprint(self, defs, id)
            } else {
                def.size_in(item.pose)
            }
        })
    }

    /// The cells an instance takes as it is posed and turned.
    pub fn footprint(&self, defs: &Definitions, id: ItemId) -> (u8, u8) {
        let turns = self.get(id).map_or(0, |item| item.turns);
        turned(self.size(defs, id), turns)
    }
}

/// A size after so many quarter turns.
pub fn turned(size: (u8, u8), turns: u8) -> (u8, u8) {
    if turns % 2 == 1 {
        (size.1, size.0)
    } else {
        size
    }
}
