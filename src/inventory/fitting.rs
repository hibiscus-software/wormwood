/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Things put together from parts (handoff W1). A weapon is a tree of
//! instances: a part is fitted to a slot of the base item or of another
//! part, and the one at the root decides where the whole tree is. The
//! rules are here, with no screen and no world in them: what fits where,
//! what is missing, how many cells the whole takes and what it weighs.

use serde::Deserialize;

use crate::core::tiered_textures::on_disk;

use super::{
    actions::{Received, fits_where_it_lies},
    defs::{Definitions, Detached, FireMode},
    instance::{Holder, ItemId, Items, Location},
    placement::Reject,
    storage::{Ground, View},
};

/// The data file of ready-made builds, under `assets/`.
const BUILDS_FILE: &str = "data/weapon_builds.ron";

/// A slot of a tree, as it is listed: under its owner, after the slots
/// before it and all that is fitted to them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    pub owner: ItemId,
    pub slot: u8,
    /// How far down the tree its owner is; the root is 0.
    pub depth: u8,
    pub part: Option<ItemId>,
}

/// What is fitted to an instance, by slot.
pub fn fitted(items: &Items, parent: ItemId) -> Vec<(u8, ItemId)> {
    let mut list: Vec<(u8, ItemId)> = items
        .fitted_to(parent)
        .filter_map(|item| match item.loc {
            Location::Fitted { slot, .. } => Some((slot, item.id)),
            _ => None,
        })
        .collect();
    list.sort();
    list
}

/// What is in one slot.
pub fn in_slot(items: &Items, parent: ItemId, slot: u8) -> Option<ItemId> {
    fitted(items, parent)
        .into_iter()
        .find(|(at, _)| *at == slot)
        .map(|(_, part)| part)
}

