/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Changing what is fitted to a weapon (handoff W2): the one way a part
//! goes on, comes off or is changed for another, and the one way a part
//! of it is folded or raised. Pure rules, with no screen in them.
//!
//! An [`Edit`] is planned on a copy of the inventory ([`plan`]), checked
//! there in a fixed order, and only a plan that passes is put in the
//! place of the live inventory ([`commit`], which plans again against the
//! inventory as it then is). So a refused edit changes nothing, a part is
//! never lost, and what the Modding window previews is what a click does.

use super::{
    actions::fits_where_it_lies,
    defs::Definitions,
    fitting,
    instance::{Holder, ItemId, Items, Location},
    storage::{Grid, Ground, View, overlap},
};

/// One change to a tree of parts. A slot is named by the instance that
/// has it and its place among that instance's slots.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    /// Put a loose part on an empty slot.
    Fit {
        owner: ItemId,
        slot: u8,
        part: ItemId,
    },
    /// Take off what is on a slot, with all that is fitted to it.
    Remove { owner: ItemId, slot: u8 },
    /// Take off what is on a slot and put a loose part there instead.
    Swap {
        owner: ItemId,
        slot: u8,
        part: ItemId,
    },
    /// Put one state of an instance of the tree to a value.
    Pose { part: ItemId, state: u8, value: u8 },
}

/// Why an edit is refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The weapon or the part is not where the holder can get at it.
    OutOfReach,
    /// Nothing is there to take off.
    EmptySlot,
    /// Something is there already.
    SlotTaken,
    /// The part is not of the slot's interface.
    WrongInterface,
    /// The slot's tool is not carried: the tool's name.
    NeedsTool(String),
    /// A part of the tree would lack something it needs: its own words.
    Requires(String),
    /// The weapon would take cells that are not free where it lies.
    NoSpace,
    /// What comes off has no pocket, compartment or ground to go to.
    NowhereToPut,
    /// Not a state, or not a value of it.
    Unavailable,
}

impl Refusal {
    pub fn text(&self) -> String {
        match self {
            Self::OutOfReach => "Out of reach".to_owned(),
            Self::EmptySlot => "Empty slot".to_owned(),
            Self::SlotTaken => "Slot occupied".to_owned(),
            Self::WrongInterface => "Wrong interface".to_owned(),
            Self::NeedsTool(tool) => format!("Needs {}", tool.to_lowercase()),
            Self::Requires(reason) => reason.clone(),
            Self::NoSpace => "No space".to_owned(),
            Self::NowhereToPut => "No room for the removed part".to_owned(),
            Self::Unavailable => "Unavailable".to_owned(),
        }
    }
}

/// The inventory as an edit would leave it.
#[derive(Clone, Debug)]
pub struct Planned {
    pub items: Items,
    pub ground: Ground,
    /// The part that went on.
    pub fitted: Option<ItemId>,
    /// The part that came off, and the cell it went to.
    pub removed: Option<(ItemId, Grid, u8, u8)>,
}

/// What a committed edit did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Done {
    pub fitted: Option<ItemId>,
    /// The part that came off and where it went, as it is said.
    pub removed: Option<(ItemId, String)>,
}

/// Whether a Modding session on `root` can go on: it is there, it is the
/// root of its tree and the holder can get at it.
pub fn alive(view: &View, root: ItemId) -> bool {
    view.reach(root) && view.items.whole(root) == root
}

/// Whether `size` cells at a cell of a grid are inside it and free.
fn free_at(view: &View, grid: Grid, x: u8, y: u8, size: (u8, u8)) -> bool {
    let Some(dims) = view.dims(grid) else {
        return false;
    };
    if u16::from(x) + u16::from(size.0) > u16::from(dims.0)
        || u16::from(y) + u16::from(size.1) > u16::from(dims.1)
    {
        return false;
    }
    let wide = |r: (u8, u8, u8, u8)| {
        (
            i32::from(r.0),
            i32::from(r.1),
            i32::from(r.2),
            i32::from(r.3),
        )
    };
    !view
        .in_grid(grid)
        .into_iter()
        .any(|(_, rect)| overlap(wide((x, y, size.0, size.1)), wide(rect)))
}

/// The requirement of some part of a tree that nothing in the tree
/// provides, if there is one: its reason.
fn unmet(items: &Items, defs: &Definitions, root: ItemId) -> Option<String> {
    let tree = fitting::parts(items, defs, root);
    let part_of = |id: &ItemId| {
        items
            .get(*id)
            .and_then(|item| defs.get(item.def).part.as_ref())
    };
    let provided: Vec<&String> = tree
        .iter()
        .filter_map(part_of)
        .flat_map(|part| &part.provides)
        .collect();
    tree.iter()
        .filter_map(part_of)
        .flat_map(|part| &part.requires)
        .find(|requirement| !provided.contains(&&requirement.tag))
        .map(|requirement| requirement.reason.clone())
}

