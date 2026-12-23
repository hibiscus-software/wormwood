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
    defs::{Charges, DefId, Definitions},
    storage::Grid,
};

/// The identity of one instance. Never reused in a session.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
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

/// Where an instance is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Location {
    /// On a holder's backpack mount.
    Worn(Holder),
    /// At a cell (its top left one) of a grid.
    Cell(Grid, u8, u8),
    /// Lying in the world.
    World,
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
}

/// Every instance there is.
#[derive(Resource, Default, Debug)]
pub struct Items {
    items: BTreeMap<ItemId, Instance>,
    next: u32,
    /// Quick Use links: the carried instance a holder's key points at.
    pub(super) quick: BTreeMap<(Holder, u8), ItemId>,
    /// Instances a holder has just put into the world, for whoever gives
    /// them a place there.
    pub drops: Vec<(ItemId, Holder)>,
}

impl Items {
    /// Makes a new instance, full and in perfect condition.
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
            },
        );
        id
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

    /// The instance itself, or the container it is inside.
    pub fn root(&self, id: ItemId) -> ItemId {
        self.parent(id).unwrap_or(id)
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

    /// Whether a holder has the instance on them: worn, in a pocket or a
    /// special slot, or inside the pack they wear.
    pub fn carried(&self, id: ItemId, holder: Holder) -> bool {
        match self.get(self.root(id)).map(|root| root.loc) {
            Some(Location::Worn(by)) => by == holder,
            Some(Location::Cell(Grid::Pocket(by, _) | Grid::Special(by, _), ..)) => by == holder,
            _ => false,
        }
    }

    /// An instance's weight with all it holds.
    pub fn loaded_weight(&self, defs: &Definitions, id: ItemId) -> f32 {
        let own = self
            .get(id)
            .map_or(0.0, |item| defs.get(item.def).weight_kg);
        own + self
            .inside(id)
            .map(|item| defs.get(item.def).weight_kg)
            .sum::<f32>()
    }

    /// Everything a holder has on them, in kilograms.
    pub fn carried_weight(&self, defs: &Definitions, holder: Holder) -> f32 {
        self.iter()
            .filter(|item| self.carried(item.id, holder))
            .map(|item| defs.get(item.def).weight_kg)
            // An empty sum of floats is -0.0, which prints with its sign.
            .fold(0.0, |total, kg| total + kg)
    }

    /// The cells an instance takes as it is posed and turned.
    pub fn footprint(&self, defs: &Definitions, id: ItemId) -> (u8, u8) {
        self.get(id).map_or((1, 1), |item| {
            turned(defs.get(item.def).size_in(item.pose), item.turns)
        })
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
