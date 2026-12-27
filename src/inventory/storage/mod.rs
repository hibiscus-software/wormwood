/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where things can be put: grids of cells. Each compartment is a grid of
//! its own, so a footprint can span cells but never two compartments.

use std::collections::BTreeMap;

use bevy::prelude::*;

use super::{
    defs::Definitions,
    instance::{Holder, ItemId, Items, Location},
};

pub mod quick;
pub mod store;

pub use store::{Compartment, Store, StoreId};

/// A holder has two pockets, drawn as one row of four cells.
pub const POCKETS: u8 = 2;
pub const POCKET_SIZE: (u8, u8) = (2, 1);
/// Plain single cells for now.
pub const SPECIAL_SLOTS: u8 = 3;
/// What lies within reach is shown in one grid this size.
pub const GROUND_SIZE: (u8, u8) = (8, 18);

/// One rectangle of cells.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Grid {
    Pocket(Holder, u8),
    Special(Holder, u8),
    /// A compartment of a container instance, counted in row order.
    Pack {
        item: ItemId,
        compartment: u8,
    },
    /// What lies in the world within a holder's reach.
    Ground,
    /// A compartment of a store that is not an item (a vehicle's cargo,
    /// handoff V8), counted in the store's order.
    Store {
        store: StoreId,
        compartment: u8,
    },
}

impl Grid {
    /// It takes things no pocket or pack does: a pack, with what is in
    /// it, and what is only carried in both hands.
    pub fn takes_anything(self) -> bool {
        matches!(self, Self::Ground | Self::Store { .. })
    }
}

/// The world items within a holder's reach and the Ground cell each one
/// is shown at. An item keeps its cell while it stays in reach.
#[derive(Component, Default, Clone, Debug, PartialEq)]
pub struct Ground {
    cells: BTreeMap<ItemId, (u8, u8)>,
}

impl Ground {
    pub fn contains(&self, id: ItemId) -> bool {
        self.cells.contains_key(&id)
    }

    pub fn cell(&self, id: ItemId) -> Option<(u8, u8)> {
        self.cells.get(&id).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (ItemId, (u8, u8))> + '_ {
        self.cells.iter().map(|(id, cell)| (*id, *cell))
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub(super) fn put(&mut self, id: ItemId, cell: (u8, u8)) {
        self.cells.insert(id, cell);
    }

    pub fn forget(&mut self, id: ItemId) {
        self.cells.remove(&id);
    }

    /// Takes a world item that has come into reach: the first free place
    /// in row order. Says whether there was one.
    pub fn admit(&mut self, items: &Items, defs: &Definitions, id: ItemId) -> bool {
        if self.contains(id) {
            return true;
        }
        let (w, h) = items.footprint(defs, id);
        let taken: Vec<_> = self
            .iter()
            .map(|(other, (x, y))| {
                let (w, h) = items.footprint(defs, other);
                (x, y, w, h)
            })
            .collect();
        let Some((x, y)) = first_free(GROUND_SIZE, (w, h), &taken) else {
            return false;
        };
        self.put(id, (x, y));
        true
    }

    /// Lets go of whatever is no longer in the world or no longer in
    /// `near`.
    pub fn keep(&mut self, items: &Items, near: impl Fn(ItemId) -> bool) {
        self.cells.retain(|id, _| {
            items
                .get(*id)
                .is_some_and(|item| item.loc == Location::World)
                && near(*id)
        });
    }
}

/// Whether two rectangles of cells share a cell.
pub fn overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

/// The first place in row order where `size` fits a grid of `dims` clear
/// of everything `taken` (`x, y, w, h`).
pub fn first_free(dims: (u8, u8), size: (u8, u8), taken: &[(u8, u8, u8, u8)]) -> Option<(u8, u8)> {
    let (cols, rows) = dims;
    let (w, h) = size;
    if w > cols || h > rows {
        return None;
    }
    let wide = |r: (u8, u8, u8, u8)| {
        (
            i32::from(r.0),
            i32::from(r.1),
            i32::from(r.2),
            i32::from(r.3),
        )
    };
    for y in 0..=rows - h {
        for x in 0..=cols - w {
            if !taken
                .iter()
                .any(|other| overlap(wide((x, y, w, h)), wide(*other)))
            {
                return Some((x, y));
            }
        }
    }
    None
}

/// The inventory as one holder sees it: everything a rule needs to ask.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub items: &'a Items,
    pub defs: &'a Definitions,
    pub ground: &'a Ground,
    pub holder: Holder,
}

