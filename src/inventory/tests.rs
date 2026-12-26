/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of the drag-and-drop prototype (`docs/ui/gear/drag-drop/`
//! `Check.cjs`, with `placement.js`), on the prototype's own example kit:
//! footprints and rotation, the pocket seam, bag in bag, a container moved
//! with its contents, swaps, batch validation, and a seeded run of random
//! actions after which nothing is lost, doubled or overlapping. The
//! prototype's Stash does not exist in the game and is left out.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    actions::{ActionId, actions, commit},
    defs::{Carry, Category, DefId, Definitions, ItemDef, Models, Mount, Pose},
    instance::{Holder, ItemId, Items, Location},
    placement::{Formation, Plan, Reject, Target, apply_plan, formation, plan_at, rotate},
    storage::{GROUND_SIZE, Grid, Ground, View},
};

const HOLDER: Holder = Holder(0);

fn def(id: &str, category: Category, size: (u8, u8), weight_kg: f32) -> ItemDef {
    ItemDef {
        id: id.to_owned(),
        name: id.to_owned(),
        label: id.to_owned(),
        category,
        description: String::new(),
        size,
        weight_kg,
        fits: None,
        storage: Vec::new(),
        finishes: Vec::new(),
        models: Models::default(),
        detail: None,
        usage: None,
        poses: Vec::new(),
        carry: Carry::Pocket,
        hold: None,
        holds: None,
        charged: false,
        weapon: None,
        part: None,
        slots: Vec::new(),
        side_on: false,
        ammo: None,
        carton: None,
        magazine: None,
    }
}

/// The prototype's catalogue: its example pack is 48 cells at 1.65 kg.
fn catalogue() -> Definitions {
    let pack = ItemDef {
        fits: Some(Mount::Backpack),
        storage: vec![vec![(6, 6)], vec![(3, 2), (3, 2)]],
        ..def("pack", Category::Backpack, (3, 4), 1.65)
    };
    let tools = ItemDef {
        poses: vec![Pose {
            action: "Unroll".to_owned(),
            back: "Roll up".to_owned(),
            models: Models::default(),
            size: None,
        }],
        ..def("tools", Category::Tools, (3, 1), 1.46)
    };
    Definitions::new(vec![
        pack,
        def("gauze", Category::Dressing, (1, 1), 0.05),
        def("ipp", Category::Dressing, (1, 1), 0.12),
        def("can", Category::Supplies, (3, 4), 4.2),
        def("oil", Category::Supplies, (2, 2), 3.85),
        tools,
        def("plugs", Category::Supplies, (2, 1), 0.24),
    ])
}

struct Session {
    defs: Definitions,
    items: Items,
    ground: Ground,
    ids: BTreeMap<&'static str, ItemId>,
}

impl Session {
    /// The prototype's opening state, without the Stash.
    fn new() -> Self {
        let mut session = Self {
            defs: catalogue(),
            items: Items::default(),
            ground: Ground::default(),
            ids: BTreeMap::new(),
        };
        let pocket = Grid::Pocket(HOLDER, 0);
        session.add("pine", "pack", Location::Worn(HOLDER));
        session.on_ground("sand", "pack", 0, 0);
        session.add("pocket1", "gauze", Location::Cell(pocket, 0, 0));
        session.add("pocket2", "ipp", Location::Cell(pocket, 1, 0));
        session.inside("wrench", "tools", "pine", 0, 0, 0);
        session.inside("motor", "oil", "pine", 0, 0, 1);
        session.inside("kit", "plugs", "pine", 0, 3, 0);
        session.inside("med1", "ipp", "pine", 1, 0, 0);
        session.inside("med2", "gauze", "pine", 1, 1, 0);
        session.inside("bonus", "tools", "sand", 0, 0, 0);
        session.inside("roll", "gauze", "sand", 1, 0, 0);
        session.inside("packet", "ipp", "sand", 1, 1, 0);
        session.on_ground("fuel", "can", 3, 0);
        session.on_ground("part", "plugs", 6, 0);
        session.on_ground("bandage", "gauze", 6, 1);
        session.on_ground("tin", "oil", 6, 2);
        session.on_ground("aid", "ipp", 7, 1);
        session
    }

    fn add(&mut self, name: &'static str, def: &str, loc: Location) -> ItemId {
        let def = self.defs.find(def).unwrap();
        let id = self.items.create(&self.defs, def, 0, loc);
        self.ids.insert(name, id);
        id
    }

