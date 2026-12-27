/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Moving things. A move is a batch: instances, where each goes and how
//! each is turned. The whole batch is checked, and checked again when it
//! is applied; it is applied only if every placement passes, so nothing is
//! ever lost, doubled or laid over something else.
//!
//! The geometry of a drag (a group of picked items, turned about the
//! grabbed cell, tried at a cell) is here too: it is the same arithmetic,
//! and the screen must not have a second copy of it.

use std::collections::BTreeSet;

use super::{
    ammo,
    defs::Definitions,
    instance::{Holder, ItemId, Items, Location, WeaponSlot, turned},
    storage::{Grid, Ground, StoreId, View, overlap},
};

/// Why a move, or an action, cannot be done. The text is shown as it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reject {
    NoItems,
    Duplicate,
    OutOfReach,
    BackpackOnly,
    AlreadyEquipped,
    BagInside,
    MovingContainer,
    OutsideGrid,
    Occupied,
    PocketDivider,
    NoRoomToSwap,
    WrongSlot,
    ShortcutOccupied,
    MedicalOnly,
    NoSpace,
    NoSlot,
    /// Too big or too heavy for any pocket or pack: it is carried in
    /// both hands or lies on the ground.
    CarryOnly,
    /// Something is already carried in both hands.
    HandsFull,
    /// Not something storage does (inspecting, opening, using).
    NotAMove,
    /// It is fitted to something: it is taken off first.
    Fitted,
    /// It fits no slot of anything.
    NotAPart,
    /// Nothing on the weapon takes it, or what would is taken.
    NoFreeSlot,
    SlotTaken,
    /// The slot takes another interface.
    WrongInterface,
    /// A thing cannot be fitted to itself or to what is fitted to it.
    OwnPart,
    /// The weapon would take more cells than are free where it lies.
    NoRoomToGrow,
    /// Something that must be otherwise first (the hammer cocked).
    NotReady,
    /// A weapon slot takes weapons.
    WeaponOnly,
    /// The weapon lacks a part it cannot be used without.
    Incomplete,
    /// The slot has no weapon in it.
    NoWeapon,
    /// The hands are at something else: carrying, using, working.
    HandsBusy,
    /// Not a cartridge, or a stack of them (handoff W4).
    NotAmmo,
    NotAStack,
    NotAMagazine,
    WrongCalibre,
    MagazineFull,
    MagazineEmpty,
    /// The stack or the carton has none left.
    NoRounds,
    StackFull,
    /// It would put a store over what it carries (handoff V8).
    TooHeavy,
    /// A store has no place free for it.
    NoRoom,
}

impl Reject {
    pub fn text(self) -> &'static str {
        match self {
            Self::NoItems => "No items",
            Self::Duplicate => "Duplicate item",
            Self::OutOfReach => "Out of reach",
            Self::BackpackOnly => "Backpack only",
            Self::AlreadyEquipped => "Already equipped",
            Self::BagInside => "Bag cannot go inside",
            Self::MovingContainer => "Moving container",
            Self::OutsideGrid => "Outside grid",
            Self::Occupied => "Occupied",
            Self::PocketDivider => "Pocket divider",
            Self::NoRoomToSwap => "No room to swap",
            Self::WrongSlot => "Wrong slot",
            Self::ShortcutOccupied => "Shortcut occupied",
            Self::MedicalOnly => "Carried medical item only",
            Self::NoSpace => "No space",
            Self::NoSlot => "No slot",
            Self::CarryOnly => "Carry only",
            Self::HandsFull => "Hands full",
            Self::NotAMove => "Not a move",
            Self::Fitted => "Fitted to a weapon",
            Self::NotAPart => "Not a weapon part",
            Self::NoFreeSlot => "No free slot for it",
            Self::SlotTaken => "Slot occupied",
            Self::WrongInterface => "Does not fit that slot",
            Self::OwnPart => "Part of itself",
            Self::NoRoomToGrow => "No room for the longer weapon",
            Self::NotReady => "Not ready",
            Self::WeaponOnly => "Weapon only",
            Self::Incomplete => "Weapon incomplete",
            Self::NoWeapon => "No weapon there",
            Self::HandsBusy => "Hands busy",
            Self::NotAmmo => "Not ammunition",
            Self::NotAStack => "Not a stack",
            Self::NotAMagazine => "Not a magazine",
            Self::WrongCalibre => "Wrong calibre",
            Self::MagazineFull => "Magazine full",
            Self::MagazineEmpty => "Magazine empty",
            Self::NoRounds => "No rounds",
            Self::StackFull => "Stack full",
            Self::TooHeavy => "Too heavy",
            Self::NoRoom => "No room",
        }
    }
}

