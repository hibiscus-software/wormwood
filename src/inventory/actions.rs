/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The one list of things that can be done with an item. The context menu
//! and the inspector both show this list, in this order; nothing else
//! decides what an item offers.

use super::{
    defs::{DefId, Definitions},
    fitting,
    instance::{Holder, Instance, ItemId, Items, Location, turned},
    placement::{Dest, Move, Reject, apply, bindable, swap_out},
    storage::{Grid, Ground, View, overlap},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
pub enum ActionId {
    Inspect,
    Open,
    /// Put the pack on, changing places with the one worn if there is one.
    Equip,
    /// Unroll or roll up.
    Pose,
    Take,
    ToPack,
    ToPockets,
    Use,
    /// Assign or remove the Quick Use key.
    Shortcut,
    Drop,
    /// Take it up in both hands (handoff V6).
    Carry,
    /// Stand what is carried in both hands on the ground ahead.
    PutDown,
    /// The heading of the parts that can be taken off: it does nothing
    /// itself, the [`ActionId::RemovePart`]s after it do.
    Parts,
    /// Take this part off, with all that is fitted to it.
    RemovePart(ItemId),
    /// Put a state of this part of the thing to a value (fold the
    /// stock): the part, which of its states, the value.
    State(ItemId, u8, u8),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Action {
    pub id: ActionId,
    pub label: String,
    /// Why it cannot be done now. It is still listed.
    pub blocked: Option<&'static str>,
    to: Option<(Grid, u8, u8)>,
    replace: Option<ItemId>,
}

impl Action {
    fn new(id: ActionId, label: &str) -> Self {
        Self {
            id,
            label: label.to_owned(),
            blocked: None,
            to: None,
            replace: None,
        }
    }

    fn to(id: ActionId, label: &str, to: Option<(Grid, u8, u8)>) -> Self {
        Self {
            blocked: to.is_none().then_some(Reject::NoSpace.text()),
            to,
            ..Self::new(id, label)
        }
    }
}

/// What the holder can do with an instance, in the order it is shown.
/// Nothing, if it is out of reach.
pub fn actions(view: &View, id: ItemId) -> Vec<Action> {
    let Some(item) = view.items.get(id).filter(|_| view.reach(id)) else {
        return Vec::new();
    };
    let def = view.defs.get(item.def);
    // In both hands it is on the holder but in no cell: it can be stowed
    // or put down, and nothing else.
    let held = item.loc == Location::Hands(view.holder);
    let carried = view.carried(id) && !held;
    let worn = view.worn();
    let mut list = vec![Action::new(ActionId::Inspect, "Inspect")];
    if def.is_pack() {
        list.push(Action::new(ActionId::Open, "Open"));
        if !carried {
            let label = if worn.is_some() {
                "Swap backpack"
            } else {
                "Equip"
            };
            list.push(Action {
                replace: worn,
                ..Action::new(ActionId::Equip, label)
            });
        }
    }
    if !def.poses.is_empty() {
        let label = match item.pose {
            0 => &def.poses[0].action,
            pose => &def.poses[usize::from(pose) - 1].back,
        };
        let next = next_pose(def.poses.len(), item.pose);
        let fits = fits_where_it_lies(view, id, turned(def.size_in(next), item.turns));
        list.push(Action {
            blocked: (!fits).then_some(Reject::NoSpace.text()),
            ..Action::new(ActionId::Pose, label)
        });
    }
    if def.assembles() {
        part_actions(view, id, &mut list);
    }
    if !def.is_pack() {
        if !carried && def.stows() {
            let mut places = view.pockets().to_vec();
            places.extend(view.zones(worn));
            list.push(Action::to(
                ActionId::Take,
                if held { "Stow" } else { "Take" },
                view.room(id, &places, None),
            ));
        }
        if !held && def.carried_by_hand() {
            let full = view.items.in_hands(view.holder).is_some();
            list.push(Action {
                blocked: full.then_some(Reject::HandsFull.text()),
                ..Action::new(ActionId::Carry, "Carry")
            });
        }
        if carried && worn.is_some() && view.items.parent(id) != worn {
            let to = view.room(id, &view.zones(worn), None);
            list.push(Action::to(ActionId::ToPack, "Move to backpack", to));
        }
        let in_pocket = matches!(view.place_of(id), Some((Grid::Pocket(..), ..)));
        let (w, h) = view.items.footprint(view.defs, id);
        if carried && !in_pocket && h == 1 && w <= 2 {
            let to = view.room(id, &view.pockets(), None);
            list.push(Action::to(ActionId::ToPockets, "Move to pockets", to));
        }
        if held {
            list.push(Action::new(ActionId::PutDown, "Put down"));
        }
        if carried && def.usage.is_some() {
            list.push(Action::new(ActionId::Use, "Use"));
        }
        if bindable(view, id) {
            let bound = view.items.quick_slot_of(view.holder, id).is_some();
            let free = view.items.first_free_quick(view.holder).is_some();
            list.push(Action {
                blocked: (!bound && !free).then_some(Reject::NoSlot.text()),
                ..Action::new(
                    ActionId::Shortcut,
                    if bound {
                        "Remove shortcut"
                    } else {
                        "Assign shortcut"
                    },
                )
            });
        }
    }
    if carried {
        list.push(Action::to(
            ActionId::Drop,
            "Drop",
            view.room(id, &[Grid::Ground], None),
        ));
    }
    list
}

/// What can be done with the parts of a thing put together from them.
fn part_actions(view: &View, id: ItemId, list: &mut Vec<Action>) {
    let label_of = |part: ItemId| {
        view.items
            .get(part)
            .map_or("", |item| view.defs.get(item.def).label.as_str())
    };
    let tree = fitting::parts(view.items, view.defs, id);
    // W2: replaced by the Modding screen. Until then every fitted part
    // has a line under "Remove part".
    if tree.len() > 1 {
        list.push(Action::new(ActionId::Parts, "Remove part"));
        for part in &tree[1..] {
            list.push(Action::new(ActionId::RemovePart(*part), label_of(*part)));
        }
    }
    // What a state's menu line says takes it to its next value.
    for part in &tree {
        let Some(item) = view.items.get(*part) else {
            continue;
        };
        for (state, def) in view.defs.get(item.def).states().iter().enumerate() {
            let (Some(menu), Some(now)) = (&def.menu, item.states.get(state)) else {
                continue;
            };
            let next = ((usize::from(*now) + 1) % def.values.len()) as u8;
            let change = (*part, state as u8, next);
            let size = fitting::footprint_if(view.items, view.defs, id, Some(change));
            let fits = fits_where_it_lies(
                view,
                id,
                turned(size, view.items.get(id).map_or(0, |i| i.turns)),
            );
            list.push(Action {
                blocked: (!fits).then_some(Reject::NoRoomToGrow.text()),
                ..Action::new(
                    ActionId::State(*part, state as u8, next),
                    &menu[usize::from(next)],
                )
            });
        }
    }
}

fn next_pose(poses: usize, pose: u8) -> u8 {
    ((usize::from(pose) + 1) % (poses + 1)) as u8
}

/// Whether an instance still fits where it is with another footprint.
pub(super) fn fits_where_it_lies(view: &View, id: ItemId, size: (u8, u8)) -> bool {
    let Some((grid, x, y)) = view.place_of(id) else {
        return true;
    };
    let Some(dims) = view.dims(grid) else {
        return false;
    };
    if u16::from(x) + u16::from(size.0) > u16::from(dims.0)
        || u16::from(y) + u16::from(size.1) > u16::from(dims.1)
    {
        return false;
    }
    let rect = (
        i32::from(x),
        i32::from(y),
        i32::from(size.0),
        i32::from(size.1),
    );
    !view
        .in_grid(grid)
        .into_iter()
        .filter(|(other, _)| *other != id)
        .any(|(_, (x, y, w, h))| {
            overlap(
                rect,
                (i32::from(x), i32::from(y), i32::from(w), i32::from(h)),
            )
        })
}

/// Where something handed to a holder went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Received {
    Hands,
    Stowed,
    /// Put on the ground in front of the holder.
    Ground,
}

/// Whether a holder's hands would take an instance of this definition:
/// it is carried by hand and they are empty.
pub fn hands_take(items: &Items, defs: &Definitions, holder: Holder, def: DefId) -> bool {
    defs.get(def).carried_by_hand() && items.in_hands(holder).is_none()
}

/// Hands a holder an instance that is out of the game (a part taken off
/// a vehicle): into both hands if it is carried so and they are empty,
/// else into the first cell with room, else onto the ground ahead.
pub fn receive(
    items: &mut Items,
    defs: &Definitions,
    ground: &Ground,
    holder: Holder,
    instance: Instance,
) -> Option<Received> {
    if hands_take(items, defs, holder, instance.def) {
        items.restore(instance, Location::Hands(holder))?;
        return Some(Received::Hands);
    }
    let stows = defs.get(instance.def).stows();
    let id = items.restore(instance, Location::World)?;
    let view = View {
        items,
        defs,
        ground,
        holder,
    };
    let mut places = view.pockets().to_vec();
    places.extend(view.zones(view.worn()));
    let room = if stows {
        view.room(id, &places, None)
    } else {
        None
    };
    match (room, items.get_mut(id)) {
        (Some((grid, x, y)), Some(item)) => {
            item.loc = Location::Cell(grid, x, y);
            Some(Received::Stowed)
        }
        _ => {
            items.drops.push((id, holder));
            Some(Received::Ground)
        }
    }
}

/// Does an action, working out where things go again first: places found
/// when the list was made may be stale.
pub fn commit(
    items: &mut Items,
    defs: &Definitions,
    ground: &mut Ground,
    holder: Holder,
    id: ItemId,
    action: ActionId,
) -> Result<(), Reject> {
    let view = View {
        items,
        defs,
        ground,
        holder,
    };
    let Some(found) = actions(&view, id).into_iter().find(|a| a.id == action) else {
        return Err(Reject::OutOfReach);
    };
    if found.blocked.is_some() {
        return Err(match action {
            ActionId::Shortcut => Reject::NoSlot,
            ActionId::Carry => Reject::HandsFull,
            ActionId::State(..) => Reject::NoRoomToGrow,
            _ => Reject::NoSpace,
        });
    }
    let turns = view.items.get(id).map_or(0, |item| item.turns);
    if let Some((grid, x, y)) = found.to {
        let moves = [Move {
            id,
            to: Dest::Cell(grid, i32::from(x), i32::from(y)),
            turns,
        }];
        return apply(items, defs, ground, holder, &moves);
    }
    match action {
        ActionId::Equip => {
            let mut moves = vec![Move {
                id,
                to: Dest::Worn,
                turns,
            }];
            if let Some(old) = found.replace {
                moves.push(swap_out(&view, old, id)?);
            }
            apply(items, defs, ground, holder, &moves)
        }
        ActionId::Shortcut => {
            if items.quick_slot_of(holder, id).is_some() {
                items.unlink(holder, id);
            } else {
                let slot = items.first_free_quick(holder).ok_or(Reject::NoSlot)?;
                items.link(holder, slot, id);
            }
            Ok(())
        }
        ActionId::Pose => {
            let item = items.get_mut(id).ok_or(Reject::OutOfReach)?;
            item.pose = next_pose(defs.get(item.def).poses.len(), item.pose);
            Ok(())
        }
        ActionId::Carry => {
            let item = items.get_mut(id).ok_or(Reject::OutOfReach)?;
            let was_world = item.loc == Location::World;
            item.loc = Location::Hands(holder);
            item.turns = 0;
            if was_world {
                ground.forget(id);
            }
            items.clean_quick();
            Ok(())
        }
        ActionId::PutDown => {
            let item = items.get_mut(id).ok_or(Reject::OutOfReach)?;
            item.loc = Location::World;
            items.placed.push((id, holder));
            Ok(())
        }
        ActionId::RemovePart(part) => {
            fitting::take_off(items, defs, ground, holder, part).map(|_| ())
        }
        ActionId::State(part, state, value) => {
            fitting::set_state(items, defs, ground, holder, part, state, value)
        }
        _ => Err(Reject::NotAMove),
    }
}