    fn on_ground(&mut self, name: &'static str, def: &str, x: u8, y: u8) {
        let id = self.add(name, def, Location::World);
        self.ground.put(id, (x, y));
    }

    fn inside(&mut self, name: &'static str, def: &str, pack: &str, compartment: u8, x: u8, y: u8) {
        let grid = self.zone(pack, compartment);
        self.add(name, def, Location::Cell(grid, x, y));
    }

    fn id(&self, name: &str) -> ItemId {
        self.ids[name]
    }

    fn zone(&self, pack: &str, compartment: u8) -> Grid {
        Grid::Pack {
            item: self.id(pack),
            compartment,
        }
    }

    fn view(&self) -> View<'_> {
        View {
            items: &self.items,
            defs: &self.defs,
            ground: &self.ground,
            holder: HOLDER,
        }
    }

    fn group(&self, names: &[&str], lead: &str, grab: (i32, i32)) -> Formation {
        let ids: Vec<_> = names.iter().map(|name| self.id(name)).collect();
        formation(&self.view(), &ids, self.id(lead), grab)
    }

    fn plan(&self, group: &Formation, target: Target, x: i32, y: i32) -> Result<Plan, Reject> {
        plan_at(&self.view(), group, target, x, y)
    }

    fn apply(&mut self, plan: &Plan) -> Result<(), Reject> {
        apply_plan(&mut self.items, &self.defs, &mut self.ground, HOLDER, plan)
    }

    fn go(&mut self, name: &str, action: ActionId) {
        let id = self.id(name);
        self.commit(id, action)
            .unwrap_or_else(|reject| panic!("{name} {action:?}: {reject:?}"));
    }

    fn commit(&mut self, id: ItemId, action: ActionId) -> Result<(), Reject> {
        commit(
            &mut self.items,
            &self.defs,
            &mut self.ground,
            HOLDER,
            id,
            action,
        )
    }

    fn blocked(&self, name: &str, action: ActionId) -> bool {
        actions(&self.view(), self.id(name))
            .iter()
            .find(|a| a.id == action)
            .is_some_and(|a| a.blocked.is_some())
    }

    fn worn(&self) -> Option<ItemId> {
        self.view().worn()
    }

    /// Cells taken in the worn pack.
    fn used_in_worn(&self) -> u32 {
        let view = self.view();
        view.zones(view.worn())
            .iter()
            .map(|zone| view.used(*zone))
            .sum()
    }

    fn contents(&self, pack: ItemId) -> Vec<ItemId> {
        self.items.inside(pack).map(|item| item.id).collect()
    }

    /// Where everything is, to tell whether anything changed.
    fn picture(&self) -> String {
        let items: Vec<_> = self
            .items
            .iter()
            .map(|item| (item.id, item.loc, item.turns, item.pose))
            .collect();
        format!("{items:?} {:?}", self.ground)
    }

    /// What must hold after anything at all: nothing lost or doubled,
    /// everything inside its grid, no cell taken twice, no bag in a bag,
    /// one pack worn at most, every shortcut on something carried.
    fn check(&self, count: usize) {
        let view = self.view();
        assert_eq!(self.items.len(), count);
        let mut touched = BTreeSet::new();
        let mut worn = 0;
        for item in self.items.iter() {
            if item.loc == Location::Worn(HOLDER) {
                assert!(view.is_pack(item.id));
                worn += 1;
                continue;
            }
            let (grid, x, y) = view.place_of(item.id).expect("every item has a cell");
            let (cols, rows) = view.dims(grid).expect("the grid exists");
            let (w, h) = self.items.footprint(&self.defs, item.id);
            assert!(x + w <= cols && y + h <= rows, "{item:?} outside {grid:?}");
            if let Some(parent) = self.items.parent(item.id) {
                assert!(view.is_pack(parent) && !view.is_pack(item.id));
            }
            for cx in x..x + w {
                for cy in y..y + h {
                    assert!(touched.insert((grid, cx, cy)), "{grid:?} {cx},{cy} twice");
                }
            }
        }
        assert!(worn <= 1);
        for slot in 0..10 {
            if let Some(id) = self.items.quick(HOLDER, slot) {
                assert!(view.carried(id));
            }
        }
    }
}

/// Four quarter turns bring a group back to where it began.
#[test]
fn four_turns_are_none() {
    let session = Session::new();
    let mut once = session.group(&["wrench"], "wrench", (1, 0));
    let same = once.clone();
    rotate(&mut once);
    assert_eq!((once.parts[0].w, once.parts[0].h), (1, 3));
    for _ in 0..3 {
        rotate(&mut once);
    }
    assert_eq!(once, same);
}