/// Works an edit of the tree at `root` out on a copy of the inventory.
/// The checks, in their order: the interface; the slot's tool and what
/// every part of the new tree requires; the cells of the weapon where it
/// lies; a place for what comes off. Nothing live is touched.
pub fn plan(view: &View, root: ItemId, edit: Edit) -> Result<Planned, Refusal> {
    let (defs, holder) = (view.defs, view.holder);
    if !alive(view, root) {
        return Err(Refusal::OutOfReach);
    }
    let mut items = view.items.clone();
    let mut ground = view.ground.clone();
    let room = |items: &Items, ground: &Ground| {
        let view = View {
            items,
            defs,
            ground,
            holder,
        };
        fits_where_it_lies(&view, root, items.footprint(defs, root))
    };
    let (owner, slot, part) = match edit {
        Edit::Pose { part, state, value } => {
            let Some(item) = items.get(part).filter(|_| items.whole(part) == root) else {
                return Err(Refusal::OutOfReach);
            };
            let values = defs
                .get(item.def)
                .states()
                .get(usize::from(state))
                .map_or(0, |state| state.values.len());
            if usize::from(value) >= values || usize::from(state) >= item.states.len() {
                return Err(Refusal::Unavailable);
            }
            if item.states[usize::from(state)] != value {
                if let Some(item) = items.get_mut(part) {
                    item.states[usize::from(state)] = value;
                }
                if !room(&items, &ground) {
                    return Err(Refusal::NoSpace);
                }
                items.moved.push((part, state, value));
            }
            return Ok(Planned {
                items,
                ground,
                fitted: None,
                removed: None,
            });
        }
        Edit::Fit { owner, slot, part } | Edit::Swap { owner, slot, part } => {
            (owner, slot, Some(part))
        }
        Edit::Remove { owner, slot } => (owner, slot, None),
    };
    let Some(onto) = items.get(owner).filter(|_| items.whole(owner) == root) else {
        return Err(Refusal::OutOfReach);
    };
    let Some(slot_def) = defs.get(onto.def).slots.get(usize::from(slot)) else {
        return Err(Refusal::WrongInterface);
    };
    let old = fitting::in_slot(&items, owner, slot);
    match (edit, old) {
        (Edit::Fit { .. }, Some(_)) => return Err(Refusal::SlotTaken),
        (Edit::Remove { .. } | Edit::Swap { .. }, None) => return Err(Refusal::EmptySlot),
        _ => {}
    }

    // The interface. The part is loose and lies in a cell of its own.
    let mut vacated = None;
    if let Some(part) = part {
        let Some(item) = items.get(part).filter(|_| view.reach(part)) else {
            return Err(Refusal::OutOfReach);
        };
        if !matches!(item.loc, Location::Cell(..) | Location::World) {
            return Err(Refusal::OutOfReach);
        }
        let fits = defs.get(item.def).part.as_ref().map(|part| &part.fits);
        if part == root || !fits.is_some_and(|fits| slot_def.accepts.contains(fits)) {
            return Err(Refusal::WrongInterface);
        }
        vacated = view.place_of(part);
    }

    // The tool.
    if let Some(tool) = &slot_def.needs_tool {
        let carried = items
            .iter()
            .any(|item| &defs.get(item.def).id == tool && items.carried(item.id, holder));
        if !carried {
            let name = defs
                .find(tool)
                .map_or_else(|| tool.clone(), |def| defs.get(def).name.clone());
            return Err(Refusal::NeedsTool(name));
        }
    }

    // The new tree.
    if let Some(old) = old {
        // Nowhere, until it is given a place below.
        let _ = fitting::remove(&mut items, old);
    }
    if let Some(part) = part {
        ground.forget(part);
        if let Some(item) = items.get_mut(part) {
            item.loc = Location::Fitted {
                parent: owner,
                slot,
            };
            item.turns = 0;
        }
    }
    if let Some(reason) = unmet(&items, defs, root) {
        return Err(Refusal::Requires(reason));
    }

    // The weapon's cells first: what comes off goes round them.
    if !room(&items, &ground) {
        return Err(Refusal::NoSpace);
    }

    // A place for what came off: the cell the new part left, the two
    // pockets, the worn pack's compartments in order, the ground.
    let mut removed = None;
    if let Some(old) = old {
        let seen = View {
            items: &items,
            defs,
            ground: &ground,
            holder,
        };
        let size = items.footprint(defs, old);
        let stows = items
            .get(old)
            .is_some_and(|item| defs.get(item.def).stows());
        let mut places = seen.pockets().to_vec();
        places.extend(seen.zones(seen.worn()));
        places.push(Grid::Ground);
        let place = vacated
            .filter(|(grid, x, y)| {
                (stows || *grid == Grid::Ground) && free_at(&seen, *grid, *x, *y, size)
            })
            .or_else(|| seen.room(old, &places, None));
        let Some((grid, x, y)) = place else {
            return Err(Refusal::NowhereToPut);
        };
        if grid == Grid::Ground {
            ground.put(old, (x, y));
            items.drops.push((old, holder));
        } else if let Some(item) = items.get_mut(old) {
            item.loc = Location::Cell(grid, x, y);
        }
        removed = Some((old, grid, x, y));
    }
    Ok(Planned {
        items,
        ground,
        fitted: part,
        removed,
    })
}

/// Does an edit: planned again on the inventory as it is now, and the
/// whole of the plan, tree and places, put in its stead or none of it.
pub fn commit(
    items: &mut Items,
    defs: &Definitions,
    ground: &mut Ground,
    holder: Holder,
    root: ItemId,
    edit: Edit,
) -> Result<Done, Refusal> {
    let planned = plan(
        &View {
            items,
            defs,
            ground,
            holder,
        },
        root,
        edit,
    )?;
    *items = planned.items;
    *ground = planned.ground;
    items.clean_quick();
    let view = View {
        items,
        defs,
        ground,
        holder,
    };
    Ok(Done {
        fitted: planned.fitted,
        removed: planned
            .removed
            .map(|(part, ..)| (part, place_name(&view, part))),
    })
}

/// Where a loose instance is, as the Modding window says it: "Pockets ·
/// Right 1", the name of the pack it is in, "Ground".
pub fn place_name(view: &View, id: ItemId) -> String {
    match view.place_of(id) {
        Some((Grid::Pocket(_, pocket), x, _)) => format!(
            "Pockets · {} {}",
            if pocket == 0 { "Left" } else { "Right" },
            x + 1
        ),
        Some((Grid::Special(..), ..)) => "Special slot".to_owned(),
        Some((Grid::Pack { item, .. }, ..)) => view
            .items
            .get(item)
            .map_or_else(String::new, |pack| view.defs.get(pack.def).label.clone()),
        Some((Grid::Ground, ..)) => "Ground".to_owned(),
        Some((Grid::Store { store, .. }, ..)) => view
            .items
            .store(store)
            .map_or_else(String::new, |found| found.name.clone()),
        None => String::new(),
    }
}

/// A loose part that could go on a slot.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Candidate {
    pub part: ItemId,
    /// Where it is.
    pub from: String,
    /// Why it cannot go on now. It is still listed.
    pub refused: Option<Refusal>,
}