impl View<'_> {
    /// Columns and rows of a grid, if there is such a grid.
    pub fn dims(&self, grid: Grid) -> Option<(u8, u8)> {
        match grid {
            Grid::Pocket(_, pocket) => (pocket < POCKETS).then_some(POCKET_SIZE),
            Grid::Special(_, slot) => (slot < SPECIAL_SLOTS).then_some((1, 1)),
            Grid::Pack { item, compartment } => {
                let def = self.defs.get(self.items.get(item)?.def);
                def.compartments().nth(usize::from(compartment))
            }
            Grid::Ground => Some(GROUND_SIZE),
            Grid::Store { store, compartment } => self
                .items
                .store(store)?
                .compartments
                .get(usize::from(compartment))
                .map(|compartment| compartment.size),
        }
    }

    /// The compartments of a container, in row order.
    pub fn zones(&self, container: Option<ItemId>) -> Vec<Grid> {
        let Some(item) = container else {
            return Vec::new();
        };
        let count = self
            .items
            .get(item)
            .map_or(0, |pack| self.defs.get(pack.def).compartments().count());
        (0..count as u8)
            .map(|compartment| Grid::Pack { item, compartment })
            .collect()
    }

    pub fn pockets(&self) -> [Grid; POCKETS as usize] {
        [Grid::Pocket(self.holder, 0), Grid::Pocket(self.holder, 1)]
    }

    pub fn worn(&self) -> Option<ItemId> {
        self.items.worn(self.holder).map(|pack| pack.id)
    }

    pub fn carried(&self, id: ItemId) -> bool {
        self.items.carried(id, self.holder)
    }

    pub fn is_pack(&self, id: ItemId) -> bool {
        self.items
            .get(id)
            .is_some_and(|item| self.defs.get(item.def).is_pack())
    }

    /// Whether the holder can get at an instance: it is on them, or it (or
    /// the pack it is in) lies within reach.
    pub fn reach(&self, id: ItemId) -> bool {
        if self.items.get(id).is_none() {
            return false;
        }
        let root = self.items.root(id);
        self.carried(id)
            || match self.items.get(root).map(|root| root.loc) {
                Some(Location::World) => self.ground.contains(root),
                // In a store the holder has open, and not under a lid.
                Some(Location::Cell(grid @ Grid::Store { .. }, ..)) => self.can_see(grid),
                _ => false,
            }
    }

    /// Whether the holder can put things in a grid.
    pub fn can_see(&self, grid: Grid) -> bool {
        match grid {
            Grid::Pocket(holder, _) | Grid::Special(holder, _) => {
                holder == self.holder && self.dims(grid).is_some()
            }
            Grid::Pack { item, .. } => self.reach(item) && self.dims(grid).is_some(),
            Grid::Ground => true,
            Grid::Store { store, compartment } => self.items.store(store).is_some_and(|found| {
                found.is_open_to(self.holder)
                    && found
                        .compartments
                        .get(usize::from(compartment))
                        .is_some_and(|compartment| !compartment.shut)
            }),
        }
    }

    /// The grid an instance is in and its cell there.
    pub fn place_of(&self, id: ItemId) -> Option<(Grid, u8, u8)> {
        match self.items.get(id)?.loc {
            Location::Cell(grid, x, y) => Some((grid, x, y)),
            Location::World => self.ground.cell(id).map(|(x, y)| (Grid::Ground, x, y)),
            Location::Worn(_)
            | Location::Hands(_)
            | Location::Slung(..)
            | Location::Raised(..)
            | Location::Fitted { .. } => None,
        }
    }

    /// What is in a grid: each instance with its cell and footprint.
    pub fn in_grid(&self, grid: Grid) -> Vec<(ItemId, (u8, u8, u8, u8))> {
        let rect = |id: ItemId, x: u8, y: u8| {
            let (w, h) = self.items.footprint(self.defs, id);
            (id, (x, y, w, h))
        };
        if grid == Grid::Ground {
            return self
                .ground
                .iter()
                .filter(|(id, _)| {
                    self.items
                        .get(*id)
                        .is_some_and(|item| item.loc == Location::World)
                })
                .map(|(id, (x, y))| rect(id, x, y))
                .collect();
        }
        self.items
            .iter()
            .filter_map(|item| match item.loc {
                Location::Cell(at, x, y) if at == grid => Some(rect(item.id, x, y)),
                _ => None,
            })
            .collect()
    }

    /// Cells taken in a grid.
    pub fn used(&self, grid: Grid) -> u32 {
        self.in_grid(grid)
            .iter()
            .map(|(_, (_, _, w, h))| u32::from(*w) * u32::from(*h))
            .sum()
    }

    /// The first place in `grids`, in order, where the instance fits as it
    /// is turned, leaving `ignore` out of the way. A pack only goes on the
    /// ground or into a store; into a store nothing goes that it does not
    /// take or that would put it over its limit.
    pub fn room(
        &self,
        id: ItemId,
        grids: &[Grid],
        ignore: Option<ItemId>,
    ) -> Option<(Grid, u8, u8)> {
        let size = self.items.footprint(self.defs, id);
        for &grid in grids {
            let stows = self
                .items
                .get(id)
                .is_some_and(|item| self.defs.get(item.def).stows());
            if (self.is_pack(id) || !stows) && !grid.takes_anything() {
                continue;
            }
            if let Grid::Store { store, compartment } = grid
                && self
                    .items
                    .place_in_store(self.defs, id, store, &[compartment])
                    .is_err()
            {
                continue;
            }
            let Some(dims) = self.dims(grid) else {
                continue;
            };
            let taken: Vec<_> = self
                .in_grid(grid)
                .into_iter()
                .filter(|(other, _)| *other != id && Some(*other) != ignore)
                .map(|(_, rect)| rect)
                .collect();
            if let Some((x, y)) = first_free(dims, size, &taken) {
                return Some((grid, x, y));
            }
        }
        None
    }
}