/// A box selection keeps its shape; it is refused whole where any part
/// lands on something or outside, and nothing moves until it is applied.
#[test]
fn a_group_moves_whole_or_not_at_all() {
    let mut session = Session::new();
    let before = session.picture();
    let main = Target::Grid(session.zone("pine", 0));
    let group = session.group(&["part", "bandage", "aid", "tin"], "bandage", (0, 0));
    assert_eq!(session.plan(&group, main, 0, 1), Err(Reject::Occupied));
    assert_eq!(session.plan(&group, main, 5, 0), Err(Reject::OutsideGrid));
    let proposed = session.plan(&group, main, 2, 2).expect("free space");
    assert_eq!(before, session.picture());
    session.apply(&proposed).unwrap();
    assert_eq!(session.used_in_worn(), 19);
    session.check(17);
}

/// The two pockets are drawn as one row; nothing crosses the seam.
#[test]
fn nothing_crosses_the_pocket_seam() {
    let session = Session::new();
    let kit = session.group(&["kit"], "kit", (0, 0));
    assert_eq!(
        session.plan(&kit, Target::Pockets, 1, 0),
        Err(Reject::PocketDivider)
    );
    // The second pocket is its own compartment, counted from the seam.
    let Ok(Plan::Moves { moves, .. }) = session.plan(&kit, Target::Pockets, 2, 0) else {
        panic!("two cells fit the second pocket");
    };
    assert_eq!(
        moves[0].to,
        super::placement::Dest::Cell(Grid::Pocket(HOLDER, 1), 0, 0)
    );
}

/// A picked pack carries what is in it once, and goes in no pack: not
/// itself, not another.
#[test]
fn no_bag_in_a_bag() {
    let session = Session::new();
    let group = session.group(&["pine", "kit"], "pine", (1, 1));
    assert_eq!(group.parts.len(), 1);
    let own = Target::Grid(session.zone("pine", 0));
    assert!(session.plan(&group, own, 1, 1).is_err());
    let sand = session.group(&["sand"], "sand", (0, 0));
    assert_eq!(session.plan(&sand, own, 0, 2), Err(Reject::BagInside));
    assert_eq!(
        session.plan(&sand, Target::Pockets, 2, 0),
        Err(Reject::BagInside)
    );
    let view = session.view();
    assert!(
        view.room(
            session.id("pine"),
            &view.zones(Some(session.id("sand"))),
            None
        )
        .is_none()
    );
}

/// Items picked from different grids are packed together, and a plan made
/// before the inventory changed is checked again when it is applied.
#[test]
fn a_stale_plan_is_refused() {
    let mut session = Session::new();
    let mixed = session.group(&["pocket1", "aid", "motor"], "pocket1", (0, 0));
    let plan = session
        .plan(&mixed, Target::Grid(Grid::Ground), 0, 10)
        .unwrap();
    session.apply(&plan).unwrap();
    let late = session.group(&["pocket2"], "pocket2", (0, 0));
    let late = session
        .plan(&late, Target::Grid(Grid::Ground), 6, 12)
        .unwrap();
    let first = session.group(&["med1"], "med1", (0, 0));
    let first = session
        .plan(&first, Target::Grid(Grid::Ground), 6, 12)
        .unwrap();
    session.apply(&first).unwrap();
    assert_eq!(session.apply(&late), Err(Reject::Occupied));
    assert_eq!(
        session.items.get(session.id("pocket2")).unwrap().loc,
        Location::Cell(Grid::Pocket(HOLDER, 0), 1, 0)
    );
    // What went to the ground is handed to the world to be placed.
    assert_eq!(session.items.drops.len(), 3);
    session.check(17);
}