/// Where a move puts an instance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dest {
    /// The holder's backpack mount.
    Worn,
    /// One of the holder's weapon slots.
    Slot(WeaponSlot),
    /// A cell of a grid. On [`Grid::Ground`] the instance goes into the
    /// world and is shown at that cell.
    Cell(Grid, i32, i32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Move {
    pub id: ItemId,
    pub to: Dest,
    /// Quarter turns the instance has once moved.
    pub turns: u8,
}

/// Checks a whole batch against the inventory as it is now.
pub fn validate(view: &View, moves: &[Move]) -> Result<(), Reject> {
    if moves.is_empty() {
        return Err(Reject::NoItems);
    }
    let moving: BTreeSet<ItemId> = moves.iter().map(|m| m.id).collect();
    if moving.len() != moves.len() {
        return Err(Reject::Duplicate);
    }
    // What the batch has claimed so far: the mount, or cells of a grid.
    let mut mount_claimed = false;
    let mut slots_claimed: Vec<WeaponSlot> = Vec::new();
    let mut claimed: Vec<(Grid, (i32, i32, i32, i32))> = Vec::new();
    // What the batch adds to each store's counted compartments, kg.
    let mut loads: Vec<(StoreId, f32)> = Vec::new();
    let mut load = |store: StoreId, kg: f32| match loads.iter_mut().find(|(at, _)| *at == store) {
        Some((_, total)) => *total += kg,
        None => loads.push((store, kg)),
    };
    for m in moves {
        let Some(item) = view.items.get(m.id) else {
            return Err(Reject::OutOfReach);
        };
        if !view.reach(m.id) {
            return Err(Reject::OutOfReach);
        }
        let def = view.defs.get(item.def);
        if matches!(item.loc, Location::Fitted { .. }) {
            return Err(Reject::Fitted);
        }
        let (w, h) = turned(view.items.size(view.defs, m.id), m.turns);
        // It leaves the store it is in, or goes into one: what it weighs
        // goes off the one and onto the other.
        let from = match item.loc {
            Location::Cell(grid, ..) => view.items.counted(grid),
            _ => None,
        };
        let into = match m.to {
            Dest::Cell(grid, ..) => view.items.counted(grid),
            _ => None,
        };
        if from != into {
            let kg = view.items.loaded_weight(view.defs, m.id);
            if let Some(store) = from {
                load(store, -kg);
            }
            if let Some(store) = into {
                load(store, kg);
            }
        }
        match m.to {
            Dest::Worn => {
                if !def.is_pack() {
                    return Err(Reject::BackpackOnly);
                }
                let taken = view.worn().is_some_and(|worn| !moving.contains(&worn));
                if taken || mount_claimed {
                    return Err(Reject::Occupied);
                }
                mount_claimed = true;
            }
            Dest::Slot(slot) => {
                if def.weapon.is_none() {
                    return Err(Reject::WeaponOnly);
                }
                let taken = view
                    .items
                    .in_slot(view.holder, slot)
                    .is_some_and(|there| !moving.contains(&there));
                if taken || slots_claimed.contains(&slot) {
                    return Err(Reject::Occupied);
                }
                slots_claimed.push(slot);
            }
            Dest::Cell(grid, x, y) => {
                if !view.can_see(grid) {
                    return Err(Reject::OutOfReach);
                }
                if def.is_pack() && !grid.takes_anything() {
                    return Err(Reject::BagInside);
                }
                if !def.stows() && !grid.takes_anything() {
                    return Err(Reject::CarryOnly);
                }
                if let Grid::Store { store, compartment } = grid
                    && !view
                        .items
                        .store(store)
                        .is_some_and(|found| found.takes(compartment, item.def))
                {
                    return Err(Reject::WrongSlot);
                }
                if let Grid::Pack { item, .. } = grid
                    && moving.contains(&item)
                {
                    return Err(Reject::MovingContainer);
                }
                let Some((cols, rows)) = view.dims(grid) else {
                    return Err(Reject::OutOfReach);
                };
                let rect = (x, y, i32::from(w), i32::from(h));
                if x < 0 || y < 0 || x + rect.2 > i32::from(cols) || y + rect.3 > i32::from(rows) {
                    return Err(Reject::OutsideGrid);
                }
                let standing = view
                    .in_grid(grid)
                    .into_iter()
                    .filter(|(other, _)| !moving.contains(other))
                    .any(|(_, (x, y, w, h))| {
                        overlap(
                            rect,
                            (i32::from(x), i32::from(y), i32::from(w), i32::from(h)),
                        )
                    });
                let batch = claimed
                    .iter()
                    .any(|(other, taken)| *other == grid && overlap(rect, *taken));
                if standing || batch {
                    return Err(Reject::Occupied);
                }
                claimed.push((grid, rect));
            }
        }
    }
    for (store, added) in loads {
        let limit = view.items.store(store).map_or(0.0, |found| found.limit_kg);
        if added > 0.0 && view.items.store_weight(view.defs, store, true) + added > limit + 1e-3 {
            return Err(Reject::TooHeavy);
        }
    }
    Ok(())
}

/// Checks a batch again and, if all of it passes, does all of it.
pub fn apply(
    items: &mut Items,
    defs: &Definitions,
    ground: &mut Ground,
    holder: Holder,
    moves: &[Move],
) -> Result<(), Reject> {
    validate(
        &View {
            items,
            defs,
            ground,
            holder,
        },
        moves,
    )?;
    for m in moves {
        let Some(item) = items.get_mut(m.id) else {
            continue;
        };
        let was_world = item.loc == Location::World;
        item.turns = m.turns % 4;
        item.loc = match m.to {
            Dest::Worn => Location::Worn(holder),
            Dest::Slot(slot) => Location::Slung(holder, slot),
            Dest::Cell(Grid::Ground, x, y) => {
                ground.put(m.id, (x as u8, y as u8));
                Location::World
            }
            Dest::Cell(grid, x, y) => Location::Cell(grid, x as u8, y as u8),
        };
        let is_world = item.loc == Location::World;
        if was_world && !is_world {
            ground.forget(m.id);
        }
        if is_world && !was_world {
            items.drops.push((m.id, holder));
        }
    }
    items.clean_quick();
    Ok(())
}

/// One instance of a dragged group, in cells from the grabbed cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub id: ItemId,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub turns: u8,
}

