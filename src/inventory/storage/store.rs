/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Stores: grids that belong to something that is not an item (a
//! vehicle's cargo, handoff V8). A store is a list of named compartments;
//! what is in one is an instance like any other, at a cell of
//! [`Grid::Store`]. Whoever owns the store makes it, says who has it open
//! and which of its compartments are shut, and removes it; the inventory
//! knows nothing of the owner but its id.
//!
//! A holder gets at a store only while they have it open, and has one
//! open at a time.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    super::{
        defs::{DefId, Definitions},
        instance::{Holder, ItemId, Items, Location, turned},
        placement::Reject,
    },
    Grid, first_free,
};

/// Which store: its owner's own number (a vehicle's entity).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct StoreId(pub u64);

/// One grid of a store.
#[derive(Clone, Debug, PartialEq)]
pub struct Compartment {
    /// What the screen calls it: "Bed", "Jack".
    pub name: String,
    pub size: (u8, u8),
    /// The definitions it takes; anything, while this is empty.
    pub only: Vec<DefId>,
    /// What is in it counts toward the store's limit.
    pub counted: bool,
    /// It cannot be got at now (it is under a lid that is down).
    pub shut: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Store {
    /// What the screen calls it: "UAZ-469".
    pub name: String,
    pub compartments: Vec<Compartment>,
    /// The most its counted compartments hold, kg.
    pub limit_kg: f32,
    /// Who has it open.
    open: BTreeSet<Holder>,
}

impl Store {
    pub fn new(name: impl Into<String>, limit_kg: f32, compartments: Vec<Compartment>) -> Self {
        Self {
            name: name.into(),
            compartments,
            limit_kg,
            open: BTreeSet::new(),
        }
    }

    pub fn is_open_to(&self, holder: Holder) -> bool {
        self.open.contains(&holder)
    }

    /// Everyone who has it open.
    pub fn open_to(&self) -> impl Iterator<Item = Holder> + '_ {
        self.open.iter().copied()
    }

    /// Whether a compartment takes a definition at all.
    pub fn takes(&self, compartment: u8, def: DefId) -> bool {
        self.compartments
            .get(usize::from(compartment))
            .is_some_and(|compartment| {
                compartment.only.is_empty() || compartment.only.contains(&def)
            })
    }
}

/// Every store there is, and what was said as one was shut on somebody.
#[derive(Clone, Debug, Default)]
pub struct Stores {
    stores: BTreeMap<StoreId, Store>,
    /// A store was shut on a holder and why ("Too far"), for whoever
    /// shows it to them.
    pub shut_on: Vec<(Holder, String)>,
}

impl Items {
    /// Makes a store, or replaces its description. What is in it stays.
    pub fn add_store(&mut self, id: StoreId, store: Store) {
        self.stores.stores.insert(id, store);
    }

    pub fn store(&self, id: StoreId) -> Option<&Store> {
        self.stores.stores.get(&id)
    }

    pub fn stores(&self) -> impl Iterator<Item = (StoreId, &Store)> {
        self.stores.stores.iter().map(|(id, store)| (*id, store))
    }

    /// Shuts or opens a compartment (a lid went down or up). Says
    /// whether that changed anything.
    pub fn set_shut(&mut self, id: StoreId, compartment: u8, shut: bool) -> bool {
        let Some(found) = self
            .stores
            .stores
            .get_mut(&id)
            .and_then(|store| store.compartments.get_mut(usize::from(compartment)))
        else {
            return false;
        };
        let changed = found.shut != shut;
        found.shut = shut;
        changed
    }

    /// The store a holder has open.
    pub fn store_open_to(&self, holder: Holder) -> Option<StoreId> {
        self.stores()
            .find(|(_, store)| store.is_open_to(holder))
            .map(|(id, _)| id)
    }

    /// Opens a store to a holder; any other they had open is shut.
    pub fn open_store(&mut self, holder: Holder, id: StoreId) -> bool {
        if !self.stores.stores.contains_key(&id) {
            return false;
        }
        for (other, store) in &mut self.stores.stores {
            if *other == id {
                store.open.insert(holder);
            } else {
                store.open.remove(&holder);
            }
        }
        true
    }