/// Loaded packs keep their contents through a drop, a pick-up and a swap;
/// weight and capacity follow the contents; shortcuts follow the item and
/// clear when it leaves.
#[test]
fn packs_keep_their_contents() {
    let mut session = Session::new();
    let pine = session.id("pine");
    let contents = session.contents(pine);
    let weight = session.items.carried_weight(&session.defs, HOLDER);
    assert!((weight - 7.54).abs() < 1e-4, "{weight}");
    assert_eq!(session.defs.get(DefId(0)).capacity(), 48);
    assert_eq!(session.used_in_worn(), 11);
    let loaded = session.items.loaded_weight(&session.defs, pine);
    assert!((loaded - (1.65 + 1.46 + 3.85 + 0.24 + 0.12 + 0.05)).abs() < 1e-4);

    session.go("pine", ActionId::Drop);
    assert!(session.worn().is_none());
    assert!(session.blocked("fuel", ActionId::Take));
    assert_eq!(
        session.commit(session.id("fuel"), ActionId::Take),
        Err(Reject::NoSpace)
    );
    session.go("pine", ActionId::Equip);
    assert_eq!(session.contents(pine), contents);
    session.go("sand", ActionId::Equip);
    assert_eq!(session.items.get(pine).unwrap().loc, Location::World);
    assert!(session.ground.contains(pine));
    session.go("pine", ActionId::Equip);
    assert_eq!(session.contents(pine), contents);

    session.go("pocket1", ActionId::Shortcut);
    // The first key handed out is `4`.
    assert_eq!(session.items.quick(HOLDER, 3), Some(session.id("pocket1")));
    session.go("pocket1", ActionId::ToPack);
    session.go("pocket1", ActionId::ToPockets);
    assert_eq!(session.items.quick(HOLDER, 3), Some(session.id("pocket1")));
    session.go("pocket1", ActionId::Drop);
    assert_eq!(session.items.quick(HOLDER, 3), None);
    session.go("pocket1", ActionId::Take);
    session.check(17);
}

/// Something out of reach offers nothing and cannot be moved.
#[test]
fn out_of_reach_is_out_of_reach() {
    let mut session = Session::new();
    let fuel = session.id("fuel");
    session.ground.forget(fuel);
    assert!(actions(&session.view(), fuel).is_empty());
    let group = session.group(&["fuel"], "fuel", (0, 0));
    assert_eq!(
        session.plan(&group, Target::Grid(Grid::Ground), 0, 12),
        Err(Reject::OutOfReach)
    );
    // Coming back into reach it is given the first free place.
    assert!(session.ground.admit(&session.items, &session.defs, fuel));
    assert_eq!(session.ground.cell(fuel), Some((3, 0)));
    assert!(GROUND_SIZE.0 == 8);
}

/// A menu lists what the prototype lists, in its order.
#[test]
fn the_action_list_is_in_order() {
    let mut session = Session::new();
    let ids = |session: &Session, name: &str| -> Vec<ActionId> {
        actions(&session.view(), session.id(name))
            .iter()
            .map(|a| a.id)
            .collect()
    };
    use ActionId::*;
    assert_eq!(ids(&session, "pine"), [Inspect, Open, Drop]);
    assert_eq!(ids(&session, "sand"), [Inspect, Open, Equip]);
    assert_eq!(ids(&session, "wrench"), [Inspect, Pose, Drop]);
    assert_eq!(ids(&session, "bandage"), [Inspect, Take]);
    assert_eq!(ids(&session, "pocket1"), [Inspect, ToPack, Shortcut, Drop]);
    assert_eq!(ids(&session, "med1"), [Inspect, ToPockets, Shortcut, Drop]);
    let swap = &actions(&session.view(), session.id("sand"))[2];
    assert_eq!(swap.label, "Swap backpack");
    session.go("wrench", Pose);
    let roll = &actions(&session.view(), session.id("wrench"))[1];
    assert_eq!(roll.label, "Roll up");
}

/// 800 random actions, the prototype's generator and seed.
#[test]
fn random_actions_lose_nothing() {
    let mut session = Session::new();
    let count = session.items.len();
    let mut seed: u64 = 866;
    let mut steps = 0;
    for _ in 0..800 {
        let view = session.view();
        let options: Vec<(ItemId, ActionId)> = session
            .items
            .iter()
            .flat_map(|item| {
                actions(&view, item.id)
                    .into_iter()
                    .filter(|a| {
                        a.blocked.is_none()
                            && !matches!(a.id, ActionId::Inspect | ActionId::Open | ActionId::Use)
                    })
                    .map(move |a| (item.id, a.id))
            })
            .collect();
        if options.is_empty() {
            break;
        }
        seed = seed * 16807 % 2_147_483_647;
        let (id, action) = options[(seed % options.len() as u64) as usize];
        session
            .commit(id, action)
            .unwrap_or_else(|reject| panic!("{id:?} {action:?}: {reject:?}"));
        steps += 1;
        session.check(count);
    }
    assert_eq!(steps, 800);
}