/// A group of instances picked up together.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Formation {
    pub parts: Vec<Part>,
    /// Quarter turns since it was picked up.
    pub turn: u8,
    /// A stack is to be split where it is let go of, not moved whole
    /// (Ctrl held): half of it goes.
    pub split: bool,
}

/// Grids that are drawn as one for a selection: the two pockets are one
/// row.
#[derive(PartialEq, Eq)]
enum Shown {
    Pockets,
    Worn,
    Grid(Grid),
}

fn shown_in(view: &View, id: ItemId) -> (Shown, i32, i32) {
    match view.place_of(id) {
        Some((Grid::Pocket(_, pocket), x, y)) => (
            Shown::Pockets,
            i32::from(x) + i32::from(pocket) * 2,
            i32::from(y),
        ),
        Some((grid, x, y)) => (Shown::Grid(grid), i32::from(x), i32::from(y)),
        None => (Shown::Worn, 0, 0),
    }
}

/// Lays out the picked instances about the one that was grabbed (`lead`,
/// at its cell `grab`). Picked from one grid they keep their places, gaps
/// and all; picked from several they are packed into rows up to four cells
/// wide. What is inside a picked pack is left out: the pack carries it.
pub fn formation(view: &View, ids: &[ItemId], lead: ItemId, mut grab: (i32, i32)) -> Formation {
    let mut picked = vec![lead];
    picked.extend(ids.iter().copied().filter(|id| *id != lead));
    picked.retain(|id| view.items.get(*id).is_some());
    let items: Vec<ItemId> = picked
        .iter()
        .copied()
        .filter(|id| {
            view.items
                .parent(*id)
                .is_none_or(|parent| !picked.contains(&parent))
        })
        .collect();
    let anchor = if items.contains(&lead) {
        lead
    } else {
        grab = (0, 0);
        view.items.parent(lead).unwrap_or(lead)
    };
    let (anchor_group, anchor_x, anchor_y) = shown_in(view, anchor);
    let same = items.iter().all(|id| shown_in(view, *id).0 == anchor_group);
    let mut parts = Vec::new();
    let (mut x, mut y, mut height) = (0, 0, 0);
    let ordered = std::iter::once(anchor).chain(items.iter().copied().filter(|id| *id != anchor));
    for id in ordered {
        let (w, h) = view.items.footprint(view.defs, id);
        let (w, h) = (i32::from(w), i32::from(h));
        if same {
            let (_, at_x, at_y) = shown_in(view, id);
            x = at_x - anchor_x;
            y = at_y - anchor_y;
        } else if x != 0 && x + w > 4 {
            x = 0;
            y += height;
            height = 0;
        }
        parts.push(Part {
            id,
            x: x - grab.0,
            y: y - grab.1,
            w,
            h,
            turns: view.items.get(id).map_or(0, |item| item.turns),
        });
        if !same {
            x += w;
            height = height.max(h);
        }
    }
    Formation {
        parts,
        turn: 0,
        split: false,
    }
}