    /// Shuts whatever store a holder has open. With a reason it is said
    /// to them. Says whether one was open.
    pub fn close_store(&mut self, holder: Holder, why: Option<&str>) -> bool {
        let mut was_open = false;
        for store in self.stores.stores.values_mut() {
            was_open |= store.open.remove(&holder);
        }
        if was_open && let Some(why) = why {
            self.stores.shut_on.push((holder, why.to_owned()));
        }
        was_open
    }

    /// What was said to a holder as a store was shut on them, once.
    pub fn take_shut_on(&mut self, holder: Holder) -> Vec<String> {
        let (mine, rest) = std::mem::take(&mut self.stores.shut_on)
            .into_iter()
            .partition(|(to, _)| *to == holder);
        self.stores.shut_on = rest;
        mine.into_iter().map(|(_, why)| why).collect()
    }

    /// What lies in the cells of a store: not what is inside a pack
    /// there or fitted to a weapon there, which go with those.
    pub fn in_store(&self, id: StoreId) -> impl Iterator<Item = (u8, ItemId)> + '_ {
        self.iter().filter_map(move |item| match item.loc {
            Location::Cell(Grid::Store { store, compartment }, ..) if store == id => {
                Some((compartment, item.id))
            }
            _ => None,
        })
    }

    /// The store an instance is in, itself or with the pack or the
    /// weapon it is part of, and the compartment.
    pub fn stored(&self, id: ItemId) -> Option<(StoreId, u8)> {
        match self.get(self.root(id))?.loc {
            Location::Cell(Grid::Store { store, compartment }, ..) => Some((store, compartment)),
            _ => None,
        }
    }

    /// What a store's compartments hold, kg: all of them, or those that
    /// count toward its limit.
    pub fn store_weight(&self, defs: &Definitions, id: StoreId, counted: bool) -> f32 {
        let Some(store) = self.store(id) else {
            return 0.0;
        };
        self.in_store(id)
            .filter(|(compartment, _)| {
                !counted
                    || store
                        .compartments
                        .get(usize::from(*compartment))
                        .is_some_and(|compartment| compartment.counted)
            })
            .map(|(_, item)| self.loaded_weight(defs, item))
            .fold(0.0, |total, kg| total + kg)
    }

    /// Whether a compartment of a store is one that counts toward its
    /// limit.
    pub(in crate::inventory) fn counted(&self, grid: Grid) -> Option<StoreId> {
        let Grid::Store { store, compartment } = grid else {
            return None;
        };
        self.store(store)?
            .compartments
            .get(usize::from(compartment))
            .filter(|compartment| compartment.counted)
            .map(|_| store)
    }

    /// Where an instance would go in a store: the first place in
    /// `compartments`, in order, that takes it and has room for it, as
    /// it is turned or a quarter turn round. Why not, otherwise: too
    /// heavy for the store, or no room. Nothing is moved.
    pub fn place_in_store(
        &self,
        defs: &Definitions,
        id: ItemId,
        store: StoreId,
        compartments: &[u8],
    ) -> Result<(Grid, u8, u8, u8), Reject> {
        let found = self.store(store).ok_or(Reject::OutOfReach)?;
        let item = self.get(id).ok_or(Reject::OutOfReach)?;
        if matches!(item.loc, Location::Fitted { .. }) {
            return Err(Reject::Fitted);
        }
        let weight = self.loaded_weight(defs, id);
        let load = self.store_weight(defs, store, true);
        let mut heavy = false;
        for &compartment in compartments {
            let Some(data) = found.compartments.get(usize::from(compartment)) else {
                continue;
            };
            if !found.takes(compartment, item.def) {
                continue;
            }
            let grid = Grid::Store { store, compartment };
            // What is in a counted compartment of this store already
            // is in its load.
            let inside = self.stored(id).is_some_and(|(at, compartment)| {
                let from = Grid::Store {
                    store: at,
                    compartment,
                };
                self.counted(from) == Some(store)
            });
            if data.counted && !inside && load + weight > found.limit_kg + 1e-3 {
                heavy = true;
                continue;
            }
            let taken: Vec<(u8, u8, u8, u8)> = self
                .iter()
                .filter(|other| other.id != id)
                .filter_map(|other| match other.loc {
                    Location::Cell(at, x, y) if at == grid => {
                        let (w, h) = self.footprint(defs, other.id);
                        Some((x, y, w, h))
                    }
                    _ => None,
                })
                .collect();
            let size = self.size(defs, id);
            for turns in [item.turns % 4, (item.turns + 1) % 4] {
                let turned = turned(size, turns);
                if let Some((x, y)) = first_free(data.size, turned, &taken) {
                    return Ok((grid, x, y, turns));
                }
            }
        }
        Err(if heavy {
            Reject::TooHeavy
        } else {
            Reject::NoRoom
        })
    }

    /// Puts an instance into a store where [`Self::place_in_store`]
    /// finds a place for it, from wherever it is: for whoever loads a
    /// store without the screen (the interact key, a wreck's loot). The
    /// store need not be open to anyone.
    pub fn stow(
        &mut self,
        defs: &Definitions,
        id: ItemId,
        store: StoreId,
        compartments: &[u8],
    ) -> Result<Grid, Reject> {
        let (grid, x, y, turns) = self.place_in_store(defs, id, store, compartments)?;
        let item = self.get_mut(id).ok_or(Reject::OutOfReach)?;
        item.loc = Location::Cell(grid, x, y);
        item.turns = turns;
        self.clean_quick();
        Ok(grid)
    }

    /// Takes a store out of the game with all that is in it: what lies
    /// in its cells, what is inside the packs there and what is fitted
    /// to the weapons there. Says how many instances went. Nothing is
    /// dropped into the world.
    pub fn remove_store(&mut self, id: StoreId) -> usize {
        let before = self.len();
        self.empty_store(id, None);
        self.stores.stores.remove(&id);
        before - self.len()
    }

    /// Takes everything out of a store's compartments for good: all of
    /// them, or one. The store stays.
    pub fn empty_store(&mut self, id: StoreId, compartment: Option<u8>) -> usize {
        let roots: Vec<ItemId> = self
            .in_store(id)
            .filter(|(at, _)| compartment.is_none_or(|only| only == *at))
            .map(|(_, item)| item)
            .collect();
        let mut gone = 0;
        for root in roots {
            gone += self.delete_whole(root);
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        actions::{ActionId, actions, commit},
        placement::{Dest, Formation, Move, Part, Plan, Target, apply, apply_plan, plan_at},
        storage::{Ground, View},
    };

    const WHO: Holder = Holder(0);
    const BED: StoreId = StoreId(77);

    struct Bench {
        items: Items,
        defs: Definitions,
        ground: Ground,
    }

    impl Bench {
        /// A store of one 10 by 8 compartment that holds 600 kg, and a
        /// place for a jack.
        fn new() -> Self {
            let defs = Definitions::from_repository();
            let mut items = Items::default();
            let jack = defs.find("VEH_TOOL_JACK").unwrap();
            items.add_store(
                BED,
                Store::new(
                    "Jeep",
                    600.0,
                    vec![
                        Compartment {
                            name: "Cargo".to_owned(),
                            size: (10, 8),
                            only: Vec::new(),
                            counted: true,
                            shut: false,
                        },
                        Compartment {
                            name: "Jack".to_owned(),
                            size: defs.get(jack).size_in(0),
                            only: vec![jack],
                            counted: false,
                            shut: false,
                        },
                    ],
                ),
            );
            Self {
                items,
                defs,
                ground: Ground::default(),
            }
        }

        fn view(&self) -> View<'_> {
            View {
                items: &self.items,
                defs: &self.defs,
                ground: &self.ground,
                holder: WHO,
            }
        }

        /// A new instance lying within reach.
        fn lying(&mut self, id: &str) -> ItemId {
            let def = self.defs.find(id).unwrap_or_else(|| panic!("no {id}"));
            let made = self.items.create(&self.defs, def, 0, Location::World);
            assert!(self.ground.admit(&self.items, &self.defs, made), "{id}");
            made
        }

        fn drag(&mut self, id: ItemId, grid: Grid, x: i32, y: i32) -> Result<(), Reject> {
            let view = self.view();
            let (w, h) = view.items.footprint(view.defs, id);
            let group = Formation {
                parts: vec![Part {
                    id,
                    x: 0,
                    y: 0,
                    w: i32::from(w),
                    h: i32::from(h),
                    turns: view.items.get(id).map_or(0, |item| item.turns),
                }],
                turn: 0,
                split: false,
            };
            let plan = plan_at(&view, &group, Target::Grid(grid), x, y)?;
            assert!(matches!(plan, Plan::Moves { .. }));
            apply_plan(&mut self.items, &self.defs, &mut self.ground, WHO, &plan)
        }

        fn act(&mut self, id: ItemId, action: ActionId) -> Result<(), Reject> {
            commit(
                &mut self.items,
                &self.defs,
                &mut self.ground,
                WHO,
                id,
                action,
            )
        }
    }

    const CARGO: Grid = Grid::Store {
        store: BED,
        compartment: 0,
    };
    const JACK: Grid = Grid::Store {
        store: BED,
        compartment: 1,
    };

    /// A store is got at only while it is open to the holder; shut, what
    /// is in it is out of reach and nothing goes in.
    #[test]
    fn a_store_is_reached_only_while_it_is_open() {
        let mut bench = Bench::new();
        let roll = bench.lying("VEH_TOOL_WRENCH_SET");
        assert_eq!(bench.drag(roll, CARGO, 0, 0), Err(Reject::OutOfReach));
        assert!(bench.items.open_store(WHO, BED));
        assert_eq!(bench.items.store_open_to(WHO), Some(BED));
        assert_eq!(bench.drag(roll, CARGO, 2, 3), Ok(()));
        assert_eq!(
            bench.items.get(roll).unwrap().loc,
            Location::Cell(CARGO, 2, 3)
        );
        assert!(!bench.ground.contains(roll), "it left the ground");
        assert!(bench.view().reach(roll));
        assert_eq!(bench.items.stored(roll), Some((BED, 0)));
        // Not carried: it weighs on the store, not on the holder.
        assert_eq!(bench.items.carried_weight(&bench.defs, WHO), 0.0);
        assert!((bench.items.store_weight(&bench.defs, BED, true) - 3.0).abs() < 1e-4);

        assert!(bench.items.close_store(WHO, Some("Too far")));
        assert!(!bench.view().reach(roll));
        assert!(actions(&bench.view(), roll).is_empty());
        assert_eq!(bench.items.take_shut_on(WHO), vec!["Too far".to_owned()]);
        assert!(bench.items.take_shut_on(WHO).is_empty(), "said once");
        assert!(!bench.items.close_store(WHO, None), "it was shut already");
        // A lid that is down shuts one compartment and not the other.
        bench.items.open_store(WHO, BED);
        let jack = bench.lying("VEH_TOOL_JACK");
        assert!(bench.items.set_shut(BED, 1, true));
        assert_eq!(bench.drag(jack, JACK, 0, 0), Err(Reject::OutOfReach));
        assert!(bench.view().reach(roll));
        assert!(bench.items.set_shut(BED, 1, false));
        assert_eq!(bench.drag(jack, JACK, 0, 0), Ok(()));
        bench.items.set_shut(BED, 1, true);
        assert!(!bench.view().reach(jack), "under the lid");
    }

    /// Anything goes in: what is only carried in both hands, a pack with
    /// what is in it, a weapon with its parts. Each comes out again by
    /// drag, by Take and by Carry.
    #[test]
    fn a_store_holds_what_no_pack_does() {
        let mut bench = Bench::new();
        bench.items.open_store(WHO, BED);
        let wheel = bench.lying("VEH_PART_WHEEL_UAZ469");
        assert!(!bench.defs.get(bench.items.get(wheel).unwrap().def).stows());
        assert_eq!(bench.drag(wheel, CARGO, 0, 0), Ok(()));
        // Out into the hands by Carry, and back by a drag from them.
        let offered: Vec<ActionId> = actions(&bench.view(), wheel)
            .into_iter()
            .map(|action| action.id)
            .collect();
        assert_eq!(offered, vec![ActionId::Inspect, ActionId::Carry]);
        assert_eq!(bench.act(wheel, ActionId::Carry), Ok(()));
        assert_eq!(bench.items.in_hands(WHO), Some(wheel));
        assert_eq!(bench.items.store_weight(&bench.defs, BED, true), 0.0);
        assert_eq!(bench.drag(wheel, CARGO, 6, 4), Ok(()));
        assert_eq!(bench.items.in_hands(WHO), None);
        // Over the edge and onto something else it does not go.
        assert_eq!(bench.drag(wheel, CARGO, 7, 4), Err(Reject::OutsideGrid));
        let battery = bench.lying("VEH_PART_BATTERY_HEAVY");
        assert_eq!(bench.drag(battery, CARGO, 4, 5), Err(Reject::Occupied));
        assert_eq!(bench.drag(battery, CARGO, 0, 0), Ok(()));

        // A pack goes in with what it holds, and is still a pack there.
        let pack = bench.lying("GEAR_PACK_RD54");
        let gauze = bench.lying("MED_DRESS_GAUZE");
        let inside = Grid::Pack {
            item: pack,
            compartment: 0,
        };
        assert_eq!(bench.drag(gauze, inside, 0, 0), Ok(()));
        assert_eq!(bench.drag(pack, CARGO, 0, 2), Ok(()));
        assert!(bench.view().reach(gauze), "what is in a stowed pack");
        assert_eq!(bench.items.stored(gauze), Some((BED, 0)));
        let kg = bench.items.store_weight(&bench.defs, BED, true);
        let each: f32 = [wheel, battery, pack]
            .iter()
            .map(|id| bench.items.loaded_weight(&bench.defs, *id))
            .sum();
        assert!((kg - each).abs() < 1e-3, "{kg} against {each}");
        // Take: out of the store into a pocket.
        assert_eq!(bench.act(gauze, ActionId::Take), Ok(()));
        assert!(bench.items.carried(gauze, WHO));
        // And back out onto the ground by a drag.
        assert_eq!(bench.drag(pack, Grid::Ground, 0, 0), Ok(()));
        assert_eq!(bench.items.get(pack).unwrap().loc, Location::World);
        assert_eq!(bench.items.drops.last(), Some(&(pack, WHO)));
    }

    /// A place for a tool takes that tool and nothing else, and one of
    /// it.
    #[test]
    fn a_place_for_a_tool_takes_only_that_tool() {
        let mut bench = Bench::new();
        bench.items.open_store(WHO, BED);
        let (jack, other, roll) = (
            bench.lying("VEH_TOOL_JACK"),
            bench.lying("VEH_TOOL_JACK"),
            bench.lying("VEH_TOOL_WRENCH_SET"),
        );
        assert_eq!(bench.drag(roll, JACK, 0, 0), Err(Reject::WrongSlot));
        assert_eq!(bench.drag(jack, JACK, 0, 0), Ok(()));
        assert_eq!(bench.drag(other, JACK, 0, 0), Err(Reject::Occupied));
        // It does not count toward the limit.
        assert_eq!(bench.items.store_weight(&bench.defs, BED, true), 0.0);
        assert!((bench.items.store_weight(&bench.defs, BED, false) - 6.0).abs() < 1e-4);
        // By the key: the first compartment in the list that takes it.
        assert_eq!(
            bench.items.stow(&bench.defs, roll, BED, &[1, 0]),
            Ok(CARGO),
            "the jack's place does not take a wrench set"
        );
        assert_eq!(
            bench.items.stow(&bench.defs, other, BED, &[1]),
            Err(Reject::NoRoom)
        );
    }

    /// The limit holds, by drag and by the key; what is moved about
    /// inside the store is not weighed twice, and what leaves in the
    /// same move as something arrives makes room for it.
    #[test]
    fn a_store_takes_no_more_than_its_limit() {
        let mut bench = Bench::new();
        bench.items.open_store(WHO, BED);
        let stowed = |bench: &mut Bench, id: &str| {
            let item = bench.lying(id);
            let placed = bench.items.stow(&bench.defs, item, BED, &[0]);
            if placed.is_ok() {
                bench.ground.forget(item);
            }
            (item, placed)
        };
        // Three of the heaviest wheels and a lighter one: 530 kg in an
        // eight by eight block of the ten by eight cells.
        for _ in 0..3 {
            assert_eq!(stowed(&mut bench, "VEH_PART_WHEEL_URAL4320").1, Ok(CARGO));
        }
        let (lighter, placed) = stowed(&mut bench, "VEH_PART_WHEEL_GAZ66");
        assert_eq!(placed, Ok(CARGO));
        // A heavy battery, six cells by two, goes in turned: 588 kg.
        let (heavy, placed) = stowed(&mut bench, "VEH_PART_BATTERY_HEAVY");
        assert_eq!(placed, Ok(CARGO));
        assert_eq!(
            bench.items.get(heavy).unwrap().loc,
            Location::Cell(CARGO, 8, 0)
        );
        assert_eq!(bench.items.footprint(&bench.defs, heavy), (2, 6));
        let kg = bench.items.store_weight(&bench.defs, BED, true);
        assert!((kg - 588.0).abs() < 1e-3, "{kg}");
        // A light battery is 19 kg: 607 is over the 600.
        let light = bench.lying("VEH_PART_BATTERY_LIGHT");
        assert_eq!(bench.drag(light, CARGO, 8, 6), Err(Reject::TooHeavy));
        assert_eq!(
            bench.items.stow(&bench.defs, light, BED, &[0]),
            Err(Reject::TooHeavy)
        );
        assert_eq!(Reject::TooHeavy.text(), "Too heavy");
        assert_eq!(bench.items.get(light).unwrap().loc, Location::World);
        // A set of plugs is not, and moved inside the store it is
        // weighed once.
        let plugs = bench.lying("VEH_PART_PLUG_SPARK");
        assert_eq!(bench.drag(plugs, CARGO, 8, 6), Ok(()));
        assert_eq!(bench.drag(plugs, CARGO, 9, 7), Ok(()));
        // One out and one in, in one move: the 58 kg battery for the 19
        // kg one is lighter; the 80 kg wheel for a 150 kg one is not.
        let swap = |out: ItemId, into: ItemId, x: i32, y: i32| {
            [
                Move {
                    id: out,
                    to: Dest::Cell(Grid::Ground, 0, 12),
                    turns: 0,
                },
                Move {
                    id: into,
                    to: Dest::Cell(CARGO, x, y),
                    turns: 0,
                },
            ]
        };
        let fourth = bench.lying("VEH_PART_WHEEL_URAL4320");
        assert_eq!(
            apply(
                &mut bench.items,
                &bench.defs,
                &mut bench.ground,
                WHO,
                &swap(lighter, fourth, 4, 4)
            ),
            Err(Reject::TooHeavy)
        );
        assert_eq!(
            apply(
                &mut bench.items,
                &bench.defs,
                &mut bench.ground,
                WHO,
                &swap(heavy, light, 8, 0)
            ),
            Ok(())
        );
        let kg = bench.items.store_weight(&bench.defs, BED, true);
        assert!((kg - 549.3).abs() < 1e-3, "{kg}");

        // Full of cells before it is full of weight: no room.
        bench.items.empty_store(BED, None);
        assert_eq!(bench.items.store_weight(&bench.defs, BED, true), 0.0);
        let mut radiators = 0;
        let refused = loop {
            match stowed(&mut bench, "VEH_PART_RADIATOR_HEAVY").1 {
                Ok(_) => radiators += 1,
                Err(why) => break why,
            }
        };
        assert!(radiators >= 1, "one six by five radiator fits");
        assert_eq!(refused, Reject::NoRoom);
        assert_eq!(Reject::NoRoom.text(), "No room");
        assert!(bench.items.store_weight(&bench.defs, BED, true) < 100.0);
    }

    /// A store removed takes what is in it with it: the packs' contents
    /// and the weapons' parts too, and nothing is dropped.
    #[test]
    fn a_store_removed_leaks_nothing() {
        let mut bench = Bench::new();
        bench.items.open_store(WHO, BED);
        let keeps = bench.lying("VEH_TOOL_SIPHON_HOSE");
        let before = bench.items.len();
        let pack = bench.lying("GEAR_PACK_RD54");
        let gauze = bench.lying("MED_DRESS_GAUZE");
        let inside = Grid::Pack {
            item: pack,
            compartment: 0,
        };
        bench.drag(gauze, inside, 0, 0).unwrap();
        bench.drag(pack, CARGO, 0, 0).unwrap();
        let builds = crate::inventory::fitting::Builds::from_repository(&bench.defs);
        let rifle = crate::inventory::fitting::assemble(
            &mut bench.items,
            &bench.defs,
            &builds.0[0],
            Location::World,
        );
        bench.items.stow(&bench.defs, rifle, BED, &[0]).unwrap();
        let jack = bench.lying("VEH_TOOL_JACK");
        bench.drag(jack, JACK, 0, 0).unwrap();
        bench.items.drops.clear();
        let held = bench.items.len() - before;
        assert!(held > 4, "a rifle is many instances: {held}");
        assert_eq!(bench.items.remove_store(BED), held);
        assert_eq!(bench.items.len(), before);
        assert!(bench.items.get(keeps).is_some());
        assert!(bench.items.drops.is_empty() && bench.items.placed.is_empty());
        assert!(bench.items.store(BED).is_none());
        assert_eq!(bench.items.store_open_to(WHO), None);
        assert!(
            bench
                .items
                .iter()
                .all(|item| !matches!(item.loc, Location::Cell(Grid::Store { .. }, ..)))
        );
    }
}