/// Every slot of a tree in its order: each slot of the root, and after
/// each one the slots of what is fitted to it.
pub fn slots(items: &Items, defs: &Definitions, root: ItemId) -> Vec<Slot> {
    fn walk(items: &Items, defs: &Definitions, owner: ItemId, depth: u8, out: &mut Vec<Slot>) {
        let Some(item) = items.get(owner) else {
            return;
        };
        let here = fitted(items, owner);
        for slot in 0..defs.get(item.def).slots.len() as u8 {
            let part = here.iter().find(|(at, _)| *at == slot).map(|(_, id)| *id);
            out.push(Slot {
                owner,
                slot,
                depth,
                part,
            });
            // A tree is never deeper than there are instances.
            if let Some(part) = part.filter(|_| usize::from(depth) < items.len()) {
                walk(items, defs, part, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(items, defs, root, 0, &mut out);
    out
}

/// The instances of a tree: the root, then its parts in the order of
/// their slots, each followed by its own.
pub fn parts(items: &Items, defs: &Definitions, root: ItemId) -> Vec<ItemId> {
    let mut out = vec![root];
    out.extend(
        slots(items, defs, root)
            .into_iter()
            .filter_map(|slot| slot.part),
    );
    out
}

/// Whether `part` may be fitted to that slot of `parent`: it is a part,
/// loose, of the slot's interface, the slot is empty, and `parent` is
/// neither it nor anything fitted to it.
pub fn can_fit(
    items: &Items,
    defs: &Definitions,
    parent: ItemId,
    slot: u8,
    part: ItemId,
) -> Result<(), Reject> {
    let (Some(onto), Some(item)) = (items.get(parent), items.get(part)) else {
        return Err(Reject::OutOfReach);
    };
    let Some(fits) = defs.get(item.def).part.as_ref().map(|part| &part.fits) else {
        return Err(Reject::NotAPart);
    };
    if matches!(item.loc, Location::Fitted { .. }) {
        return Err(Reject::Fitted);
    }
    if items.whole(parent) == part {
        return Err(Reject::OwnPart);
    }
    let Some(slot_def) = defs.get(onto.def).slots.get(usize::from(slot)) else {
        return Err(Reject::WrongInterface);
    };
    if !slot_def.accepts.contains(fits) {
        return Err(Reject::WrongInterface);
    }
    if in_slot(items, parent, slot).is_some() {
        return Err(Reject::SlotTaken);
    }
    Ok(())
}

/// The first empty slot in the tree `onto` is part of that takes `part`.
pub fn first_slot(
    items: &Items,
    defs: &Definitions,
    onto: ItemId,
    part: ItemId,
) -> Result<(ItemId, u8), Reject> {
    let root = items.whole(onto);
    let mut why = Reject::NoFreeSlot;
    for slot in slots(items, defs, root) {
        match can_fit(items, defs, slot.owner, slot.slot, part) {
            Ok(()) => return Ok((slot.owner, slot.slot)),
            // Reasons that have to do with the part, not with the slot.
            Err(reject @ (Reject::NotAPart | Reject::Fitted | Reject::OwnPart)) => why = reject,
            Err(_) => {}
        }
    }
    Err(why)
}

/// Fits a part, wherever the two are: only what [`can_fit`] asks is
/// checked. Use [`fit_in_place`] for what a holder does.
pub fn fit(
    items: &mut Items,
    defs: &Definitions,
    parent: ItemId,
    slot: u8,
    part: ItemId,
) -> Result<(), Reject> {
    can_fit(items, defs, parent, slot, part)?;
    if let Some(item) = items.get_mut(part) {
        item.loc = Location::Fitted { parent, slot };
        item.turns = 0;
    }
    Ok(())
}

/// Takes a part off what it is fitted to, with everything fitted to it
/// still on it. It is then nowhere: whoever asked gives it a place.
pub fn remove(items: &mut Items, part: ItemId) -> Result<ItemId, Reject> {
    match items.get_mut(part) {
        Some(item) if matches!(item.loc, Location::Fitted { .. }) => {
            item.loc = Location::World;
            Ok(part)
        }
        Some(_) => Err(Reject::NotAPart),
        None => Err(Reject::OutOfReach),
    }
}

/// The required slots of a tree that are empty.
pub fn missing_required(items: &Items, defs: &Definitions, root: ItemId) -> Vec<Slot> {
    slots(items, defs, root)
        .into_iter()
        .filter(|slot| {
            slot.part.is_none()
                && items
                    .get(slot.owner)
                    .is_some_and(|owner| defs.get(owner.def).slots[usize::from(slot.slot)].required)
        })
        .collect()
}

/// Whether nothing a tree needs is missing.
pub fn is_complete(items: &Items, defs: &Definitions, root: ItemId) -> bool {
    missing_required(items, defs, root).is_empty()
}

/// Whether a weapon lacks something it needs. Only a weapon is ever
/// called incomplete: a loose part is not.
pub fn incomplete(items: &Items, defs: &Definitions, id: ItemId) -> bool {
    items
        .get(id)
        .is_some_and(|item| defs.get(item.def).weapon.is_some())
        && !is_complete(items, defs, id)
}

/// The weight of a tree, with what its parts are filled with.
pub fn weight(items: &Items, defs: &Definitions, root: ItemId) -> f32 {
    parts(items, defs, root)
        .into_iter()
        .filter_map(|id| items.get(id))
        .map(|item| Items::weight(defs, item))
        // An empty sum of floats is -0.0, which prints with its sign.
        .fold(0.0, |total, kg| total + kg)
}

/// Whether the state `state` that governs `part` (its own, or that of the
/// nearest part above it that has one of that name) is off its rest
/// value, taking `change` (an instance, one of its states, a value) as
/// already made.
fn off_rest(
    items: &Items,
    defs: &Definitions,
    part: ItemId,
    state: &str,
    change: Option<(ItemId, u8, u8)>,
) -> bool {
    let mut at = Some(part);
    for _ in 0..=items.len() {
        let Some(item) = at.and_then(|id| items.get(id)) else {
            break;
        };
        if let Some(index) = defs.get(item.def).state(state) {
            let value = match change {
                Some((id, changed, value)) if id == item.id && changed == index => Some(value),
                _ => item.states.get(usize::from(index)).copied(),
            };
            return value.is_some_and(|value| value != 0);
        }
        at = items.fitted(item.id).map(|(parent, _)| parent);
    }
    false
}

/// The cells a tree takes, before it is turned
/// (`docs/ui/gear/modding/README.md`). A weapon is its base item's cells
/// and the columns its parts add, a row taller if any part adds a row. A
/// loose group is as large as its largest part on each axis, unless its
/// root is counted as a weapon is (an upper with its barrel). Nothing is
/// ever smaller than its largest part.
pub fn footprint(items: &Items, defs: &Definitions, root: ItemId) -> (u8, u8) {
    footprint_if(items, defs, root, None)
}

/// [`footprint`] as it would be with one state of one instance (the
/// instance, which state, its value) other than it is.
pub fn footprint_if(
    items: &Items,
    defs: &Definitions,
    root: ItemId,
    change: Option<(ItemId, u8, u8)>,
) -> (u8, u8) {
    let Some(item) = items.get(root) else {
        return (1, 1);
    };
    let def = defs.get(item.def);
    let tree = parts(items, defs, root);
    let def_of = |id: &ItemId| items.get(*id).map(|item| defs.get(item.def));
    let largest = tree.iter().filter_map(def_of).fold((0, 0), |so_far, def| {
        (so_far.0.max(def.size.0), so_far.1.max(def.size.1))
    });
    let own = def.size_in(item.pose);
    let sums = def.weapon.is_some()
        || def
            .part
            .as_ref()
            .is_some_and(|part| part.detached == Detached::Sum);
    if !sums {
        return (own.0.max(largest.0), own.1.max(largest.1));
    }
    let (mut columns, mut rows) = (own.0, 0);
    for id in &tree[1..] {
        let Some(extends) = def_of(id)
            .and_then(|def| def.part.as_ref())
            .map(|part| &part.extends)
        else {
            continue;
        };
        if extends
            .unless
            .as_ref()
            .is_some_and(|state| off_rest(items, defs, *id, state, change))
        {
            continue;
        }
        columns = columns.saturating_add(extends.columns);
        rows = rows.max(extends.rows);
    }
    (
        columns.max(largest.0),
        own.1.saturating_add(rows).max(largest.1),
    )
}

/// Where the selector of a weapon is.
pub fn fire_mode(items: &Items, defs: &Definitions, weapon: ItemId) -> Option<FireMode> {
    let item = items.get(weapon)?;
    let def = defs.get(item.def);
    let weapon = def.weapon.as_ref()?;
    let state = def.state(weapon.selector.as_ref()?)?;
    let value = *item.states.get(usize::from(state))?;
    weapon.fire_modes.get(usize::from(value)).copied()
}

/// Lets the tree at `root` take the cells it now needs where it lies, or
/// says that it cannot. On the ground, which is only a picture of what is
/// in reach, it is given another cell if its own no longer does.
fn settle(
    items: &Items,
    defs: &Definitions,
    ground: &mut Ground,
    holder: Holder,
    root: ItemId,
) -> bool {
    let size = items.footprint(defs, root);
    let view = View {
        items,
        defs,
        ground,
        holder,
    };
    if fits_where_it_lies(&view, root, size) {
        return true;
    }
    let Some(old) = ground.cell(root) else {
        return false;
    };
    ground.forget(root);
    if ground.admit(items, defs, root) {
        return true;
    }
    ground.put(root, old);
    false
}

/// A holder fits a part to a slot: both in reach, the part loose and
/// empty-handed of a place, and the weapon with room for the cells it
/// then takes. Nothing changes if it is refused.
pub fn fit_in_place(
    items: &mut Items,
    defs: &Definitions,
    ground: &mut Ground,
    holder: Holder,
    parent: ItemId,
    slot: u8,
    part: ItemId,
) -> Result<(), Reject> {
    let view = View {
        items,
        defs,
        ground,
        holder,
    };
    if !view.reach(parent) || !view.reach(part) {
        return Err(Reject::OutOfReach);
    }
    let Some(before) = items.get(part).map(|item| (item.loc, item.turns)) else {
        return Err(Reject::OutOfReach);
    };
    fit(items, defs, parent, slot, part)?;
    // The part has left its cell: the weapon may grow into it.
    let cell = ground.cell(part);
    ground.forget(part);
    if !settle(items, defs, ground, holder, items.whole(parent)) {
        if let Some(item) = items.get_mut(part) {
            (item.loc, item.turns) = before;
        }
        if let Some(cell) = cell {
            ground.put(part, cell);
        }
        return Err(Reject::NoRoomToGrow);
    }
    items.clean_quick();
    Ok(())
}

/// A holder takes a part off, with all that is fitted to it: into the
/// first pocket or compartment of the worn pack with room, else onto the
/// ground in front of them.
pub fn take_off(
    items: &mut Items,
    defs: &Definitions,
    ground: &Ground,
    holder: Holder,
    part: ItemId,
) -> Result<Received, Reject> {
    let reach = View {
        items,
        defs,
        ground,
        holder,
    }
    .reach(part);
    if !reach {
        return Err(Reject::OutOfReach);
    }
    remove(items, part)?;
    let view = View {
        items,
        defs,
        ground,
        holder,
    };
    let mut places = view.pockets().to_vec();
    places.extend(view.zones(view.worn()));
    let room = view.room(part, &places, None);
    match (room, items.get_mut(part)) {
        (Some((grid, x, y)), Some(item)) => {
            item.loc = Location::Cell(grid, x, y);
            Ok(Received::Stowed)
        }
        _ => {
            items.drops.push((part, holder));
            Ok(Received::Ground)
        }
    }
}

/// A holder puts one state of an instance to a value (folds a stock,
/// turns the selector). Refused, with nothing changed, if the weapon
/// would then take more cells than are free where it lies.
pub fn set_state(
    items: &mut Items,
    defs: &Definitions,
    ground: &mut Ground,
    holder: Holder,
    id: ItemId,
    state: u8,
    value: u8,
) -> Result<(), Reject> {
    let reach = View {
        items,
        defs,
        ground,
        holder,
    }
    .reach(id);
    let Some(item) = items.get(id).filter(|_| reach) else {
        return Err(Reject::OutOfReach);
    };
    let values = defs
        .get(item.def)
        .states()
        .get(usize::from(state))
        .map_or(0, |state| state.values.len());
    let Some(old) = item.states.get(usize::from(state)).copied() else {
        return Err(Reject::NotAMove);
    };
    if usize::from(value) >= values {
        return Err(Reject::NotAMove);
    }
    if old == value {
        return Ok(());
    }
    let put = |items: &mut Items, value: u8| {
        if let Some(item) = items.get_mut(id) {
            item.states[usize::from(state)] = value;
        }
    };
    put(items, value);
    if !settle(items, defs, ground, holder, items.whole(id)) {
        put(items, old);
        return Err(Reject::NoRoomToGrow);
    }
    items.moved.push((id, state, value));
    Ok(())
}

/// What an instance is called: a weapon with anything fitted to it goes by
/// the weapon's name, not by that of the part the rest hangs on.
pub fn name(items: &Items, defs: &Definitions, id: ItemId) -> String {
    let Some(item) = items.get(id) else {
        return String::new();
    };
    let def = defs.get(item.def);
    match def.weapon.as_ref().and_then(|weapon| weapon.name.as_ref()) {
        Some(name) if !fitted(items, id).is_empty() => name.clone(),
        _ => def.full_name(item.finish),
    }
}

/// Puts the first state of that id in a tree to a value, asking nobody
/// for room: for what has only just been made and lies nowhere yet.
pub fn preset(items: &mut Items, defs: &Definitions, root: ItemId, state: &str, value: u8) -> bool {
    for part in parts(items, defs, root) {
        let Some(def) = items.get(part).map(|item| defs.get(item.def)) else {
            continue;
        };
        let Some(index) = def.state(state) else {
            continue;
        };
        if usize::from(value) >= def.states()[usize::from(index)].values.len() {
            return false;
        }
        if let Some(item) = items.get_mut(part) {
            item.states[usize::from(index)] = value;
        }
        return true;
    }
    false
}

/// Whether one of an instance's cycles can be played now, and if so
/// leaves its states as the cycle leaves them.
pub fn cycle(items: &mut Items, defs: &Definitions, id: ItemId, cycle: u8) -> Result<(), Reject> {
    let Some(item) = items.get(id) else {
        return Err(Reject::OutOfReach);
    };
    let def = defs.get(item.def);
    let Some(cycle) = def.cycles().get(usize::from(cycle)) else {
        return Err(Reject::NotAMove);
    };
    let value_of = |state: &str| {
        def.state(state)
            .and_then(|index| item.states.get(usize::from(index)).copied())
    };
    if cycle
        .needs
        .iter()
        .any(|(state, value)| value_of(state) != Some(*value))
    {
        return Err(Reject::NotReady);
    }
    let sets: Vec<(u8, u8)> = cycle
        .sets
        .iter()
        .filter_map(|(state, value)| Some((def.state(state)?, *value)))
        .collect();
    for (state, value) in sets {
        if let Some(item) = items.get_mut(id) {
            item.states[usize::from(state)] = value;
        }
        items.moved.push((id, state, value));
    }
    Ok(())
}

/// A weapon put together ready (`assets/data/weapon_builds.ron`).
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub name: String,
    pub root: String,
    pub parts: Vec<String>,
}

/// The ready-made builds.
#[derive(bevy::prelude::Resource, Clone, Debug, Default)]
pub struct Builds(pub Vec<Build>);

impl Builds {
    pub fn load(defs: &Definitions) -> Self {
        let path = on_disk(BUILDS_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, defs)
    }

    fn parse(text: &str, defs: &Definitions) -> Self {
        let builds: Vec<Build> =
            ron::from_str(text).unwrap_or_else(|error| panic!("{BUILDS_FILE}: {error}"));
        for build in &builds {
            for id in std::iter::once(&build.root).chain(&build.parts) {
                assert!(
                    defs.find(id).is_some(),
                    "{BUILDS_FILE}: {} names {id}, which is no item",
                    build.name
                );
            }
        }
        Self(builds)
    }

    #[cfg(test)]
    pub fn from_repository(defs: &Definitions) -> Self {
        Self::parse(include_str!("../../assets/data/weapon_builds.ron"), defs)
    }
}

/// Makes the instances of a build and fits them together: the root at
/// `loc`, each part on the first empty slot of the tree that takes it. A
/// part that fits nowhere is not made.
pub fn assemble(items: &mut Items, defs: &Definitions, build: &Build, loc: Location) -> ItemId {
    let make = |items: &mut Items, id: &str, loc: Location| -> Option<ItemId> {
        Some(items.create(defs, defs.find(id)?, 0, loc))
    };
    let Some(root) = make(items, &build.root, loc) else {
        panic!("{BUILDS_FILE}: {} has no root item", build.name);
    };
    for id in &build.parts {
        let Some(part) = make(items, id, Location::World) else {
            continue;
        };
        let fitted = first_slot(items, defs, root, part)
            .and_then(|(parent, slot)| fit(items, defs, parent, slot, part));
        if fitted.is_err() {
            bevy::log::warn!("{BUILDS_FILE}: {} has no slot for {id}", build.name);
            items.discard(part);
        }
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        actions::{ActionId, commit},
        storage::Grid,
    };

    const WHO: Holder = Holder(0);

    struct Bench {
        defs: Definitions,
        builds: Builds,
        items: Items,
        ground: Ground,
    }

    impl Bench {
        fn new() -> Self {
            let defs = Definitions::from_repository();
            let builds = Builds::from_repository(&defs);
            Self {
                defs,
                builds,
                items: Items::default(),
                ground: Ground::default(),
            }
        }

        /// A loose instance lying within reach.
        fn make(&mut self, id: &str) -> ItemId {
            let def = self.defs.find(id).unwrap();
            let made = self.items.create(&self.defs, def, 0, Location::World);
            assert!(self.ground.admit(&self.items, &self.defs, made));
            made
        }

        /// A build lying within reach.
        fn build(&mut self, name: &str) -> ItemId {
            let build = self.builds.0.iter().find(|b| b.name == name).unwrap();
            let root = assemble(&mut self.items, &self.defs, build, Location::World);
            assert!(self.ground.admit(&self.items, &self.defs, root));
            root
        }

        /// The part of that definition in a tree.
        fn part(&self, root: ItemId, id: &str) -> ItemId {
            let def = self.defs.find(id).unwrap();
            parts(&self.items, &self.defs, root)
                .into_iter()
                .find(|part| self.items.get(*part).unwrap().def == def)
                .unwrap_or_else(|| panic!("no {id} in the tree"))
        }

        fn ids(&self, root: ItemId) -> Vec<&str> {
            parts(&self.items, &self.defs, root)
                .into_iter()
                .map(|part| self.defs.get(self.items.get(part).unwrap().def).id.as_str())
                .collect()
        }

        fn state(&mut self, id: ItemId, state: &str, value: u8) -> Result<(), Reject> {
            let def = self.defs.get(self.items.get(id).unwrap().def);
            let state = def.state(state).unwrap();
            set_state(
                &mut self.items,
                &self.defs,
                &mut self.ground,
                WHO,
                id,
                state,
                value,
            )
        }

        fn act(&mut self, id: ItemId, action: ActionId) -> Result<(), Reject> {
            let done = commit(
                &mut self.items,
                &self.defs,
                &mut self.ground,
                WHO,
                id,
                action,
            );
            // What a holder lets go of lies in front of them, in reach.
            let dropped: Vec<ItemId> = self.items.drops.drain(..).map(|(id, _)| id).collect();
            let placed: Vec<ItemId> = self.items.placed.drain(..).map(|(id, _)| id).collect();
            for id in dropped.into_iter().chain(placed) {
                self.ground.admit(&self.items, &self.defs, id);
            }
            done
        }

        fn size(&self, id: ItemId) -> (u8, u8) {
            footprint(&self.items, &self.defs, id)
        }

        fn kg(&self, id: ItemId) -> f32 {
            weight(&self.items, &self.defs, id)
        }
    }

    const LOWER: &str = "WPN_AR_BRN180";
    const UPPER: &str = "MOD_UPPER_BRN180_GEN3";
    const BARREL: &str = "MOD_BARREL_BRN180_556_13P9IN";
    const HANDGUARD: &str = "MOD_HGUARD_BRN180_MED";
    const PWS: &str = "MOD_MUZZLE_PWS_FRC_TRIAD";
    const POLONIUM: &str = "MOD_SUPP_OCL_POLONIUM";
    const GRIP: &str = "MOD_PGRIP_MAGPUL_MOE_BLK";
    const PMAG: &str = "MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK";
    const FOREGRIP: &str = "MOD_FGRIP_BCM_MOD_3_MLOK_BLK";
    const ADAPTER: &str = "MOD_STOCKADPT_SIG_1913_LPT";
    const CTR: &str = "MOD_STOCK_MAGPUL_CTR";
    const PAD: &str = "MOD_BUTTPAD_MAGPUL_CTR";
    const FRONT: &str = "MOD_SIGHT_MAGPUL_MBUS_PRO_FRONT";
    const REAR: &str = "MOD_SIGHT_MAGPUL_MBUS_PRO_LR_REAR";

    /// Every interface a part fits is taken by some slot, and every
    /// interface a slot takes is fitted by some part.
    #[test]
    fn every_interface_has_both_sides() {
        let defs = Definitions::from_repository();
        let fits: Vec<&String> = defs
            .iter()
            .filter_map(|(_, def)| def.part.as_ref().map(|part| &part.fits))
            .collect();
        let accepts: Vec<&String> = defs
            .iter()
            .flat_map(|(_, def)| def.slots.iter().flat_map(|slot| &slot.accepts))
            .collect();
        assert_eq!(fits.len(), 13, "thirteen parts and the lower");
        for tag in &fits {
            assert!(accepts.contains(tag), "no slot takes {tag}");
        }
        for tag in &accepts {
            assert!(fits.contains(tag), "no part fits {tag}");
        }
        let lower = defs.get(defs.find(LOWER).unwrap());
        let weapon = lower.weapon.as_ref().unwrap();
        assert_eq!(weapon.calibre, "556x45");
        assert_eq!(
            weapon.fire_modes,
            [FireMode::Safe, FireMode::Semi, FireMode::Auto]
        );
    }

    /// Every node and clip the data names is in its model. The models are
    /// LFS files: without them there is nothing to check.
    #[test]
    fn the_models_have_what_the_data_names() {
        let defs = Definitions::from_repository();
        let assembled: Vec<_> = defs.iter().filter(|(_, def)| def.assembles()).collect();
        let read = assembled
            .iter()
            .filter(|(_, def)| defs.rig_of(def).is_some())
            .count();
        if read < assembled.len() {
            eprintln!(
                "skipped: {} of {} weapon models are not on disk (git lfs pull)",
                assembled.len() - read,
                assembled.len()
            );
            return;
        }
        let problems = defs.rig_problems();
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn fits_and_refuses() {
        let mut bench = Bench::new();
        let lower = bench.make(LOWER);
        let upper = bench.make(UPPER);
        let grip = bench.make(GRIP);
        let barrel = bench.make(BARREL);
        let (items, defs) = (&mut bench.items, &bench.defs);
        let slot = |def: &str, slot: &str| defs.get(defs.find(def).unwrap()).slot(slot).unwrap();

        // The wrong interface, then the right one.
        let upper_slot = slot(LOWER, "upper");
        assert_eq!(
            can_fit(items, defs, lower, upper_slot, grip),
            Err(Reject::WrongInterface)
        );
        assert_eq!(fit(items, defs, lower, upper_slot, upper), Ok(()));
        assert_eq!(
            items.get(upper).unwrap().loc,
            Location::Fitted {
                parent: lower,
                slot: upper_slot
            }
        );
        // A full slot, and a part that is already on something.
        let other = items.create(defs, defs.find(UPPER).unwrap(), 0, Location::World);
        assert_eq!(
            can_fit(items, defs, lower, upper_slot, other),
            Err(Reject::SlotTaken)
        );
        assert_eq!(
            can_fit(items, defs, lower, upper_slot, upper),
            Err(Reject::Fitted)
        );
        // Not to itself, nor to what is fitted to it.
        fit(items, defs, upper, slot(UPPER, "barrel"), barrel).unwrap();
        remove(items, upper).unwrap();
        assert_eq!(
            can_fit(items, defs, barrel, slot(BARREL, "muzzle"), upper),
            Err(Reject::OwnPart)
        );
        assert_eq!(
            can_fit(items, defs, upper, slot(UPPER, "rear_sight"), upper),
            Err(Reject::OwnPart)
        );
        // Something that is no part.
        let gauze = items.create(
            defs,
            defs.find("MED_DRESS_GAUZE").unwrap(),
            0,
            Location::World,
        );
        assert_eq!(
            can_fit(items, defs, lower, upper_slot, gauze),
            Err(Reject::NotAPart)
        );
        assert_eq!(first_slot(items, defs, lower, gauze), Err(Reject::NotAPart));
        // The loose upper still has its barrel, and goes back on with it.
        assert_eq!(parts(items, defs, upper), [upper, barrel]);
        assert_eq!(
            first_slot(items, defs, lower, upper),
            Ok((lower, upper_slot))
        );
        assert_eq!(
            first_slot(items, defs, lower, grip).map(|(on, _)| on),
            Ok(lower)
        );
    }

    #[test]
    fn required_slots() {
        let mut bench = Bench::new();
        let lower = bench.make(LOWER);
        let missing = missing_required(&bench.items, &bench.defs, lower);
        assert_eq!(missing.len(), 2, "an upper and a grip");
        assert!(incomplete(&bench.items, &bench.defs, lower));

        // An upper brings two more: its barrel and its handguard.
        let upper = bench.make(UPPER);
        let (on, slot) = first_slot(&bench.items, &bench.defs, lower, upper).unwrap();
        fit(&mut bench.items, &bench.defs, on, slot, upper).unwrap();
        assert_eq!(missing_required(&bench.items, &bench.defs, lower).len(), 3);
        assert!(
            !incomplete(&bench.items, &bench.defs, upper),
            "a part is never called incomplete"
        );

        let rifle = bench.build("BRN-180 default");
        assert!(is_complete(&bench.items, &bench.defs, rifle));
    }

    #[test]
    fn cells_and_weight() {
        let mut bench = Bench::new();
        let lower = bench.make(LOWER);
        assert_eq!(bench.size(lower), (2, 1));
        assert!((bench.kg(lower) - 0.55).abs() < 1e-4);

        let rifle = bench.build("BRN-180 default");
        assert_eq!(
            bench.ids(rifle),
            [
                LOWER, UPPER, BARREL, PWS, HANDGUARD, FRONT, REAR, GRIP, PMAG, ADAPTER, CTR, PAD
            ]
        );
        assert_eq!(bench.size(rifle), (5, 2));
        assert!((bench.kg(rifle) - 3.35).abs() < 1e-4, "{}", bench.kg(rifle));
        let adapter = bench.part(rifle, ADAPTER);
        bench.state(adapter, "hinge", 1).unwrap();
        assert_eq!(bench.size(rifle), (4, 2), "folded");
        bench.state(adapter, "hinge", 0).unwrap();
        assert_eq!(bench.size(rifle), (5, 2), "unfolded again");

        let full = bench.build("BRN-180 full");
        assert_eq!(bench.ids(full).len(), 14);
        assert_eq!(bench.size(full), (5, 2));
        assert!((bench.kg(full) - 3.79).abs() < 1e-4, "{}", bench.kg(full));

        // Rows do not add up, and a lower with a magazine alone is two.
        let bare = bench.make(LOWER);
        let mag = bench.make(PMAG);
        let (on, slot) = first_slot(&bench.items, &bench.defs, bare, mag).unwrap();
        fit(&mut bench.items, &bench.defs, on, slot, mag).unwrap();
        assert_eq!(bench.size(bare), (2, 2));
    }

    #[test]
    fn a_part_comes_off_with_what_is_on_it() {
        let mut bench = Bench::new();
        let rifle = bench.build("BRN-180 full");

        // The compensator takes the suppressor with it.
        let pws = bench.part(rifle, PWS);
        remove(&mut bench.items, pws).unwrap();
        assert_eq!(bench.ids(pws), [PWS, POLONIUM]);
        assert_eq!(bench.ids(rifle).len(), 12);
        assert_eq!(bench.size(pws), (2, 1), "as large as its largest part");
        let barrel = bench.part(rifle, BARREL);
        let (on, slot) = first_slot(&bench.items, &bench.defs, rifle, pws).unwrap();
        assert_eq!(on, barrel);
        fit(&mut bench.items, &bench.defs, on, slot, pws).unwrap();

        // The upper takes everything forward of the receiver.
        let upper = bench.part(rifle, UPPER);
        remove(&mut bench.items, upper).unwrap();
        assert_eq!(
            bench.ids(upper),
            [
                UPPER, BARREL, PWS, POLONIUM, HANDGUARD, FRONT, FOREGRIP, REAR
            ]
        );
        assert_eq!(bench.ids(rifle), [LOWER, GRIP, PMAG, ADAPTER, CTR, PAD]);
        assert_eq!(bench.size(upper), (3, 1), "an upper and its barrel");
        assert_eq!(bench.size(rifle), (3, 2), "the lower, its stock and a row");
        assert!(incomplete(&bench.items, &bench.defs, rifle));

        // A stock on its adapter is one item of two cells.
        let adapter = bench.part(rifle, ADAPTER);
        remove(&mut bench.items, adapter).unwrap();
        assert_eq!(bench.ids(adapter), [ADAPTER, CTR, PAD]);
        assert_eq!(bench.size(adapter), (2, 1));
    }

    /// A weapon is the same weapon wherever it goes: on the ground, in
    /// both hands, in a pack.
    #[test]
    fn the_tree_and_its_states_go_with_the_weapon() {
        let mut bench = Bench::new();
        let rifle = bench.build("BRN-180 full");
        let adapter = bench.part(rifle, ADAPTER);
        let front = bench.part(rifle, FRONT);
        bench.state(rifle, "selector", 1).unwrap();
        bench.state(adapter, "hinge", 1).unwrap();
        bench.state(front, "leaf", 1).unwrap();
        assert_eq!(
            bench.items.moved,
            [(rifle, 0, 1), (adapter, 0, 1), (front, 0, 1)]
        );
        let tree = bench.ids(rifle).join(" ");
        let same = |bench: &Bench, wher: &str| {
            assert_eq!(bench.ids(rifle).join(" "), tree, "{wher}");
            assert_eq!(
                bench.items.get(rifle).unwrap().states,
                [1, 0, 0, 0],
                "{wher}"
            );
            assert_eq!(bench.items.get(adapter).unwrap().states, [1], "{wher}");
            assert_eq!(bench.items.get(front).unwrap().states, [1], "{wher}");
            assert_eq!(
                fire_mode(&bench.items, &bench.defs, rifle),
                Some(FireMode::Semi)
            );
            assert_eq!(bench.size(rifle), (4, 2), "{wher}");
        };

        bench.act(rifle, ActionId::Carry).unwrap();
        assert_eq!(bench.items.get(rifle).unwrap().loc, Location::Hands(WHO));
        same(&bench, "in both hands");
        assert!(
            bench.items.carried(front, WHO),
            "a part is where its weapon is"
        );
        let carried = bench.items.carried_weight(&bench.defs, WHO);
        assert!((carried - 3.79).abs() < 1e-4, "{carried}");

        bench.act(rifle, ActionId::PutDown).unwrap();
        assert_eq!(bench.items.get(rifle).unwrap().loc, Location::World);
        same(&bench, "on the ground");

        // Into the Berkut, whose main compartment is four cells by five.
        let pack = bench.make("GEAR_PACK_BB102");
        bench.act(pack, ActionId::Equip).unwrap();
        bench.act(rifle, ActionId::Take).unwrap();
        let Location::Cell(grid @ Grid::Pack { item, .. }, x, y) =
            bench.items.get(rifle).unwrap().loc
        else {
            panic!("not in the pack");
        };
        assert_eq!((item, x, y), (pack, 0, 0));
        same(&bench, "in the pack");
        let loaded = bench.items.loaded_weight(&bench.defs, pack);
        let empty = bench.defs.get(bench.items.get(pack).unwrap().def).weight_kg;
        assert!((loaded - empty - 3.79).abs() < 1e-4, "{loaded}");

        // Four cells across is all there is: the stock stays folded.
        assert_eq!(bench.state(adapter, "hinge", 0), Err(Reject::NoRoomToGrow));
        same(&bench, "after a refused unfold");
        // A part cannot be moved about on its own while it is fitted.
        let moves = [crate::inventory::placement::Move {
            id: front,
            to: crate::inventory::placement::Dest::Cell(grid, 0, 3),
            turns: 0,
        }];
        let view = View {
            items: &bench.items,
            defs: &bench.defs,
            ground: &bench.ground,
            holder: WHO,
        };
        assert_eq!(
            crate::inventory::placement::validate(&view, &moves),
            Err(Reject::Fitted)
        );

        bench.act(rifle, ActionId::Drop).unwrap();
        same(&bench, "dropped");
        bench.state(adapter, "hinge", 0).unwrap();
        assert_eq!(bench.size(rifle), (5, 2));
    }

    /// What a holder does is refused where the longer weapon has no
    /// room, and leaves everything as it was.
    #[test]
    fn a_weapon_never_grows_over_its_neighbours() {
        let mut bench = Bench::new();
        let lower = bench.make(LOWER);
        let upper = bench.make(UPPER);
        bench.act(lower, ActionId::Take).unwrap();
        let pocket = bench.items.get(lower).unwrap().loc;
        assert!(matches!(pocket, Location::Cell(Grid::Pocket(..), 0, 0)));

        // A pocket is two cells: the lower with an upper is three.
        let (on, slot) = first_slot(&bench.items, &bench.defs, lower, upper).unwrap();
        let (items, defs, ground) = (&mut bench.items, &bench.defs, &mut bench.ground);
        assert_eq!(
            fit_in_place(items, defs, ground, WHO, on, slot, upper),
            Err(Reject::NoRoomToGrow)
        );
        assert_eq!(items.get(upper).unwrap().loc, Location::World);
        assert!(ground.contains(upper), "still where it lay");
        assert_eq!(items.get(lower).unwrap().loc, pocket);

        // A grip adds a row, which a pocket has not got either; on the
        // ground there is room for anything.
        bench.act(lower, ActionId::Drop).unwrap();
        let (items, defs, ground) = (&mut bench.items, &bench.defs, &mut bench.ground);
        assert_eq!(
            fit_in_place(items, defs, ground, WHO, on, slot, upper),
            Ok(())
        );
        assert!(!ground.contains(upper), "a fitted part has no cell");
        assert_eq!(footprint(items, defs, lower), (3, 1));

        // Out of reach is out of reach.
        let far = items.create(defs, defs.find(GRIP).unwrap(), 0, Location::World);
        let (on, slot) = first_slot(items, defs, lower, far).unwrap();
        assert_eq!(
            fit_in_place(items, defs, ground, WHO, on, slot, far),
            Err(Reject::OutOfReach)
        );
    }

    #[test]
    fn a_part_taken_off_goes_to_a_pocket_or_the_ground() {
        let mut bench = Bench::new();
        let rifle = bench.build("BRN-180 default");
        let (items, defs, ground) = (&mut bench.items, &bench.defs, &bench.ground);
        let front = parts(items, defs, rifle)
            .into_iter()
            .find(|id| defs.get(items.get(*id).unwrap().def).id == FRONT)
            .unwrap();
        assert_eq!(
            take_off(items, defs, ground, WHO, front),
            Ok(Received::Stowed)
        );
        assert!(matches!(
            items.get(front).unwrap().loc,
            Location::Cell(Grid::Pocket(..), ..)
        ));
        // The barrel group is three cells: no pocket takes it.
        let barrel = parts(items, defs, rifle)
            .into_iter()
            .find(|id| defs.get(items.get(*id).unwrap().def).id == BARREL)
            .unwrap();
        assert_eq!(
            take_off(items, defs, ground, WHO, barrel),
            Ok(Received::Ground)
        );
        assert_eq!(items.get(barrel).unwrap().loc, Location::World);
        assert_eq!(items.drops, [(barrel, WHO)]);
        // What is loose is not taken off anything.
        assert_eq!(
            take_off(items, defs, ground, WHO, front),
            Err(Reject::NotAPart)
        );
    }

    /// The interim rules of the Gear screen: a part let go of over a
    /// weapon goes on the first slot of the tree that takes it, the menu
    /// lists every part that can come off and the stock's fold, and each
    /// does what it says.
    #[test]
    fn the_gear_screen_fits_and_removes() {
        use crate::inventory::{
            actions::actions,
            placement::{Formation, Part, Plan, Target, apply_plan, plan_at},
        };
        let mut bench = Bench::new();
        let rifle = bench.build("BRN-180 default");
        let foregrip = bench.make(FOREGRIP);
        let spare = bench.make(FRONT);
        let gauze = bench.make("MED_DRESS_GAUZE");
        let held = |id: ItemId| Formation {
            parts: vec![Part {
                id,
                x: 0,
                y: 0,
                w: 1,
                h: 1,
                turns: 0,
            }],
            turn: 0,
        };
        let plan = |bench: &Bench, id: ItemId| {
            let view = View {
                items: &bench.items,
                defs: &bench.defs,
                ground: &bench.ground,
                holder: WHO,
            };
            plan_at(&view, &held(id), Target::Onto(rifle), 0, 0)
        };
        // Both rails are taken, and gauze is no part.
        assert_eq!(plan(&bench, spare), Err(Reject::NoFreeSlot));
        assert_eq!(plan(&bench, gauze), Err(Reject::NotAPart));
        // The foregrip goes on the handguard, two levels down the tree.
        let handguard = bench.part(rifle, HANDGUARD);
        let fit = plan(&bench, foregrip).unwrap();
        assert!(
            matches!(fit, Plan::Fit { parent, part, .. } if parent == handguard && part == foregrip)
        );
        assert_eq!(bench.ids(rifle).len(), 12, "a plan changes nothing");
        apply_plan(&mut bench.items, &bench.defs, &mut bench.ground, WHO, &fit).unwrap();
        assert_eq!(bench.ids(rifle).len(), 13);
        assert!(!bench.ground.contains(foregrip));

        // The menu: a heading, a line for each of the twelve fitted
        // parts, and the fold.
        let list = |bench: &Bench| {
            let view = View {
                items: &bench.items,
                defs: &bench.defs,
                ground: &bench.ground,
                holder: WHO,
            };
            actions(&view, rifle)
        };
        let menu = list(&bench);
        assert_eq!(menu[0].id, ActionId::Inspect);
        assert_eq!(menu[1].id, ActionId::Parts);
        let removable = menu
            .iter()
            .filter(|action| matches!(action.id, ActionId::RemovePart(_)))
            .count();
        assert_eq!(removable, 12);
        let fold = menu
            .iter()
            .find(|action| matches!(action.id, ActionId::State(..)))
            .unwrap();
        assert_eq!((fold.label.as_str(), fold.blocked), ("Fold stock", None));
        bench.act(rifle, fold.id).unwrap();
        assert_eq!(bench.size(rifle), (4, 2));
        let unfold = list(&bench)
            .into_iter()
            .find(|action| matches!(action.id, ActionId::State(..)))
            .unwrap();
        assert_eq!(unfold.label, "Unfold stock");

        // Taking the front sight off leaves its rail to the spare.
        let front = bench.part(rifle, FRONT);
        bench.act(rifle, ActionId::RemovePart(front)).unwrap();
        assert!(matches!(
            bench.items.get(front).unwrap().loc,
            Location::Cell(Grid::Pocket(..), ..)
        ));
        let fit = plan(&bench, spare).unwrap();
        assert!(matches!(fit, Plan::Fit { parent, .. } if parent == handguard));
        // A loose part has no part menu of its own; in the pack, folded,
        // the unfold is listed with why it cannot be done.
        assert!(list(&bench).iter().any(|a| a.id == ActionId::Parts));
        let pack = bench.make("GEAR_PACK_BB102");
        bench.act(pack, ActionId::Equip).unwrap();
        bench.act(rifle, ActionId::Take).unwrap();
        let unfold = list(&bench)
            .into_iter()
            .find(|action| matches!(action.id, ActionId::State(..)))
            .unwrap();
        assert_eq!(unfold.blocked, Some(Reject::NoRoomToGrow.text()));
        assert_eq!(bench.act(rifle, unfold.id), Err(Reject::NoRoomToGrow));
    }

    /// A rifle is not called by its lower receiver's name.
    #[test]
    fn a_weapon_put_together_has_its_own_name() {
        let mut bench = Bench::new();
        let rifle = bench.build("BRN-180 default");
        let bare = bench.make("WPN_AR_BRN180");
        let gauze = bench.make("MED_DRESS_GAUZE");
        assert_eq!(name(&bench.items, &bench.defs, rifle), "Brownells BRN-180");
        assert_eq!(
            name(&bench.items, &bench.defs, bare),
            "Brownells BRN-180 lower receiver"
        );
        assert_eq!(
            name(&bench.items, &bench.defs, gauze),
            bench
                .defs
                .get(bench.defs.find("MED_DRESS_GAUZE").unwrap())
                .name
        );
    }

    #[test]
    fn a_cycle_waits_for_its_states() {
        let mut bench = Bench::new();
        let lower = bench.make(LOWER);
        let (items, defs) = (&mut bench.items, &bench.defs);
        assert_eq!(fire_mode(items, defs, lower), Some(FireMode::Safe));
        // Pulled and let go, the hammer has fallen: it cannot fall again.
        assert_eq!(cycle(items, defs, lower, 0), Ok(()));
        let hammer = defs
            .get(items.get(lower).unwrap().def)
            .state("hammer")
            .unwrap();
        assert_eq!(items.get(lower).unwrap().states[usize::from(hammer)], 1);
        assert_eq!(cycle(items, defs, lower, 0), Err(Reject::NotReady));
        bench.state(lower, "hammer", 0).unwrap();
        assert_eq!(cycle(&mut bench.items, &bench.defs, lower, 0), Ok(()));
        bench.state(lower, "selector", 2).unwrap();
        assert_eq!(
            fire_mode(&bench.items, &bench.defs, lower),
            Some(FireMode::Auto)
        );
        assert_eq!(bench.state(lower, "selector", 3), Err(Reject::NotAMove));
    }
}