/// Turns a group a quarter clockwise about the middle of the grabbed cell.
pub fn rotate(group: &mut Formation) {
    for part in &mut group.parts {
        let Part { x, y, w, h, .. } = *part;
        part.x = 1 - y - h;
        part.y = x;
        part.w = h;
        part.h = w;
        part.turns = (part.turns + 1) % 4;
    }
    group.turn = (group.turn + 1) % 4;
}

/// What a group is held over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// The backpack mount.
    Worn,
    /// A weapon slot.
    Slot(WeaponSlot),
    /// A Quick Use cell.
    Quick(u8),
    /// The pocket row, as it is drawn: four cells with a seam in the
    /// middle.
    Pockets,
    Grid(Grid),
    /// A slot that takes nothing yet.
    Reserved,
    Nothing,
}

/// What releasing a group would do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Plan {
    Moves {
        moves: Vec<Move>,
        label: &'static str,
    },
    Bind {
        slot: u8,
        id: ItemId,
    },
    /// A stack goes onto another of its load, as much of it as fits.
    Merge {
        from: ItemId,
        onto: ItemId,
    },
    /// So many rounds of a stack go to a cell as a stack of their own.
    Split {
        id: ItemId,
        count: u16,
        to: (Grid, i32, i32),
    },
    /// Rounds are to be loaded into a magazine from a stack or a carton.
    /// It takes time, so it is not done here: whoever let go starts the
    /// job (`ammo::Job`).
    Load {
        magazine: ItemId,
        source: ItemId,
    },
}