/// Every loose part within reach whose interface a slot takes: what the
/// holder carries, then what is in the nearby bags that are `open`, then
/// what lies on the ground; each in the order of its grid and cell.
pub fn candidates(
    view: &View,
    open: &[ItemId],
    root: ItemId,
    owner: ItemId,
    slot: u8,
) -> Vec<Candidate> {
    let Some(slot_def) = view
        .items
        .get(owner)
        .and_then(|item| view.defs.get(item.def).slots.get(usize::from(slot)))
    else {
        return Vec::new();
    };
    let filled = fitting::in_slot(view.items, owner, slot).is_some();
    let mut found: Vec<(u8, (Grid, u8, u8), ItemId)> = view
        .items
        .iter()
        .filter(|item| item.id != root && view.reach(item.id))
        .filter(|item| {
            view.defs
                .get(item.def)
                .part
                .as_ref()
                .is_some_and(|part| slot_def.accepts.contains(&part.fits))
        })
        .filter_map(|item| {
            let (grid, x, y) = view.place_of(item.id)?;
            let rank = if view.carried(item.id) {
                0
            } else if let Some(bag) = view.items.parent(item.id) {
                if !open.contains(&bag) {
                    return None;
                }
                1
            } else {
                2
            };
            Some((rank, (grid, y, x), item.id))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .map(|(_, _, part)| {
            let edit = if filled {
                Edit::Swap { owner, slot, part }
            } else {
                Edit::Fit { owner, slot, part }
            };
            Candidate {
                part,
                from: place_name(view, part),
                refused: plan(view, root, edit).err(),
            }
        })
        .collect()
}

/// What the Modding window reads off a tree. Of the performance
/// figures, the two a bullet has (handoff W4); the other two nothing
/// computes yet.
#[derive(Clone, PartialEq, Debug)]
pub struct Readout {
    pub weight: f32,
    /// Its cells, before it is turned.
    pub size: (u8, u8),
    /// The labels of the required slots that are empty.
    pub missing: Vec<String>,
    /// The width of the group it shoots with its reference load,
    /// minutes of angle, and the speed that load leaves it at, metres a
    /// second; nothing for what has no barrel that says, or no
    /// reference load.
    pub accuracy_moa: Option<f32>,
    pub velocity_ms: Option<f32>,
}

pub fn readout(items: &Items, defs: &Definitions, root: ItemId) -> Readout {
    let figures = fitting::figures(items, defs, root);
    let load = items
        .get(root)
        .and_then(|item| defs.get(item.def).weapon.as_ref())
        .and_then(|weapon| weapon.reference_load.as_deref())
        .and_then(|id| defs.find(id))
        .and_then(|load| defs.get(load).ammo.as_ref());
    // A weapon with no barrel on it shoots nothing.
    let barrelled = figures.accuracy_moa.is_some();
    Readout {
        accuracy_moa: load
            .filter(|_| barrelled)
            .map(|load| fitting::group_moa(&figures, load.accuracy_moa)),
        velocity_ms: load
            .filter(|_| barrelled)
            .map(|load| load.velocity_ms * figures.velocity_factor),
        weight: fitting::weight(items, defs, root),
        size: fitting::footprint(items, defs, root),
        missing: fitting::missing_required(items, defs, root)
            .into_iter()
            .filter_map(|slot| {
                let owner = items.get(slot.owner)?;
                Some(
                    defs.get(owner.def).slots[usize::from(slot.slot)]
                        .label
                        .clone(),
                )
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::inventory::fitting::{Builds, assemble, footprint, parts, slots};

    const WHO: Holder = Holder(0);

    const UPPER: &str = "MOD_UPPER_BRN180_GEN3";
    const BARREL: &str = "MOD_BARREL_BRN180_556_13P9IN";
    const LONG_BARREL: &str = "MOD_BARREL_BRN180_556_16IN";
    const HANDGUARD: &str = "MOD_HGUARD_BRN180_MED";
    const LONG_HANDGUARD: &str = "MOD_HGUARD_BRN180_LONG";
    const PWS: &str = "MOD_MUZZLE_PWS_FRC_TRIAD";
    const POLONIUM: &str = "MOD_SUPP_OCL_POLONIUM";
    const GRIP: &str = "MOD_PGRIP_MAGPUL_MOE_BLK";
    const PMAG: &str = "MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK";
    const FOREGRIP: &str = "MOD_FGRIP_BCM_MOD_3_MLOK_BLK";
    const ADAPTER: &str = "MOD_STOCKADPT_SIG_1913_LPT";
    const CTR: &str = "MOD_STOCK_MAGPUL_CTR";
    const FRONT: &str = "MOD_SIGHT_MAGPUL_MBUS_PRO_FRONT";
    const REAR: &str = "MOD_SIGHT_MAGPUL_MBUS_PRO_LR_REAR";
    const WRENCHES: &str = "VEH_TOOL_WRENCH_SET";
    const PACK: &str = "GEAR_PACK_BB102";

    /// The prototype's two stand-ins (`docs/ui/gear/modding/README.md`),
    /// which the game has no models or data for: a barrel a column
    /// longer, and a handguard that needs it. Only ever made here.
    const STAND_INS: &str = r#"[
        (
            id: "MOD_BARREL_BRN180_556_16IN",
            name: "BRN-180 barrel, 5.56x45, 16 in",
            label: "16 in barrel",
            category: WeaponPart,
            description: "A test's stand-in.",
            size: (3, 1),
            weight_kg: 0.85,
            models: (inventory: "models/weapons/brn180/MOD_BARREL_BRN180_556_13P9IN.gltf#Scene0"),
            part: Some((
                fits: "brn180_barrel",
                placement: OnRoot((0.00107052, 0.0715863, -0.26152281)),
                extends: (columns: 2),
                provides: ["barrel_16in"],
            )),
            slots: [
                (id: "muzzle", label: "Muzzle", accepts: ["thread_1_2x28"]),
            ],
        ),
        (
            id: "MOD_HGUARD_BRN180_LONG",
            name: "BRN-180 handguard, long, M-LOK",
            label: "Long handguard",
            category: WeaponPart,
            description: "A test's stand-in.",
            size: (3, 1),
            weight_kg: 0.38,
            models: (inventory: "models/weapons/brn180/MOD_HGUARD_BRN180_MED.gltf#Scene0"),
            part: Some((
                fits: "brn180_handguard",
                placement: OnRoot((0.00107054, 0.064391, -0.26310288)),
                requires: [(tag: "barrel_16in", reason: "Needs 16 in barrel")],
            )),
            slots: [
                (id: "front_sight", label: "Front sight", accepts: ["rail_1913"]),
                (id: "foregrip", label: "Foregrip", accepts: ["mlok"]),
            ],
        ),
    ]"#;

    struct Bench {
        defs: Definitions,
        items: Items,
        ground: Ground,
        rifle: ItemId,
    }

    impl Bench {
        /// The default rifle lying at the top of the ground.
        fn new() -> Self {
            let defs = Definitions::from_repository_with(STAND_INS);
            let builds = Builds::from_repository(&defs);
            let build = builds
                .0
                .iter()
                .find(|build| build.name == "BRN-180 default")
                .unwrap();
            let mut items = Items::default();
            let mut ground = Ground::default();
            let rifle = assemble(&mut items, &defs, build, Location::World);
            assert!(ground.admit(&items, &defs, rifle));
            Self {
                defs,
                items,
                ground,
                rifle,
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

        /// A loose instance lying within reach.
        fn make(&mut self, id: &str) -> ItemId {
            let def = self.defs.find(id).unwrap();
            let made = self.items.create(&self.defs, def, 0, Location::World);
            assert!(self.ground.admit(&self.items, &self.defs, made), "{id}");
            made
        }

        /// A loose instance at a cell of a grid.
        fn make_at(&mut self, id: &str, grid: Grid, x: u8, y: u8) -> ItemId {
            let def = self.defs.find(id).unwrap();
            self.items
                .create(&self.defs, def, 0, Location::Cell(grid, x, y))
        }

        /// The pack, worn and empty.
        fn wear(&mut self) -> ItemId {
            let def = self.defs.find(PACK).unwrap();
            self.items.create(&self.defs, def, 0, Location::Worn(WHO))
        }

        /// The wrenches, in the worn pack's last row.
        fn tooled(&mut self) -> ItemId {
            let item = self.view().worn().unwrap_or_else(|| self.wear());
            let grid = Grid::Pack {
                item,
                compartment: 0,
            };
            self.make_at(WRENCHES, grid, 0, 4)
        }

        /// The slot of that id, wherever in the rifle's tree it is.
        fn slot(&self, id: &str) -> (ItemId, u8) {
            slots(&self.items, &self.defs, self.rifle)
                .into_iter()
                .find(|slot| {
                    let owner = self.items.get(slot.owner).unwrap();
                    self.defs.get(owner.def).slots[usize::from(slot.slot)].id == id
                })
                .map(|slot| (slot.owner, slot.slot))
                .unwrap_or_else(|| panic!("no slot {id} in the tree"))
        }

        fn on(&self, slot: &str) -> Option<ItemId> {
            let (owner, slot) = self.slot(slot);
            fitting::in_slot(&self.items, owner, slot)
        }

        /// Plans and commits: the two always agree, and a refusal leaves
        /// everything as it was.
        fn edit(&mut self, edit: Edit) -> Result<Done, Refusal> {
            let before = self.picture();
            let planned = plan(&self.view(), self.rifle, edit);
            assert_eq!(before, self.picture(), "a plan changed the inventory");
            let done = commit(
                &mut self.items,
                &self.defs,
                &mut self.ground,
                WHO,
                self.rifle,
                edit,
            );
            assert_eq!(
                planned.as_ref().err(),
                done.as_ref().err(),
                "plan and commit disagree"
            );
            if done.is_err() {
                assert_eq!(before, self.picture(), "a refused edit changed something");
            }
            self.items.drops.clear();
            self.sound();
            done
        }

        fn fit(&mut self, slot: &str, part: ItemId) -> Result<Done, Refusal> {
            let (owner, slot) = self.slot(slot);
            self.edit(Edit::Fit { owner, slot, part })
        }

        fn swap(&mut self, slot: &str, part: ItemId) -> Result<Done, Refusal> {
            let (owner, slot) = self.slot(slot);
            self.edit(Edit::Swap { owner, slot, part })
        }

        fn remove(&mut self, slot: &str) -> Result<Done, Refusal> {
            let (owner, slot) = self.slot(slot);
            self.edit(Edit::Remove { owner, slot })
        }

        fn pose(&mut self, slot: &str, state: &str, value: u8) -> Result<Done, Refusal> {
            let part = self.on(slot).unwrap();
            let def = self.defs.get(self.items.get(part).unwrap().def);
            let state = def.state(state).unwrap();
            self.edit(Edit::Pose { part, state, value })
        }

        /// Everything there is and where: for telling whether anything
        /// changed.
        fn picture(&self) -> String {
            let items: Vec<String> = self
                .items
                .iter()
                .map(|item| {
                    format!(
                        "{:?} {:?} {:?} {} {:?}",
                        item.id, item.def, item.loc, item.turns, item.states
                    )
                })
                .collect();
            format!(
                "{items:?} {:?} {:?} {:?}",
                self.ground, self.items.drops, self.items.moved
            )
        }

        fn kg(&self) -> f32 {
            self.items
                .iter()
                .map(|item| Items::weight(&self.defs, item))
                .sum()
        }

        fn size(&self) -> (u8, u8) {
            footprint(&self.items, &self.defs, self.rifle)
        }

        /// Every instance has one place, nothing overlaps and every
        /// fitted part hangs on something that exists.
        fn sound(&self) {
            let view = self.view();
            let mut grids = BTreeSet::new();
            for item in self.items.iter() {
                match item.loc {
                    Location::Fitted { parent, slot } => {
                        let onto = self.items.get(parent).expect("fitted to nothing");
                        assert!(usize::from(slot) < self.defs.get(onto.def).slots.len());
                        assert_eq!(
                            self.items
                                .fitted_to(parent)
                                .filter(|other| self.items.fitted(other.id) == Some((parent, slot)))
                                .count(),
                            1,
                            "two parts on one slot"
                        );
                    }
                    Location::World => {
                        assert!(self.ground.contains(item.id), "{:?} lies nowhere", item.id);
                        grids.insert(Grid::Ground);
                    }
                    Location::Cell(grid, ..) => {
                        grids.insert(grid);
                    }
                    Location::Worn(_)
                    | Location::Hands(_)
                    | Location::Slung(..)
                    | Location::Raised(..) => {}
                }
            }
            for grid in grids {
                let dims = view.dims(grid).unwrap();
                let held = view.in_grid(grid);
                for (at, (id, (x, y, w, h))) in held.iter().enumerate() {
                    assert!(
                        x + w <= dims.0 && y + h <= dims.1,
                        "{id:?} is outside {grid:?}"
                    );
                    for (other, (ox, oy, ow, oh)) in &held[at + 1..] {
                        let wide = |a: u8, b: u8, c: u8, d: u8| {
                            (i32::from(a), i32::from(b), i32::from(c), i32::from(d))
                        };
                        assert!(
                            !overlap(wide(*x, *y, *w, *h), wide(*ox, *oy, *ow, *oh)),
                            "{id:?} and {other:?} overlap in {grid:?}"
                        );
                    }
                }
            }
        }
    }

    /// The default rifle is the prototype's: twelve instances, five
    /// cells by two, nothing missing, foregrip and suppressor empty.
    #[test]
    fn the_default_rifle_is_the_prototypes() {
        let bench = Bench::new();
        assert_eq!(parts(&bench.items, &bench.defs, bench.rifle).len(), 12);
        assert_eq!(bench.size(), (5, 2));
        let read = readout(&bench.items, &bench.defs, bench.rifle);
        assert!(read.missing.is_empty());
        assert_eq!(read.size, (5, 2));
        assert!(bench.on("foregrip").is_none() && bench.on("suppressor").is_none());
        // The slots go by the names of the Modding window.
        let labels: Vec<String> = slots(&bench.items, &bench.defs, bench.rifle)
            .into_iter()
            .map(|slot| {
                let owner = bench.items.get(slot.owner).unwrap();
                bench.defs.get(owner.def).slots[usize::from(slot.slot)]
                    .label
                    .clone()
            })
            .collect();
        for label in [
            "Stock",
            "Adapter",
            "Rear sight",
            "Upper",
            "Handguard",
            "Front sight",
            "Muzzle",
            "Butt pad",
            "Pistol grip",
            "Magazine",
            "Foregrip",
            "Barrel",
            "Suppressor",
        ] {
            assert!(labels.iter().any(|have| have == label), "{label}");
        }
        assert_eq!(labels.len(), 13);
    }

    /// Modding follows Inspect for a weapon and for a loose part that
    /// takes parts, and for nothing else; nothing in the list fits or
    /// removes a part any more; a fitted part can only be looked at.
    #[test]
    fn the_item_menu_offers_modding() {
        use crate::inventory::actions::{ActionId, actions};
        let mut bench = Bench::new();
        let ids = |bench: &Bench, id: ItemId| -> Vec<ActionId> {
            actions(&bench.view(), id)
                .into_iter()
                .map(|action| action.id)
                .collect()
        };
        let rifle = ids(&bench, bench.rifle);
        assert_eq!(rifle[..2], [ActionId::Inspect, ActionId::Modding]);
        let labels: Vec<String> = actions(&bench.view(), bench.rifle)
            .into_iter()
            .map(|action| action.label)
            .collect();
        assert!(
            !labels
                .iter()
                .any(|label| label.contains("part") || label.contains("stock")),
            "{labels:?}"
        );
        // A loose part with slots of its own; one with none.
        let handguard = bench.make(HANDGUARD);
        assert_eq!(
            ids(&bench, handguard)[..2],
            [ActionId::Inspect, ActionId::Modding]
        );
        let foregrip = bench.make(FOREGRIP);
        assert!(!ids(&bench, foregrip).contains(&ActionId::Modding));
        let wrenches = bench.tooled();
        assert!(!ids(&bench, wrenches).contains(&ActionId::Modding));
        // Fitted, it is looked at.
        let barrel = bench.on("barrel").unwrap();
        assert_eq!(ids(&bench, barrel), [ActionId::Inspect]);
        // A loose group is edited from its own root.
        assert!(alive(&bench.view(), handguard));
        let fit = Edit::Fit {
            owner: handguard,
            slot: 1,
            part: foregrip,
        };
        commit(
            &mut bench.items,
            &bench.defs,
            &mut bench.ground,
            WHO,
            handguard,
            fit,
        )
        .unwrap();
        assert_eq!(bench.items.fitted(foregrip), Some((handguard, 1)));
        bench.sound();
    }

    /// Each refusal, with its own words, in the order of the checks.
    #[test]
    fn every_refusal_has_its_reason() {
        let mut bench = Bench::new();
        let magazine = bench.make(PMAG);
        let long_barrel = bench.make(LONG_BARREL);
        let long_guard = bench.make(LONG_HANDGUARD);
        let foregrip = bench.make(FOREGRIP);
        let triad = bench.make(PWS);

        // The interface.
        let refused = bench.swap("pistol_grip", magazine).unwrap_err();
        assert_eq!(refused, Refusal::WrongInterface);
        assert_eq!(refused.text(), "Wrong interface");
        assert_eq!(bench.fit("foregrip", triad), Err(Refusal::WrongInterface));
        // A slot that is full is not fitted to, an empty one not emptied.
        assert_eq!(bench.fit("muzzle", triad), Err(Refusal::SlotTaken));
        assert_eq!(bench.remove("foregrip"), Err(Refusal::EmptySlot));
        assert_eq!(bench.swap("foregrip", foregrip), Err(Refusal::EmptySlot));

        // The tool, to take the barrel off or to change it.
        let refused = bench.swap("barrel", long_barrel).unwrap_err();
        assert_eq!(refused.text(), "Needs wrench set");
        assert_eq!(bench.remove("barrel").unwrap_err(), refused);
        // The interface is looked at before the tool.
        assert_eq!(bench.swap("barrel", magazine), Err(Refusal::WrongInterface));

        // What a part requires of the tree.
        let refused = bench.swap("handguard", long_guard).unwrap_err();
        assert_eq!(refused, Refusal::Requires("Needs 16 in barrel".to_owned()));
        assert_eq!(refused.text(), "Needs 16 in barrel");

        // Out of reach: the part is nowhere the holder can get at.
        let cell = bench.ground.cell(foregrip).unwrap();
        bench.ground.forget(foregrip);
        let (owner, slot) = bench.slot("foregrip");
        let far = Edit::Fit {
            owner,
            slot,
            part: foregrip,
        };
        assert_eq!(
            plan(&bench.view(), bench.rifle, far).err(),
            Some(Refusal::OutOfReach)
        );
        bench.ground.put(foregrip, cell);

        // A state that is not one.
        let stock = bench.on("stock").unwrap();
        let odd = Edit::Pose {
            part: stock,
            state: 0,
            value: 9,
        };
        assert_eq!(bench.edit(odd), Err(Refusal::Unavailable));
    }

    /// The handguard that needs the long barrel is refused until it is
    /// fitted; the long barrel wants the wrenches carried, makes the rifle
    /// six columns, and is refused where the sixth is taken.
    #[test]
    fn the_long_barrel_and_its_handguard() {
        let mut bench = Bench::new();
        assert_eq!(bench.ground.cell(bench.rifle), Some((0, 0)));
        // The foregrip lies right of the rifle, in its sixth column.
        let blocker = bench.make(FOREGRIP);
        assert_eq!(bench.ground.cell(blocker), Some((5, 0)));
        let long_barrel = bench.make(LONG_BARREL);
        let long_guard = bench.make(LONG_HANDGUARD);
        bench.sound();

        assert_eq!(
            bench.swap("barrel", long_barrel),
            Err(Refusal::NeedsTool("Wrench set".to_owned()))
        );
        bench.tooled();
        let refused = bench.swap("barrel", long_barrel).unwrap_err();
        assert_eq!(refused, Refusal::NoSpace);
        assert_eq!(refused.text(), "No space");
        assert_eq!(bench.size(), (5, 2));

        bench.ground.put(blocker, (7, 10));
        assert_eq!(
            bench.swap("handguard", long_guard),
            Err(Refusal::Requires("Needs 16 in barrel".to_owned()))
        );
        let short = bench.on("barrel").unwrap();
        let triad = bench.on("muzzle").unwrap();
        let done = bench.swap("barrel", long_barrel).unwrap();
        assert_eq!(done.fitted, Some(long_barrel));
        assert_eq!(done.removed.as_ref().map(|(part, _)| *part), Some(short));
        assert_eq!(bench.size(), (6, 2));
        // The barrel that came off kept its muzzle device.
        assert_eq!(bench.items.fitted(triad).map(|(on, _)| on), Some(short));
        // The rifle grew over the cell the long barrel left, the pockets
        // are too small for a barrel: it is in the pack.
        assert!(matches!(
            bench.items.get(short).unwrap().loc,
            Location::Cell(Grid::Pack { .. }, 0, 0)
        ));
        // Now the long handguard goes on, and the long barrel cannot
        // come off from under it.
        bench.swap("handguard", long_guard).unwrap();
        assert_eq!(
            bench.swap("barrel", short),
            Err(Refusal::Requires("Needs 16 in barrel".to_owned()))
        );
        assert_eq!(
            bench.remove("barrel"),
            Err(Refusal::Requires("Needs 16 in barrel".to_owned()))
        );
    }

    /// A swap puts the part that comes off in the cell the new one left.
    #[test]
    fn a_swap_frees_its_own_cell() {
        let mut bench = Bench::new();
        // Both pockets full: the only free cell is the one the new part
        // leaves.
        let spare = bench.make_at(PWS, Grid::Pocket(WHO, 1), 0, 0);
        bench.make_at(FOREGRIP, Grid::Pocket(WHO, 0), 0, 0);
        bench.make_at(FOREGRIP, Grid::Pocket(WHO, 0), 1, 0);
        bench.make_at(FOREGRIP, Grid::Pocket(WHO, 1), 1, 0);
        let fitted = bench.on("muzzle").unwrap();
        let candidates = {
            let (owner, slot) = bench.slot("muzzle");
            candidates(&bench.view(), &[], bench.rifle, owner, slot)
        };
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].part, spare);
        assert_eq!(candidates[0].from, "Pockets · Right 1");
        assert_eq!(candidates[0].refused, None);

        let done = bench.swap("muzzle", spare).unwrap();
        assert_eq!(bench.on("muzzle"), Some(spare));
        assert_eq!(
            bench.items.get(fitted).unwrap().loc,
            Location::Cell(Grid::Pocket(WHO, 1), 0, 0)
        );
        assert_eq!(done.removed, Some((fitted, "Pockets · Right 1".to_owned())));
    }

    /// What comes off goes to a pocket, then to the worn pack, then to
    /// the ground, and is refused only when the ground is full too.
    #[test]
    fn a_removed_part_goes_to_pockets_then_pack_then_ground() {
        let mut bench = Bench::new();
        // The rear sight, one cell: the first pocket cell.
        let rear = bench.on("rear_sight").unwrap();
        let done = bench.remove("rear_sight").unwrap();
        assert_eq!(done.removed, Some((rear, "Pockets · Left 1".to_owned())));
        assert_eq!(
            bench.items.get(rear).unwrap().loc,
            Location::Cell(Grid::Pocket(WHO, 0), 0, 0)
        );
        // The pockets filled, with no pack: the ground.
        for (pocket, x) in [(0, 1), (1, 0), (1, 1)] {
            bench.make_at(FOREGRIP, Grid::Pocket(WHO, pocket), x, 0);
        }
        let front = bench.on("front_sight").unwrap();
        let done = bench.remove("front_sight").unwrap();
        assert_eq!(done.removed, Some((front, "Ground".to_owned())));
        assert_eq!(bench.items.get(front).unwrap().loc, Location::World);
        assert!(bench.ground.contains(front));
        // With a pack worn: its first free cell.
        let pack = bench.wear();
        let magazine = bench.on("magazine").unwrap();
        let done = bench.remove("magazine").unwrap();
        let label = bench.defs.get(bench.defs.find(PACK).unwrap()).label.clone();
        assert_eq!(done.removed, Some((magazine, label)));
        assert_eq!(
            bench.items.get(magazine).unwrap().loc,
            Location::Cell(
                Grid::Pack {
                    item: pack,
                    compartment: 0
                },
                0,
                0
            )
        );
        // The pack filled: the ground again.
        let grid = Grid::Pack {
            item: pack,
            compartment: 0,
        };
        let dims = bench.view().dims(grid).unwrap();
        for y in 0..dims.1 {
            for x in 0..dims.0 {
                if free_at(&bench.view(), grid, x, y, (1, 1)) {
                    bench.make_at(FOREGRIP, grid, x, y);
                }
            }
        }
        let grip = bench.on("pistol_grip").unwrap();
        let done = bench.remove("pistol_grip").unwrap();
        assert_eq!(done.removed, Some((grip, "Ground".to_owned())));
        // The ground filled as well: refused, and the part stays on.
        let small = bench.defs.find(FOREGRIP).unwrap();
        loop {
            let one = bench.items.create(&bench.defs, small, 0, Location::World);
            if !bench.ground.admit(&bench.items, &bench.defs, one) {
                bench.items.discard(one);
                break;
            }
        }
        let adapter = bench.on("stock").unwrap();
        let refused = bench.remove("stock").unwrap_err();
        assert_eq!(refused, Refusal::NowhereToPut);
        assert_eq!(refused.text(), "No room for the removed part");
        assert_eq!(bench.on("stock"), Some(adapter));
    }

    /// The upper comes off as a group with its barrel, handguard and all
    /// on them, the rifle then lacks an upper and shows none of its
    /// slots, and fitting the group again brings every child back.
    #[test]
    fn the_upper_comes_off_whole_and_goes_back_whole() {
        let mut bench = Bench::new();
        let before = parts(&bench.items, &bench.defs, bench.rifle);
        let upper = bench.on("upper").unwrap();
        let group = parts(&bench.items, &bench.defs, upper);
        assert_eq!(group.len(), 6, "upper, barrel, muzzle, handguard, sights");
        let mass = bench.kg();

        let done = bench.remove("upper").unwrap();
        assert_eq!(done.removed, Some((upper, "Ground".to_owned())));
        assert_eq!(parts(&bench.items, &bench.defs, upper), group);
        // Three columns: the upper's two and its barrel's one (W1's
        // data; the prototype's sample upper is a column longer).
        assert_eq!(footprint(&bench.items, &bench.defs, upper), (3, 1));
        assert_eq!(bench.size(), (3, 2));
        let read = readout(&bench.items, &bench.defs, bench.rifle);
        assert_eq!(read.missing, ["Upper"]);
        let left = slots(&bench.items, &bench.defs, bench.rifle);
        assert_eq!(left.len(), 6, "the slots under the upper are gone");
        assert!((bench.kg() - mass).abs() < 1e-4);

        // It is offered for its slot, from the ground.
        let (owner, slot) = bench.slot("upper");
        let offered = candidates(&bench.view(), &[], bench.rifle, owner, slot);
        assert_eq!(offered.len(), 1);
        assert_eq!(
            (offered[0].part, offered[0].from.as_str()),
            (upper, "Ground")
        );
        assert_eq!(offered[0].refused, None);

        let done = bench.fit("upper", upper).unwrap();
        assert_eq!(done.fitted, Some(upper));
        assert_eq!(parts(&bench.items, &bench.defs, bench.rifle), before);
        assert_eq!(bench.size(), (5, 2));
        assert!(
            readout(&bench.items, &bench.defs, bench.rifle)
                .missing
                .is_empty()
        );
    }

    /// The four things that move: the fold makes the rifle four columns
    /// and is refused where five are not free again, each part keeps its
    /// own state, and a change is told once.
    #[test]
    fn poses_keep_their_states_and_their_cells() {
        let mut bench = Bench::new();
        bench.pose("stock", "hinge", 1).unwrap();
        assert_eq!(bench.size(), (4, 2));
        assert_eq!(bench.items.moved.len(), 1);
        // The same value again changes and tells nothing.
        bench.pose("stock", "hinge", 1).unwrap();
        assert_eq!(bench.items.moved.len(), 1);
        bench.items.moved.clear();

        // Something in the fifth column: it does not unfold.
        let blocker = bench.make(FOREGRIP);
        bench.ground.put(blocker, (4, 0));
        assert_eq!(bench.pose("stock", "hinge", 0), Err(Refusal::NoSpace));
        assert_eq!(bench.size(), (4, 2));
        bench.ground.put(blocker, (7, 10));
        bench.pose("stock", "hinge", 0).unwrap();
        assert_eq!(bench.size(), (5, 2));

        let (owner, slot) = bench.slot("stock");
        let adapter = fitting::in_slot(&bench.items, owner, slot).unwrap();
        let stock = fitting::in_slot(&bench.items, adapter, 0).unwrap();
        let length = Edit::Pose {
            part: stock,
            state: 0,
            value: 1,
        };
        bench.edit(length).unwrap();
        bench.pose("front_sight", "leaf", 1).unwrap();
        bench.pose("rear_sight", "leaf", 1).unwrap();
        bench.pose("stock", "hinge", 1).unwrap();
        for (part, value) in [
            (stock, 1),
            (bench.on("front_sight").unwrap(), 1),
            (bench.on("rear_sight").unwrap(), 1),
            (adapter, 1),
        ] {
            assert_eq!(bench.items.get(part).unwrap().states[0], value);
        }
        assert_eq!(bench.size(), (4, 2));
    }

    /// Candidates: what is carried, then what is in an open bag nearby,
    /// then the ground; a closed bag's are not listed, and one that
    /// cannot go on stays listed with its reason.
    #[test]
    fn candidates_are_sorted_by_where_they_are() {
        let mut bench = Bench::new();
        let on_ground = bench.make(PWS);
        let in_pocket = bench.make_at(PWS, Grid::Pocket(WHO, 1), 1, 0);
        let bag = bench.make(PACK);
        let in_bag = bench.make_at(
            PWS,
            Grid::Pack {
                item: bag,
                compartment: 0,
            },
            2,
            0,
        );
        let (owner, slot) = bench.slot("muzzle");
        let listed = |bench: &Bench, open: &[ItemId]| -> Vec<(ItemId, String)> {
            candidates(&bench.view(), open, bench.rifle, owner, slot)
                .into_iter()
                .map(|candidate| (candidate.part, candidate.from))
                .collect()
        };
        assert_eq!(
            listed(&bench, &[]),
            [
                (in_pocket, "Pockets · Right 2".to_owned()),
                (on_ground, "Ground".to_owned())
            ]
        );
        let label = bench.defs.get(bench.defs.find(PACK).unwrap()).label.clone();
        assert_eq!(
            listed(&bench, &[bag]),
            [
                (in_pocket, "Pockets · Right 2".to_owned()),
                (in_bag, label),
                (on_ground, "Ground".to_owned())
            ]
        );
        // The long handguard is listed for its slot with why not.
        let long_guard = bench.make(LONG_HANDGUARD);
        let (owner, slot) = bench.slot("handguard");
        let offered = candidates(&bench.view(), &[], bench.rifle, owner, slot);
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].part, long_guard);
        assert_eq!(
            offered[0].refused,
            Some(Refusal::Requires("Needs 16 in barrel".to_owned()))
        );
        // Both sights fit either rail slot; the fitted ones are not
        // offered.
        let spare = bench.make(REAR);
        let (owner, slot) = bench.slot("front_sight");
        let offered = candidates(&bench.view(), &[], bench.rifle, owner, slot);
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].part, spare);
    }

    /// The session ends when the rifle is out of reach or is no longer
    /// the root of anything, and an edit then is refused with the tree as
    /// it was.
    #[test]
    fn out_of_reach_ends_it() {
        let mut bench = Bench::new();
        assert!(alive(&bench.view(), bench.rifle));
        let before = parts(&bench.items, &bench.defs, bench.rifle);
        let (owner, slot) = bench.slot("muzzle");
        bench.ground.forget(bench.rifle);
        assert!(!alive(&bench.view(), bench.rifle));
        let edit = Edit::Remove { owner, slot };
        assert_eq!(
            plan(&bench.view(), bench.rifle, edit).err(),
            Some(Refusal::OutOfReach)
        );
        assert_eq!(parts(&bench.items, &bench.defs, bench.rifle), before);
        // A part's own session ends when it is fitted to something.
        let bench = Bench::new();
        let upper = bench.on("upper").unwrap();
        assert!(!alive(&bench.view(), upper));
        assert!(!alive(&bench.view(), ItemId(9999)));
    }

    /// A small seeded generator: the same run every time.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) as usize) % sides
        }
    }

    /// Eight hundred random edits: nothing is lost or doubled, nothing
    /// overlaps, and the mass of everything there is stays what it was.
    #[test]
    fn eight_hundred_edits_lose_nothing() {
        let mut bench = Bench::new();
        bench.tooled();
        for id in [
            LONG_BARREL,
            LONG_HANDGUARD,
            POLONIUM,
            FOREGRIP,
            PMAG,
            GRIP,
            UPPER,
            BARREL,
            HANDGUARD,
            ADAPTER,
            CTR,
            FRONT,
        ] {
            bench.make(id);
        }
        bench.make_at(PWS, Grid::Pocket(WHO, 1), 0, 0);
        let everything: BTreeSet<ItemId> = bench.items.iter().map(|item| item.id).collect();
        let mass = bench.kg();
        let mut dice = Dice(0x00C0_FFEE);
        let (mut done, mut refused) = (0, 0);
        for _ in 0..800 {
            let all = slots(&bench.items, &bench.defs, bench.rifle);
            let at = all[dice.roll(all.len())];
            let (owner, slot) = (at.owner, at.slot);
            let loose: Vec<ItemId> = bench
                .items
                .iter()
                .filter(|item| !matches!(item.loc, Location::Fitted { .. }))
                .map(|item| item.id)
                .collect();
            let part = loose[dice.roll(loose.len())];
            let tree = parts(&bench.items, &bench.defs, bench.rifle);
            let edit = match dice.roll(5) {
                0 => Edit::Remove { owner, slot },
                1 | 2 => {
                    // Mostly something that could fit.
                    let fitting: Vec<ItemId> =
                        candidates(&bench.view(), &[], bench.rifle, owner, slot)
                            .into_iter()
                            .map(|candidate| candidate.part)
                            .collect();
                    let part = match fitting.len() {
                        0 => part,
                        n => fitting[dice.roll(n)],
                    };
                    if at.part.is_some() {
                        Edit::Swap { owner, slot, part }
                    } else {
                        Edit::Fit { owner, slot, part }
                    }
                }
                3 => Edit::Fit { owner, slot, part },
                _ => {
                    let part = tree[dice.roll(tree.len())];
                    Edit::Pose {
                        part,
                        state: dice.roll(2) as u8,
                        value: dice.roll(2) as u8,
                    }
                }
            };
            match bench.edit(edit) {
                Ok(_) => done += 1,
                Err(_) => refused += 1,
            }
            bench.items.moved.clear();
            let now: BTreeSet<ItemId> = bench.items.iter().map(|item| item.id).collect();
            assert_eq!(now, everything, "an instance was lost or made");
            assert!((bench.kg() - mass).abs() < 1e-3, "mass changed");
        }
        println!("{done} edits done, {refused} refused");
        assert!(
            done > 150 && refused > 150,
            "{done} done, {refused} refused"
        );
    }

    /// The two figures a bullet has: the default build's group with
    /// its reference load and that load's speed from its barrel; a
    /// suppressor changes neither, and a thing with no barrel has none.
    #[test]
    fn the_readout_has_accuracy_and_muzzle_velocity() {
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let mut items = Items::default();
        let rifle = assemble(&mut items, &defs, &builds.0[0], Location::World);
        let read = readout(&items, &defs, rifle);
        // 2.2 and 1.5 as squares; 948 m/s at 0.895.
        assert!(
            (read.accuracy_moa.unwrap() - 2.663).abs() < 0.01,
            "{read:?}"
        );
        assert!((read.velocity_ms.unwrap() - 848.5).abs() < 0.5, "{read:?}");
        let full = assemble(&mut items, &defs, &builds.0[1], Location::World);
        let with = readout(&items, &defs, full);
        assert_eq!(
            (with.accuracy_moa, with.velocity_ms),
            (read.accuracy_moa, read.velocity_ms)
        );
        assert!(fitting::figures(&items, &defs, full).suppressed);
        assert!(!fitting::figures(&items, &defs, rifle).suppressed);
        // A loose magazine: nothing to shoot with.
        let pmag = items.create(&defs, defs.find(PMAG).unwrap(), 0, Location::World);
        let none = readout(&items, &defs, pmag);
        assert_eq!((none.accuracy_moa, none.velocity_ms), (None, None));
    }
}