/// What lies at a cell of a grid, leaving out what is being moved.
fn occupant(view: &View, grid: Grid, x: i32, y: i32, moving: ItemId) -> Option<ItemId> {
    view.in_grid(grid)
        .into_iter()
        .filter(|(other, _)| *other != moving)
        .find(|(_, (ox, oy, w, h))| {
            overlap(
                (x, y, 1, 1),
                (i32::from(*ox), i32::from(*oy), i32::from(*w), i32::from(*h)),
            )
        })
        .map(|(other, _)| other)
}

/// What letting one thing go over another does besides being in its
/// way: rounds onto their own kind, rounds or a carton onto a magazine.
fn onto(view: &View, from: ItemId, onto: ItemId) -> Option<Result<Plan, Reject>> {
    let (items, defs) = (view.items, view.defs);
    let target = defs.get(items.get(onto)?.def);
    if target.magazine.is_some()
        && let Some(load) = ammo::gives(items, defs, from)
    {
        let plan = Plan::Load {
            magazine: onto,
            source: from,
        };
        return Some(ammo::takes(items, defs, onto, load).map(|()| plan));
    }
    if target.ammo.is_some() && items.get(from)?.def == items.get(onto)?.def {
        return Some(ammo::merges(items, defs, from, onto).map(|()| Plan::Merge { from, onto }));
    }
    None
}

/// Works out what dropping `group` with its grabbed cell at `(x, y)` of
/// `target` would do, or why it cannot be done.
pub fn plan_at(
    view: &View,
    group: &Formation,
    target: Target,
    x: i32,
    y: i32,
) -> Result<Plan, Reject> {
    let single = match group.parts.as_slice() {
        [part] => Some(*part),
        _ => None,
    };
    let finish = |moves: Vec<Move>, label| {
        validate(view, &moves)?;
        Ok(Plan::Moves { moves, label })
    };
    let grid = match target {
        Target::Worn => {
            let Some(pack) = single.filter(|part| view.is_pack(part.id)) else {
                return Err(Reject::BackpackOnly);
            };
            if view.worn() == Some(pack.id) {
                return Err(Reject::AlreadyEquipped);
            }
            let mut moves = vec![Move {
                id: pack.id,
                to: Dest::Worn,
                turns: pack.turns,
            }];
            let old = view.worn();
            if let Some(old) = old {
                moves.push(swap_out(view, old, pack.id)?);
            }
            return finish(
                moves,
                if old.is_some() {
                    "Swap backpack"
                } else {
                    "Equip"
                },
            );
        }
        Target::Slot(slot) => {
            let Some(weapon) = single.filter(|part| is_weapon(view, part.id)) else {
                return Err(Reject::WeaponOnly);
            };
            let old = view.items.in_slot(view.holder, slot);
            if old == Some(weapon.id) {
                return Err(Reject::AlreadyEquipped);
            }
            let mut moves = vec![Move {
                id: weapon.id,
                to: Dest::Slot(slot),
                turns: 0,
            }];
            if let Some(old) = old {
                moves.push(swap_weapon(view, old, weapon.id)?);
            }
            return finish(
                moves,
                if old.is_some() {
                    "Swap weapon"
                } else {
                    "Equip"
                },
            );
        }
        Target::Quick(slot) => {
            let Some(part) = single.filter(|part| bindable(view, part.id)) else {
                return Err(Reject::MedicalOnly);
            };
            let linked = view.items.quick(view.holder, slot);
            if linked.is_some_and(|linked| linked != part.id) {
                return Err(Reject::ShortcutOccupied);
            }
            return Ok(Plan::Bind { slot, id: part.id });
        }
        Target::Reserved => return Err(Reject::WrongSlot),
        Target::Nothing => return Err(Reject::OutsideGrid),
        Target::Pockets => None,
        Target::Grid(grid) => Some(grid),
    };
    let mut moves = Vec::new();
    for part in &group.parts {
        let (mut tx, ty) = (x + part.x, y + part.y);
        let to = match grid {
            Some(grid) => grid,
            None => {
                if (0..2).contains(&tx) && tx + part.w > 2 {
                    return Err(Reject::PocketDivider);
                }
                let pocket = u8::from(tx >= 2);
                if tx >= 2 {
                    tx -= 2;
                }
                Grid::Pocket(view.holder, pocket)
            }
        };
        // One thing let go of over another: rounds go together, or into
        // a magazine. With Ctrl held, half a stack goes to the cell.
        if let Some(only) = single {
            if view.reach(only.id)
                && let Some(under) = occupant(view, to, tx, ty, only.id)
                && view.reach(under)
                && let Some(plan) = onto(view, only.id, under)
            {
                return plan;
            }
            let count = view.items.get(only.id).map_or(1, |item| item.count);
            let stack = view
                .items
                .get(only.id)
                .is_some_and(|item| view.defs.get(item.def).ammo.is_some());
            if group.split && stack && count > 1 {
                if occupant(view, to, tx, ty, ItemId(u32::MAX)).is_some() {
                    return Err(Reject::Occupied);
                }
                validate(
                    view,
                    &[Move {
                        id: only.id,
                        to: Dest::Cell(to, tx, ty),
                        turns: 0,
                    }],
                )?;
                return Ok(Plan::Split {
                    id: only.id,
                    count: count / 2,
                    to: (to, tx, ty),
                });
            }
        }
        moves.push(Move {
            id: part.id,
            to: Dest::Cell(to, tx, ty),
            turns: part.turns,
        });
    }
    finish(moves, "Fits")
}

/// The move that puts the worn pack where the pack taking its place lies.
pub(super) fn swap_out(view: &View, old: ItemId, new: ItemId) -> Result<Move, Reject> {
    let grids: Vec<Grid> = view
        .place_of(new)
        .map(|(grid, ..)| grid)
        .into_iter()
        .collect();
    let (grid, x, y) = view
        .room(old, &grids, Some(new))
        .ok_or(Reject::NoRoomToSwap)?;
    Ok(Move {
        id: old,
        to: Dest::Cell(grid, i32::from(x), i32::from(y)),
        turns: view.items.get(old).map_or(0, |item| item.turns),
    })
}

/// Whether an instance is the base item of a weapon: what a weapon slot
/// takes, whole or not.
pub(super) fn is_weapon(view: &View, id: ItemId) -> bool {
    view.items
        .get(id)
        .is_some_and(|item| view.defs.get(item.def).weapon.is_some())
}

/// The slot an instance is of, hanging there or up in the hands.
pub(super) fn slot_of(view: &View, id: ItemId) -> Option<WeaponSlot> {
    match view.items.get(id)?.loc {
        Location::Slung(by, slot) | Location::Raised(by, slot) if by == view.holder => Some(slot),
        _ => None,
    }
}

/// The move that puts the weapon of a slot where the weapon taking its
/// place is: in the other slot, or where that one lies.
pub(super) fn swap_weapon(view: &View, old: ItemId, new: ItemId) -> Result<Move, Reject> {
    match slot_of(view, new) {
        Some(slot) => Ok(Move {
            id: old,
            to: Dest::Slot(slot),
            turns: 0,
        }),
        None => swap_out(view, old, new),
    }
}

/// Whether an instance can be given a Quick Use key: a medical item the
/// holder carries.
pub(super) fn bindable(view: &View, id: ItemId) -> bool {
    view.carried(id)
        && view
            .items
            .get(id)
            .is_some_and(|item| view.defs.get(item.def).category.medical())
}

/// Does a plan, checking it again first: the inventory may have changed
/// since it was made.
pub fn apply_plan(
    items: &mut Items,
    defs: &Definitions,
    ground: &mut Ground,
    holder: Holder,
    plan: &Plan,
) -> Result<(), Reject> {
    match plan {
        Plan::Moves { moves, .. } => apply(items, defs, ground, holder, moves),
        Plan::Bind { slot, id } => {
            let view = View {
                items,
                defs,
                ground,
                holder,
            };
            if !bindable(&view, *id) {
                return Err(Reject::MedicalOnly);
            }
            if items
                .quick(holder, *slot)
                .is_some_and(|linked| linked != *id)
            {
                return Err(Reject::ShortcutOccupied);
            }
            items.link(holder, *slot, *id);
            Ok(())
        }
        Plan::Merge { from, onto } => {
            let view = View {
                items,
                defs,
                ground,
                holder,
            };
            if !view.reach(*from) || !view.reach(*onto) {
                return Err(Reject::OutOfReach);
            }
            let whole = items.get(*from).map_or(0, |item| item.count);
            let went = ammo::merge(items, defs, *from, *onto)?;
            if went == whole {
                ground.forget(*from);
            }
            Ok(())
        }
        Plan::Split { id, count, to } => {
            ammo::split(items, defs, ground, holder, *id, *count, Some(*to)).map(|_| ())
        }
        // It is a job, begun by whoever asked.
        Plan::Load { .. } => Err(Reject::NotAMove),
    }
}

impl Plan {
    /// What the plan is called beside the pointer.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Moves { label, .. } => label,
            Self::Bind { .. } => "Assign",
            Self::Merge { .. } => "Add to stack",
            Self::Split { .. } => "Split",
            Self::Load { .. } => "Load",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        actions::{ActionId, actions, commit},
        fitting::{self, Builds, assemble},
    };

    const WHO: Holder = Holder(0);

    struct Bench {
        items: Items,
        defs: Definitions,
        ground: Ground,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                items: Items::default(),
                defs: Definitions::from_repository(),
                ground: Ground::default(),
            }
        }

        /// A rifle of the default build lying in reach.
        fn rifle(&mut self) -> ItemId {
            let builds = Builds::from_repository(&self.defs);
            let id = assemble(&mut self.items, &self.defs, &builds.0[0], Location::World);
            assert!(self.ground.admit(&self.items, &self.defs, id));
            id
        }

        fn view(&self) -> View<'_> {
            View {
                items: &self.items,
                defs: &self.defs,
                ground: &self.ground,
                holder: WHO,
            }
        }

        fn drop_on(&mut self, id: ItemId, target: Target) -> Result<&'static str, Reject> {
            let group = formation(&self.view(), &[id], id, (0, 0));
            let plan = plan_at(&self.view(), &group, target, 0, 0)?;
            let label = match &plan {
                Plan::Bind { .. } => "Bind",
                plan => plan.label(),
            };
            apply_plan(&mut self.items, &self.defs, &mut self.ground, WHO, &plan)?;
            Ok(label)
        }
    }

    /// A weapon is dragged to a slot and off it; two weapons change
    /// places; nothing but a weapon goes there; the weight is carried.
    #[test]
    fn weapons_go_in_the_weapon_slots() {
        let mut bench = Bench::new();
        let (first, second) = (bench.rifle(), bench.rifle());
        let sling = Target::Slot(WeaponSlot::Sling);
        let back = Target::Slot(WeaponSlot::Back);
        assert_eq!(bench.drop_on(first, sling), Ok("Equip"));
        assert_eq!(
            bench.items.get(first).unwrap().loc,
            Location::Slung(WHO, WeaponSlot::Sling)
        );
        assert!(!bench.ground.contains(first));
        assert_eq!(bench.drop_on(first, sling), Err(Reject::AlreadyEquipped));
        let kg = bench.items.carried_weight(&bench.defs, WHO);
        assert!((kg - fitting::weight(&bench.items, &bench.defs, first)).abs() < 1e-4);
        // Its parts are carried with it and are within reach.
        let part = fitting::parts(&bench.items, &bench.defs, first)[1];
        assert!(bench.view().reach(part) && bench.items.carried(part, WHO));

        // One from the ground onto a taken slot: they change places.
        assert_eq!(bench.drop_on(second, sling), Ok("Swap weapon"));
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), Some(second));
        assert_eq!(bench.items.get(first).unwrap().loc, Location::World);
        assert!(bench.ground.contains(first));
        // Slot to slot, onto a free one and onto a taken one.
        assert_eq!(bench.drop_on(first, back), Ok("Equip"));
        assert_eq!(bench.drop_on(first, sling), Ok("Swap weapon"));
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), Some(first));
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Back), Some(second));

        // The weapon in the hands keeps its slot, and dragged away it is
        // in the hands no more.
        assert_eq!(bench.items.raise(WHO, WeaponSlot::Sling), Some(first));
        assert_eq!(bench.items.raise(WHO, WeaponSlot::Back), None);
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), Some(first));
        assert_eq!(bench.drop_on(second, sling), Ok("Swap weapon"));
        assert_eq!(bench.items.raised(WHO), None);
        assert_eq!(
            bench.drop_on(second, Target::Grid(Grid::Ground)),
            Ok("Fits")
        );
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), None);

        // A loose part is not a weapon, and a part still on one is moved
        // with it or not at all.
        let stock = bench
            .defs
            .find("MOD_STOCK_MAGPUL_CTR")
            .map(|def| bench.items.create(&bench.defs, def, 0, Location::World))
            .unwrap();
        assert!(bench.ground.admit(&bench.items, &bench.defs, stock));
        assert_eq!(bench.drop_on(stock, sling), Err(Reject::WeaponOnly));
        assert_eq!(bench.drop_on(part, sling), Err(Reject::WeaponOnly));
    }

    /// Equip hangs a weapon in the first free slot, the sling's first,
    /// and is refused when both are taken; an incomplete weapon may hang
    /// there too.
    #[test]
    fn equip_takes_the_first_free_slot() {
        let mut bench = Bench::new();
        let rifles = [bench.rifle(), bench.rifle(), bench.rifle()];
        let offered = |bench: &Bench, id: ItemId| -> Vec<(ActionId, bool)> {
            actions(&bench.view(), id)
                .into_iter()
                .map(|action| (action.id, action.blocked.is_some()))
                .collect()
        };
        assert!(offered(&bench, rifles[0]).contains(&(ActionId::Equip, false)));
        // Without its stock adapter and all behind it, it still hangs.
        let barrel = fitting::parts(&bench.items, &bench.defs, rifles[0])
            .into_iter()
            .find(|id| {
                let def = bench.items.get(*id).unwrap().def;
                bench.defs.get(def).id.starts_with("MOD_BARREL")
            })
            .unwrap();
        fitting::remove(&mut bench.items, barrel).unwrap();
        assert!(fitting::incomplete(&bench.items, &bench.defs, rifles[0]));
        let equip = |bench: &mut Bench, id: ItemId| {
            commit(
                &mut bench.items,
                &bench.defs,
                &mut bench.ground,
                WHO,
                id,
                ActionId::Equip,
            )
        };
        assert_eq!(equip(&mut bench, rifles[0]), Ok(()));
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), Some(rifles[0]));
        assert_eq!(equip(&mut bench, rifles[1]), Ok(()));
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Back), Some(rifles[1]));
        assert!(offered(&bench, rifles[2]).contains(&(ActionId::Equip, true)));
        assert_eq!(equip(&mut bench, rifles[2]), Err(Reject::Occupied));
        // In a slot it is not offered again, and it can be dropped.
        assert!(
            !offered(&bench, rifles[0])
                .iter()
                .any(|(id, _)| *id == ActionId::Equip)
        );
        assert!(offered(&bench, rifles[0]).contains(&(ActionId::Drop, false)));
        commit(
            &mut bench.items,
            &bench.defs,
            &mut bench.ground,
            WHO,
            rifles[0],
            ActionId::Drop,
        )
        .unwrap();
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), None);
        assert_eq!(equip(&mut bench, rifles[2]), Ok(()));
        assert_eq!(bench.items.in_slot(WHO, WeaponSlot::Sling), Some(rifles[2]));
    }
}
