/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Rounds and what holds them (handoff W4): stacks that merge and split,
//! cartons that are opened and emptied, magazines that are loaded and
//! unloaded a round at a time. The rules only: no screen, no clock but
//! the seconds a [`Job`] is stepped by. A round is never made or lost
//! here: it goes from one place to another.

use super::{
    defs::{DefId, Definitions},
    instance::{Holder, ItemId, Items, Known, Location},
    placement::{Dest, Move, Reject, apply},
    storage::{Grid, Ground, View},
};

/// The load a stack or a carton gives, while it has a round left.
pub fn gives(items: &Items, defs: &Definitions, source: ItemId) -> Option<DefId> {
    let item = items.get(source).filter(|item| item.count > 0)?;
    let def = defs.get(item.def);
    if def.ammo.is_some() {
        return Some(item.def);
    }
    defs.find(&def.carton.as_ref()?.round)
}

/// How many more rounds a magazine takes.
pub fn room(items: &Items, defs: &Definitions, magazine: ItemId) -> u16 {
    items.get(magazine).map_or(0, |item| {
        let holds = defs.get(item.def).magazine.as_ref();
        holds.map_or(0, |holds| {
            holds.capacity.saturating_sub(item.rounds.len() as u16)
        })
    })
}

/// Whether a magazine takes one more round of a load.
pub fn takes(
    items: &Items,
    defs: &Definitions,
    magazine: ItemId,
    load: DefId,
) -> Result<(), Reject> {
    let item = items.get(magazine).ok_or(Reject::OutOfReach)?;
    let holds = defs.get(item.def).magazine.as_ref();
    let holds = holds.ok_or(Reject::NotAMagazine)?;
    let ammo = defs.get(load).ammo.as_ref().ok_or(Reject::NotAmmo)?;
    if ammo.calibre != holds.calibre {
        return Err(Reject::WrongCalibre);
    }
    if item.rounds.len() >= usize::from(holds.capacity) {
        return Err(Reject::MagazineFull);
    }
    Ok(())
}

/// Takes one round out of a stack or a carton. A stack that gives its
/// last is gone; a carton is opened by it and stays, empty.
fn take_from(items: &mut Items, defs: &Definitions, source: ItemId) -> Option<DefId> {
    let load = gives(items, defs, source)?;
    let item = items.get_mut(source)?;
    item.count -= 1;
    if defs.get(item.def).carton.is_some() {
        item.opened = true;
    } else if item.count == 0 {
        items.discard(source);
    }
    Some(load)
}

/// Puts one round from a stack or a carton into a magazine, on top.
pub fn load_one(
    items: &mut Items,
    defs: &Definitions,
    magazine: ItemId,
    source: ItemId,
) -> Result<DefId, Reject> {
    let load = gives(items, defs, source).ok_or(Reject::NoRounds)?;
    takes(items, defs, magazine, load)?;
    take_from(items, defs, source).ok_or(Reject::NoRounds)?;
    let item = items.get_mut(magazine).ok_or(Reject::OutOfReach)?;
    item.rounds.push(load);
    // Whoever loads it has counted what went in.
    item.known = Known::Counted {
        rounds: item.rounds.len() as u16,
        since: 0,
    };
    Ok(load)
}

/// Takes the top round out of a magazine. It is in nobody's hands yet:
/// whoever asked puts it somewhere ([`stow`]).
pub fn unload_one(items: &mut Items, magazine: ItemId) -> Option<DefId> {
    let item = items.get_mut(magazine)?;
    let load = item.rounds.pop()?;
    if let Known::Counted { .. } = item.known {
        item.known = Known::Counted {
            rounds: item.rounds.len() as u16,
            since: 0,
        };
    }
    Some(load)
}

/// Where loose rounds go, in order: the holder's pockets, then the pack
/// they wear.
fn places(view: &View) -> Vec<Grid> {
    let mut places = view.pockets().to_vec();
    places.extend(view.zones(view.worn()));
    places
}

/// Gives a holder `count` loose rounds of a load: onto the stacks of it
/// they carry first, then as new stacks in the first cells with room.
/// What finds no room is put on the ground in front of them if `spill`,
/// and otherwise not given. Says how many were given.
pub fn stow(
    items: &mut Items,
    defs: &Definitions,
    ground: &Ground,
    holder: Holder,
    load: DefId,
    count: u16,
    spill: bool,
) -> u16 {
    let Some(most) = defs.get(load).ammo.as_ref().map(|ammo| ammo.stack) else {
        return 0;
    };
    let mut left = count;
    let mut stacks: Vec<((u8, u8, u8, u8), ItemId)> = items
        .iter()
        .filter(|item| item.def == load && item.count < most && items.carried(item.id, holder))
        .filter_map(|item| match item.loc {
            Location::Cell(Grid::Pocket(_, pocket), x, y) => Some(((0, pocket, y, x), item.id)),
            Location::Cell(Grid::Pack { compartment, .. }, x, y) => {
                Some(((1, compartment, y, x), item.id))
            }
            _ => None,
        })
        .collect();
    stacks.sort_unstable();
    for (_, id) in stacks {
        let Some(stack) = items.get_mut(id) else {
            continue;
        };
        let add = left.min(most - stack.count);
        stack.count += add;
        left -= add;
        if left == 0 {
            return count;
        }
    }
    while left > 0 {
        let some = left.min(most);
        let id = items.create(defs, load, 0, Location::World);
        if let Some(stack) = items.get_mut(id) {
            stack.count = some;
        }
        let found = {
            let view = View {
                items,
                defs,
                ground,
                holder,
            };
            view.room(id, &places(&view), None)
        };
        match (found, items.get_mut(id)) {
            (Some((grid, x, y)), Some(stack)) => stack.loc = Location::Cell(grid, x, y),
            _ if spill => items.drops.push((id, holder)),
            _ => {
                items.discard(id);
                break;
            }
        }
        left -= some;
    }
    count - left
}

/// Lets loose rounds of a load fall to the ground in front of a holder
/// as one stack: what a hand does not catch (a live round thrown out of
/// a chamber).
pub fn let_fall(items: &mut Items, defs: &Definitions, holder: Holder, load: DefId, count: u16) {
    let Some(most) = defs.get(load).ammo.as_ref().map(|ammo| ammo.stack) else {
        return;
    };
    let id = items.create(defs, load, 0, Location::World);
    if let Some(stack) = items.get_mut(id) {
        stack.count = count.clamp(1, most);
    }
    items.drops.push((id, holder));
}

/// How full a magazine is, as somebody who has looked says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Estimate {
    Full,
    AboutHalf,
    NearlyEmpty,
    Empty,
}

impl Estimate {
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::AboutHalf => "About half",
            Self::NearlyEmpty => "Nearly empty",
            Self::Empty => "Empty",
        }
    }
}

/// A count is trusted until more than this many rounds have gone
/// since it was made.
pub const FORGOTTEN_AFTER: u16 = 3;
/// At least this share of what it holds is "Full", and at least this
/// "About half".
const FULL_SHARE: f32 = 0.8;
const HALF_SHARE: f32 = 0.3;

/// What its holder would say is in a magazine that holds `capacity`:
/// nothing if they never counted it, or have fired more than a few
/// rounds since.
pub fn estimate(known: Known, capacity: u16) -> Option<Estimate> {
    let Known::Counted { rounds, since } = known else {
        return None;
    };
    if since > FORGOTTEN_AFTER {
        return None;
    }
    let left = rounds.saturating_sub(since);
    let share = f32::from(left) / f32::from(capacity.max(1));
    Some(if left == 0 {
        Estimate::Empty
    } else if share >= FULL_SHARE {
        Estimate::Full
    } else if share >= HALF_SHARE {
        Estimate::AboutHalf
    } else {
        Estimate::NearlyEmpty
    })
}

/// The rounds of a calibre a holder carries outside a weapon: loose,
/// in cartons and in magazines, each counted once.
pub fn reserve(
    items: &Items,
    defs: &Definitions,
    holder: Holder,
    calibre: &str,
    weapon: ItemId,
) -> u32 {
    items
        .iter()
        .filter(|item| items.carried(item.id, holder) && items.whole(item.id) != weapon)
        .map(|item| {
            let def = defs.get(item.def);
            let loose = def
                .ammo
                .as_ref()
                .is_some_and(|ammo| ammo.calibre == calibre);
            let carton = def.carton.as_ref().is_some_and(|carton| {
                defs.find(&carton.round)
                    .and_then(|round| defs.get(round).ammo.as_ref())
                    .is_some_and(|ammo| ammo.calibre == calibre)
            });
            let magazine = def
                .magazine
                .as_ref()
                .is_some_and(|magazine| magazine.calibre == calibre);
            if loose || carton {
                u32::from(item.count)
            } else if magazine {
                item.rounds.len() as u32
            } else {
                0
            }
        })
        .sum()
}

/// Opens a carton. Says whether it was one that was shut.
pub fn open(items: &mut Items, defs: &Definitions, carton: ItemId) -> bool {
    match items.get_mut(carton) {
        Some(item) if defs.get(item.def).carton.is_some() && !item.opened => {
            item.opened = true;
            true
        }
        _ => false,
    }
}

/// Takes rounds out of a carton into the holder's stacks: as many as
/// there is room for. Says how many.
pub fn take_rounds(
    items: &mut Items,
    defs: &Definitions,
    ground: &Ground,
    holder: Holder,
    carton: ItemId,
) -> Result<u16, Reject> {
    let load = gives(items, defs, carton).ok_or(Reject::NoRounds)?;
    let item = items.get(carton).ok_or(Reject::OutOfReach)?;
    if defs.get(item.def).carton.is_none() {
        return Err(Reject::NotAMove);
    }
    let taken = stow(items, defs, ground, holder, load, item.count, false);
    if taken == 0 {
        return Err(Reject::NoSpace);
    }
    let item = items.get_mut(carton).ok_or(Reject::OutOfReach)?;
    item.count -= taken;
    item.opened = true;
    Ok(taken)
}

/// How many more rounds a stack takes.
fn stack_room(items: &Items, defs: &Definitions, stack: ItemId) -> u16 {
    items.get(stack).map_or(0, |item| {
        let ammo = defs.get(item.def).ammo.as_ref();
        ammo.map_or(0, |ammo| ammo.stack.saturating_sub(item.count))
    })
}

/// Whether one stack can be put onto another: the same load, with room.
pub fn merges(items: &Items, defs: &Definitions, from: ItemId, onto: ItemId) -> Result<(), Reject> {
    let (Some(a), Some(b)) = (items.get(from), items.get(onto)) else {
        return Err(Reject::OutOfReach);
    };
    if from == onto || a.def != b.def || defs.get(a.def).ammo.is_none() {
        return Err(Reject::NotAStack);
    }
    if stack_room(items, defs, onto) == 0 {
        return Err(Reject::StackFull);
    }
    Ok(())
}

/// Puts a stack onto another of its load: as much of it as goes. What is
/// left stays where it was. Says how many went.
pub fn merge(
    items: &mut Items,
    defs: &Definitions,
    from: ItemId,
    onto: ItemId,
) -> Result<u16, Reject> {
    merges(items, defs, from, onto)?;
    let some = stack_room(items, defs, onto).min(items.get(from).map_or(0, |item| item.count));
    if let Some(stack) = items.get_mut(onto) {
        stack.count += some;
    }
    let left = items.get_mut(from).map_or(0, |stack| {
        stack.count -= some;
        stack.count
    });
    if left == 0 {
        items.discard(from);
    }
    Ok(some)
}

/// Takes `count` rounds off a stack as a stack of their own: at a cell,
/// or in the first room there is (the grid it lies in, the pockets, the
/// pack, the ground).
pub fn split(
    items: &mut Items,
    defs: &Definitions,
    ground: &mut Ground,
    holder: Holder,
    stack: ItemId,
    count: u16,
    to: Option<(Grid, i32, i32)>,
) -> Result<ItemId, Reject> {
    let item = items.get(stack).ok_or(Reject::OutOfReach)?;
    if defs.get(item.def).ammo.is_none() || count == 0 || count >= item.count {
        return Err(Reject::NotAStack);
    }
    let (def, loc) = (item.def, item.loc);
    // The new stack begins where the old one is, so that it is within
    // reach as the old one is, and is moved from there as anything is.
    let new = items.create(defs, def, 0, loc);
    let at_ground = ground.cell(stack);
    if let Some(cell) = at_ground {
        ground.put(new, cell);
    }
    let found = to.or_else(|| {
        let view = View {
            items,
            defs,
            ground,
            holder,
        };
        let mut grids: Vec<Grid> = view
            .place_of(stack)
            .map(|(grid, ..)| grid)
            .into_iter()
            .collect();
        grids.extend(places(&view));
        grids.push(Grid::Ground);
        let (grid, x, y) = view.room(new, &grids, None)?;
        Some((grid, i32::from(x), i32::from(y)))
    });
    let moved = found.ok_or(Reject::NoSpace).and_then(|(grid, x, y)| {
        let moves = [Move {
            id: new,
            to: Dest::Cell(grid, x, y),
            turns: 0,
        }];
        apply(items, defs, ground, holder, &moves)
    });
    if let Err(reject) = moved {
        ground.forget(new);
        items.discard(new);
        return Err(reject);
    }
    if let Some(taken) = items.get_mut(new) {
        taken.count = count;
    }
    if let Some(left) = items.get_mut(stack) {
        left.count -= count;
    }
    Ok(new)
}

/// What a magazine can be loaded from: for each load it takes, the first
/// stack or carton of it within reach, those the holder carries before
/// those on the ground, in the order of the loads' names.
pub fn sources(view: &View, magazine: ItemId) -> Vec<(ItemId, DefId)> {
    let Some(holds) = view
        .items
        .get(magazine)
        .and_then(|item| view.defs.get(item.def).magazine.as_ref())
    else {
        return Vec::new();
    };
    let mut found: Vec<(bool, ItemId, DefId)> = Vec::new();
    for item in view.items.iter() {
        if matches!(item.loc, Location::Fitted { .. }) || !view.reach(item.id) {
            continue;
        }
        let Some(load) = gives(view.items, view.defs, item.id) else {
            continue;
        };
        let fits = view.defs.get(load).ammo.as_ref();
        if fits.is_none_or(|ammo| ammo.calibre != holds.calibre) {
            continue;
        }
        let carried = view.carried(item.id);
        match found.iter_mut().find(|(.., other)| *other == load) {
            Some(first) if carried && !first.0 => *first = (carried, item.id, load),
            Some(_) => {}
            None => found.push((carried, item.id, load)),
        }
    }
    found.sort_by(|a, b| view.defs.get(a.2).label.cmp(&view.defs.get(b.2).label));
    found.into_iter().map(|(_, id, load)| (id, load)).collect()
}

/// How long a round takes to go in or come out, seconds
/// (`assets/data/inventory.ron`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub load: f32,
    /// From a carton whose rounds are on clips.
    pub clip_load: f32,
    pub unload: f32,
}

/// What a job does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Load { magazine: ItemId, source: ItemId },
    Unload { magazine: ItemId },
}

impl Work {
    pub fn magazine(self) -> ItemId {
        match self {
            Self::Load { magazine, .. } | Self::Unload { magazine } => magazine,
        }
    }
}

/// A round that a job moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    Loaded { magazine: ItemId, load: DefId },
    Unloaded { magazine: ItemId, load: DefId },
}

/// Rounds going into a magazine or coming out of it, one at a time. It
/// is stopped by dropping it: what has gone in stays in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Job {
    pub work: Work,
    /// Where the magazine and the source were when it began: moved, the
    /// job is over.
    at: (Location, Option<Location>),
    /// Seconds into the round that is on its way.
    into: f32,
    /// What that round takes.
    round: f32,
    pub moved: u16,
    /// How many it set out to move.
    pub total: u16,
}

impl Job {
    /// Begins a job, if there is anything for it to do.
    pub fn start(view: &View, work: Work) -> Result<Self, Reject> {
        let magazine = work.magazine();
        let item = view.items.get(magazine).ok_or(Reject::OutOfReach)?;
        if !view.reach(magazine) || matches!(item.loc, Location::Fitted { .. }) {
            return Err(Reject::OutOfReach);
        }
        let (from, total) = match work {
            Work::Load { source, .. } => {
                if !view.reach(source) {
                    return Err(Reject::OutOfReach);
                }
                let load = gives(view.items, view.defs, source).ok_or(Reject::NoRounds)?;
                takes(view.items, view.defs, magazine, load)?;
                let from = view.items.get(source).ok_or(Reject::OutOfReach)?;
                let room = room(view.items, view.defs, magazine);
                (Some(from.loc), room.min(from.count))
            }
            Work::Unload { .. } => {
                if item.rounds.is_empty() {
                    return Err(Reject::MagazineEmpty);
                }
                (None, item.rounds.len() as u16)
            }
        };
        Ok(Self {
            work,
            at: (item.loc, from),
            into: 0.0,
            round: 0.0,
            moved: 0,
            total,
        })
    }

    /// How far along the whole job is, 0 to 1.
    pub fn progress(&self) -> f32 {
        let part = if self.round > 0.0 {
            (self.into / self.round).clamp(0.0, 1.0)
        } else {
            0.0
        };
        ((f32::from(self.moved) + part) / f32::from(self.total.max(1))).clamp(0.0, 1.0)
    }

    /// What a round takes now.
    fn seconds(&self, items: &Items, defs: &Definitions, timing: Timing) -> f32 {
        match self.work {
            Work::Unload { .. } => timing.unload,
            Work::Load { source, .. } => {
                let clipped = items
                    .get(source)
                    .and_then(|item| defs.get(item.def).carton.as_ref())
                    .is_some_and(|carton| carton.clip.is_some());
                if clipped {
                    timing.clip_load
                } else {
                    timing.load
                }
            }
        }
        .max(1e-3)
    }

    /// Whether the job can go on: both things are where they were and
    /// there is a round to move and room for it.
    fn holds(&self, items: &Items, defs: &Definitions) -> bool {
        let magazine = self.work.magazine();
        if items.get(magazine).is_none_or(|item| item.loc != self.at.0) {
            return false;
        }
        match self.work {
            Work::Unload { .. } => items
                .get(magazine)
                .is_some_and(|item| !item.rounds.is_empty()),
            Work::Load { source, .. } => {
                items.get(source).map(|item| item.loc) == self.at.1
                    && gives(items, defs, source)
                        .is_some_and(|load| takes(items, defs, magazine, load).is_ok())
            }
        }
    }

    /// Carries the job on by `seconds`. Says which rounds it moved and
    /// whether it goes on.
    pub fn step(
        &mut self,
        seconds: f32,
        items: &mut Items,
        defs: &Definitions,
        ground: &Ground,
        holder: Holder,
        timing: Timing,
    ) -> (Vec<Moved>, bool) {
        let mut moved = Vec::new();
        self.into += seconds;
        loop {
            if !self.holds(items, defs) {
                return (moved, false);
            }
            self.round = self.seconds(items, defs, timing);
            if self.into < self.round {
                return (moved, true);
            }
            self.into -= self.round;
            let magazine = self.work.magazine();
            match self.work {
                Work::Load { source, .. } => match load_one(items, defs, magazine, source) {
                    Ok(load) => moved.push(Moved::Loaded { magazine, load }),
                    Err(_) => return (moved, false),
                },
                Work::Unload { .. } => match unload_one(items, magazine) {
                    Some(load) => {
                        stow(items, defs, ground, holder, load, 1, true);
                        moved.push(Moved::Unloaded { magazine, load });
                    }
                    None => return (moved, false),
                },
            }
            self.moved += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::fitting;

    const WHO: Holder = Holder(0);
    const TIMING: Timing = Timing {
        load: 0.45,
        clip_load: 0.2,
        unload: 0.3,
    };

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

        fn def(&self, id: &str) -> DefId {
            self.defs.find(id).unwrap()
        }

        /// One of a definition on the ground within reach.
        fn lay(&mut self, id: &str) -> ItemId {
            let def = self.def(id);
            let made = self.items.create(&self.defs, def, 0, Location::World);
            assert!(self.ground.admit(&self.items, &self.defs, made));
            made
        }

        fn stack(&mut self, load: &str, count: u16) -> ItemId {
            let id = self.lay(load);
            self.items.get_mut(id).unwrap().count = count;
            id
        }

        fn magazine(&mut self) -> ItemId {
            self.lay("MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK")
        }

        fn view(&self) -> View<'_> {
            View {
                items: &self.items,
                defs: &self.defs,
                ground: &self.ground,
                holder: WHO,
            }
        }

        fn count(&self, id: ItemId) -> u16 {
            self.items.get(id).map_or(0, |item| item.count)
        }

        fn rounds(&self, id: ItemId) -> Vec<DefId> {
            self.items.get(id).unwrap().rounds.clone()
        }

        /// Every round there is of each load, wherever it is.
        fn census(&self) -> Vec<(DefId, u32)> {
            let mut all: std::collections::BTreeMap<DefId, u32> = Default::default();
            for item in self.items.iter() {
                let def = self.defs.get(item.def);
                if def.ammo.is_some() {
                    *all.entry(item.def).or_default() += u32::from(item.count);
                }
                if let Some(carton) = &def.carton {
                    *all.entry(self.def(&carton.round)).or_default() += u32::from(item.count);
                }
                for load in &item.rounds {
                    *all.entry(*load).or_default() += 1;
                }
            }
            all.into_iter().collect()
        }

        fn run(&mut self, job: &mut Job, seconds: f32, step: f32) -> (usize, bool) {
            let (mut moved, mut going) = (0, true);
            let mut left = seconds;
            while left > 1e-6 && going {
                let (some, on) = job.step(
                    step.min(left),
                    &mut self.items,
                    &self.defs,
                    &self.ground,
                    WHO,
                    TIMING,
                );
                moved += some.len();
                going = on;
                left -= step;
            }
            (moved, going)
        }
    }

    /// The shipped loads read as the handoff's table has them, and the
    /// cartons hold their load.
    #[test]
    fn the_loads_read() {
        let bench = Bench::new();
        let loads = [
            ("M193", 3.56, 990.0, 0.130, 57.0, 23.0, false),
            ("M855", 4.02, 948.0, 0.151, 54.0, 31.0, false),
            ("M856", 4.13, 914.0, 0.140, 60.0, 18.0, true),
            ("M855A1", 4.02, 961.0, 0.152, 49.0, 44.0, false),
            ("M856A1", 3.63, 940.0, 0.140, 52.0, 38.0, true),
            ("M995", 3.37, 1013.0, 0.135, 42.0, 53.0, false),
            ("SSAAP", 3.43, 1013.0, 0.135, 38.0, 57.0, false),
        ];
        for (key, mass, speed, bc, damage, penetration, tracer) in loads {
            let def = bench.defs.get(bench.def(&format!("AMMO_556X45_{key}")));
            let ammo = def.ammo.as_ref().unwrap();
            assert_eq!(
                (ammo.mass_g, ammo.velocity_ms, ammo.bc_g7),
                (mass, speed, bc),
                "{key}"
            );
            assert_eq!((ammo.damage, ammo.penetration), (damage, penetration));
            assert_eq!(ammo.tracer.is_some(), tracer, "{key}");
            assert_eq!((ammo.stack, def.size), (60, (1, 1)));
            let light = matches!(key, "M193" | "M995" | "SSAAP");
            let grams = if light { 11.6 } else { 12.3 };
            assert!((def.weight_kg * 1000.0 - grams).abs() < 1e-3, "{key}");
            for (holds, size) in [(30, (1, 1)), (100, (2, 1)), (250, (2, 2))] {
                let carton = bench
                    .defs
                    .get(bench.def(&format!("AMMOBOX_556X45_{key}_{holds}")));
                assert_eq!(carton.size, size);
                let within = carton.carton.as_ref().unwrap();
                assert_eq!(
                    (within.holds, within.round.as_str()),
                    (holds, def.id.as_str())
                );
            }
        }
        let nickel = bench.defs.get(bench.def("AMMO_556X45_SSAAP"));
        assert_eq!(
            nickel.ammo.as_ref().unwrap().case,
            crate::inventory::defs::ammo::Case::Nickel
        );
    }

    /// Stacks of a load go together up to the most a cell holds, and one
    /// is split in two; other loads keep apart.
    #[test]
    fn stacks_merge_and_split() {
        let mut bench = Bench::new();
        let (a, b) = (
            bench.stack("AMMO_556X45_M855", 40),
            bench.stack("AMMO_556X45_M855", 35),
        );
        let other = bench.stack("AMMO_556X45_M193", 5);
        assert_eq!(
            merges(&bench.items, &bench.defs, other, a),
            Err(Reject::NotAStack)
        );
        assert_eq!(merge(&mut bench.items, &bench.defs, b, a), Ok(20));
        assert_eq!((bench.count(a), bench.count(b)), (60, 15));
        assert_eq!(
            merge(&mut bench.items, &bench.defs, b, a),
            Err(Reject::StackFull)
        );
        // The whole of a small one goes, and it is gone.
        let c = bench.stack("AMMO_556X45_M855", 10);
        assert_eq!(merge(&mut bench.items, &bench.defs, b, c), Ok(15));
        assert!(bench.items.get(b).is_none());
        assert_eq!(bench.count(c), 25);

        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        let half = split(items, defs, ground, WHO, c, 12, None).unwrap();
        assert_eq!((bench.count(c), bench.count(half)), (13, 12));
        // It lies on the ground beside the one it came from, within reach.
        assert!(bench.view().reach(half) && bench.ground.cell(half) != bench.ground.cell(c));
        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        assert_eq!(
            split(items, defs, ground, WHO, half, 12, None),
            Err(Reject::NotAStack)
        );
        assert_eq!(
            split(items, defs, ground, WHO, half, 0, None),
            Err(Reject::NotAStack)
        );
        // Onto a taken cell it is refused and nothing has changed.
        let taken = ground
            .cell(c)
            .map(|(x, y)| (Grid::Ground, i32::from(x), i32::from(y)));
        let before = items.len();
        assert_eq!(
            split(items, defs, ground, WHO, half, 5, taken),
            Err(Reject::Occupied)
        );
        assert_eq!((items.len(), bench.count(half)), (before, 12));
    }

    /// A stack weighs its rounds; a carton and a magazine what is in
    /// them besides themselves.
    #[test]
    fn weights_add_up() {
        let mut bench = Bench::new();
        let stack = bench.stack("AMMO_556X45_M855", 30);
        let light = bench.stack("AMMO_556X45_M193", 10);
        let kg = |bench: &Bench, id| Items::weight(&bench.defs, bench.items.get(id).unwrap());
        assert!((kg(&bench, stack) - 0.369).abs() < 1e-4);
        let carton = bench.lay("AMMOBOX_556X45_M855_100");
        assert!((kg(&bench, carton) - (0.06 + 1.23)).abs() < 1e-4);
        let magazine = bench.magazine();
        let empty = kg(&bench, magazine);
        for source in [stack, stack, light] {
            load_one(&mut bench.items, &bench.defs, magazine, source).unwrap();
        }
        assert!((kg(&bench, magazine) - (empty + 0.0123 * 2.0 + 0.0116)).abs() < 1e-5);
        assert!((kg(&bench, stack) - 0.0123 * 28.0).abs() < 1e-4);
        // Fitted to a rifle, its rounds are part of the rifle's weight.
        let builds = fitting::Builds::from_repository(&bench.defs);
        let rifle = fitting::assemble(&mut bench.items, &bench.defs, &builds.0[0], Location::World);
        let bare = fitting::weight(&bench.items, &bench.defs, rifle);
        let fitted = fitting::parts(&bench.items, &bench.defs, rifle)
            .into_iter()
            .find(|id| {
                bench
                    .defs
                    .get(bench.items.get(*id).unwrap().def)
                    .magazine
                    .is_some()
            })
            .unwrap();
        load_one(&mut bench.items, &bench.defs, fitted, stack).unwrap();
        let loaded = fitting::weight(&bench.items, &bench.defs, rifle);
        assert!((loaded - bare - 0.0123).abs() < 1e-5);
    }

    /// Rounds go in one at a time at the rate of what they come from,
    /// last in on top; mixed loads keep their order; a job that is left
    /// keeps what went in; a full magazine takes no more.
    #[test]
    fn a_magazine_is_loaded_and_unloaded_over_time() {
        let mut bench = Bench::new();
        let magazine = bench.magazine();
        let (m855, m193) = (bench.def("AMMO_556X45_M855"), bench.def("AMMO_556X45_M193"));
        let stack = bench.stack("AMMO_556X45_M855", 12);
        let work = Work::Load {
            magazine,
            source: stack,
        };
        let mut job = Job::start(&bench.view(), work).unwrap();
        assert_eq!(job.total, 12);
        // Two seconds at 0.45 s a round: four in, the fifth on its way.
        assert_eq!(bench.run(&mut job, 2.0, 1.0 / 60.0), (4, true));
        assert_eq!((bench.rounds(magazine).len(), bench.count(stack)), (4, 8));
        assert!((job.progress() - (4.0 + 0.2 / 0.45) / 12.0).abs() < 0.02);
        // Left there: what went in stays, and the rest is where it was.
        assert_eq!(bench.census(), [(m855, 12)]);

        // From a carton of thirty, on clips: 0.2 s a round, and it opens.
        let carton = bench.lay("AMMOBOX_556X45_M193_30");
        let work = Work::Load {
            magazine,
            source: carton,
        };
        let mut job = Job::start(&bench.view(), work).unwrap();
        assert_eq!(job.total, 26);
        assert_eq!(bench.run(&mut job, 1.01, 1.0 / 30.0), (5, true));
        let boxed = bench.items.get(carton).unwrap();
        assert!(boxed.opened && boxed.count == 25);
        // To the end: the magazine is full and the job is over.
        let (more, going) = bench.run(&mut job, 60.0, 1.0 / 144.0);
        assert_eq!((more, going), (21, false));
        let rounds = bench.rounds(magazine);
        assert_eq!(rounds.len(), 30);
        assert!(rounds[..4].iter().all(|load| *load == m855));
        assert!(rounds[4..].iter().all(|load| *load == m193));
        assert_eq!(bench.count(carton), 4);
        assert_eq!(
            Job::start(&bench.view(), work).unwrap_err(),
            Reject::MagazineFull
        );
        assert_eq!(
            bench.items.get(magazine).unwrap().known,
            Known::Counted {
                rounds: 30,
                since: 0
            }
        );

        // Out again, the top first, into stacks in the pockets.
        let mut job = Job::start(&bench.view(), Work::Unload { magazine }).unwrap();
        assert_eq!(bench.run(&mut job, 0.95, 1.0 / 60.0), (3, true));
        assert_eq!(bench.rounds(magazine).len(), 27);
        let pocketed: Vec<_> = bench
            .items
            .iter()
            .filter(|item| matches!(item.loc, Location::Cell(Grid::Pocket(..), ..)))
            .map(|item| (item.def, item.count))
            .collect();
        assert_eq!(pocketed, [(m193, 3)]);
        let (more, going) = bench.run(&mut job, 60.0, 1.0 / 60.0);
        assert_eq!((more, going), (27, false));
        assert!(bench.rounds(magazine).is_empty());
        assert_eq!(bench.census(), [(m193, 30), (m855, 12)]);
        // Moved while a job is on it, the job stops.
        let mut job = Job::start(
            &bench.view(),
            Work::Load {
                magazine,
                source: stack,
            },
        )
        .unwrap();
        bench.ground.forget(magazine);
        bench.items.get_mut(magazine).unwrap().loc = Location::Cell(Grid::Special(WHO, 0), 0, 0);
        assert_eq!(bench.run(&mut job, 5.0, 0.1), (0, false));
    }

    /// The wrong calibre and things that hold no rounds are refused.
    #[test]
    fn only_rounds_go_into_a_magazine() {
        let mut bench = Bench::new();
        let magazine = bench.magazine();
        let gauze = bench.lay("MED_DRESS_GAUZE");
        assert_eq!(
            load_one(&mut bench.items, &bench.defs, magazine, gauze),
            Err(Reject::NoRounds)
        );
        let stack = bench.stack("AMMO_556X45_M855", 3);
        assert_eq!(
            load_one(&mut bench.items, &bench.defs, stack, stack),
            Err(Reject::NotAMagazine)
        );
        // The last round of a stack takes the stack with it.
        for _ in 0..3 {
            load_one(&mut bench.items, &bench.defs, magazine, stack).unwrap();
        }
        assert!(bench.items.get(stack).is_none());
        // A carton that is emptied stays, open and at its own weight.
        let carton = bench.lay("AMMOBOX_556X45_M995_30");
        let taken = {
            let Bench {
                items,
                defs,
                ground,
            } = &mut bench;
            take_rounds(items, defs, ground, WHO, carton)
        };
        assert_eq!(taken, Ok(30));
        let empty = bench.items.get(carton).unwrap();
        assert!(empty.opened && empty.count == 0);
        assert!((Items::weight(&bench.defs, empty) - 0.03).abs() < 1e-6);
        assert_eq!(sources(&bench.view(), magazine).len(), 1);
    }

    /// Taking rounds from a carton fills the pockets and stops when
    /// there is no more room; the rest stays in the carton.
    #[test]
    fn a_carton_gives_what_there_is_room_for() {
        let mut bench = Bench::new();
        let carton = bench.lay("AMMOBOX_556X45_M855_250");
        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        assert!(open(items, defs, carton) && !open(items, defs, carton));
        // Four pocket cells of sixty.
        assert_eq!(take_rounds(items, defs, ground, WHO, carton), Ok(240));
        assert_eq!(
            take_rounds(items, defs, ground, WHO, carton),
            Err(Reject::NoSpace)
        );
        assert_eq!(bench.count(carton), 10);
        let m855 = bench.def("AMMO_556X45_M855");
        assert_eq!(bench.census(), [(m855, 250)]);
        // The magazine's loads within reach: one row a load, what is
        // carried before what lies about.
        let magazine = bench.magazine();
        bench.stack("AMMO_556X45_M193", 5);
        let found = sources(&bench.view(), magazine);
        let names: Vec<&str> = found
            .iter()
            .map(|(_, load)| bench.defs.get(*load).label.as_str())
            .collect();
        assert_eq!(names, ["M193", "M855"]);
        assert!(bench.items.carried(found[1].0, WHO));
    }

    /// Let go of over its own kind a stack joins it; with Ctrl held half
    /// of it goes to the cell; over a magazine rounds and cartons ask to
    /// be loaded, and anything else is in the way.
    #[test]
    fn rounds_are_dragged_together_apart_and_onto_a_magazine() {
        use crate::inventory::placement::{Plan, Target, apply_plan, formation, plan_at};
        let mut bench = Bench::new();
        let a = bench.stack("AMMO_556X45_M855", 20);
        let b = bench.stack("AMMO_556X45_M855", 50);
        let magazine = bench.magazine();
        let carton = bench.lay("AMMOBOX_556X45_M855_30");
        let gauze = bench.lay("MED_DRESS_GAUZE");
        let over = |bench: &Bench, id: ItemId, onto: ItemId, split: bool| {
            let (x, y) = bench.ground.cell(onto).unwrap();
            let mut group = formation(&bench.view(), &[id], id, (0, 0));
            group.split = split;
            let ground = Target::Grid(Grid::Ground);
            plan_at(&bench.view(), &group, ground, i32::from(x), i32::from(y))
        };
        let plan = over(&bench, a, b, false).unwrap();
        assert_eq!(plan, Plan::Merge { from: a, onto: b });
        assert_eq!(plan.label(), "Add to stack");
        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        apply_plan(items, defs, ground, WHO, &plan).unwrap();
        assert_eq!((bench.count(a), bench.count(b)), (10, 60));
        assert_eq!(over(&bench, a, b, false), Err(Reject::StackFull));

        // Half of it, to a free cell of the ground.
        let mut group = formation(&bench.view(), &[a], a, (0, 0));
        group.split = true;
        let plan = plan_at(&bench.view(), &group, Target::Grid(Grid::Ground), 7, 17).unwrap();
        let to = (Grid::Ground, 7, 17);
        assert_eq!(
            plan,
            Plan::Split {
                id: a,
                count: 5,
                to
            }
        );
        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        apply_plan(items, defs, ground, WHO, &plan).unwrap();
        let half = bench
            .ground
            .iter()
            .find(|(_, cell)| *cell == (7, 17))
            .unwrap()
            .0;
        assert_eq!((bench.count(a), bench.count(half)), (5, 5));

        // Onto a magazine: a job to be begun, not a move.
        let load = Plan::Load {
            magazine,
            source: a,
        };
        assert_eq!(over(&bench, a, magazine, false), Ok(load.clone()));
        let boxed = Plan::Load {
            magazine,
            source: carton,
        };
        assert_eq!(over(&bench, carton, magazine, false), Ok(boxed));
        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        assert_eq!(
            apply_plan(items, defs, ground, WHO, &load),
            Err(Reject::NotAMove)
        );
        assert_eq!(over(&bench, gauze, magazine, false), Err(Reject::Occupied));
        assert_eq!(over(&bench, magazine, a, false), Err(Reject::Occupied));
    }

    /// What the menu offers: a stack is split, a carton opened and
    /// emptied, a magazine loaded from each load within reach.
    #[test]
    fn the_menu_offers_what_rounds_do() {
        use crate::inventory::actions::{ActionId, actions, commit};
        let mut bench = Bench::new();
        let stack = bench.stack("AMMO_556X45_M855", 9);
        let single = bench.stack("AMMO_556X45_M193", 1);
        let carton = bench.lay("AMMOBOX_556X45_M856_100");
        let magazine = bench.magazine();
        let offered = |bench: &Bench, id: ItemId| -> Vec<(ActionId, String)> {
            actions(&bench.view(), id)
                .into_iter()
                .map(|action| (action.id, action.label))
                .collect()
        };
        let has = |bench: &Bench, id: ItemId, action: ActionId| {
            offered(bench, id).iter().any(|(other, _)| *other == action)
        };
        assert!(has(&bench, stack, ActionId::Split) && !has(&bench, single, ActionId::Split));
        assert!(has(&bench, carton, ActionId::OpenCarton));
        let loads: Vec<String> = offered(&bench, magazine)
            .into_iter()
            .filter(|(id, _)| matches!(id, ActionId::Load(_)))
            .map(|(_, label)| label)
            .collect();
        assert_eq!(loads, ["Load M193", "Load M855", "Load M856"]);
        assert!(!has(&bench, magazine, ActionId::Unload));

        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        commit(items, defs, ground, WHO, stack, ActionId::Split).unwrap();
        assert_eq!(bench.count(stack), 5);
        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        commit(items, defs, ground, WHO, carton, ActionId::OpenCarton).unwrap();
        assert!(!has(&bench, carton, ActionId::OpenCarton));
        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        commit(items, defs, ground, WHO, carton, ActionId::TakeRounds).unwrap();
        assert_eq!(bench.count(carton), 0);
        // An empty carton stays, and says why nothing more comes out.
        let Bench {
            items,
            defs,
            ground,
        } = &mut bench;
        assert_eq!(
            commit(items, defs, ground, WHO, carton, ActionId::TakeRounds),
            Err(Reject::NoRounds)
        );
        load_one(&mut bench.items, &bench.defs, magazine, stack).unwrap();
        assert!(has(&bench, magazine, ActionId::Unload));
    }

    /// A long run of every operation at random: no round is made or
    /// lost, no stack is over its size and no magazine over its own.
    #[test]
    fn nothing_is_lost_or_doubled() {
        let mut bench = Bench::new();
        let magazines = [bench.magazine(), bench.magazine(), bench.magazine()];
        bench.stack("AMMO_556X45_M855", 60);
        bench.stack("AMMO_556X45_M855", 17);
        bench.stack("AMMO_556X45_M856", 44);
        bench.stack("AMMO_556X45_M193", 60);
        bench.lay("AMMOBOX_556X45_M855A1_100");
        bench.lay("AMMOBOX_556X45_M856_30");
        let before = bench.census();
        let mut seed = 0x9e37_79b9_u32;
        let mut next = |most: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % most.max(1)
        };
        for _ in 0..4000 {
            let holders: Vec<ItemId> = bench
                .items
                .iter()
                .filter(|item| gives(&bench.items, &bench.defs, item.id).is_some())
                .map(|item| item.id)
                .collect();
            let stacks: Vec<ItemId> = holders
                .iter()
                .copied()
                .filter(|id| {
                    bench
                        .defs
                        .get(bench.items.get(*id).unwrap().def)
                        .ammo
                        .is_some()
                })
                .collect();
            let magazine = magazines[next(3)];
            let Bench {
                items,
                defs,
                ground,
            } = &mut bench;
            match next(6) {
                0 | 1 if !holders.is_empty() => {
                    let _ = load_one(items, defs, magazine, holders[next(holders.len())]);
                }
                2 => {
                    if let Some(load) = unload_one(items, magazine) {
                        assert_eq!(stow(items, defs, ground, WHO, load, 1, true), 1);
                    }
                }
                3 if stacks.len() > 1 => {
                    let (a, b) = (stacks[next(stacks.len())], stacks[next(stacks.len())]);
                    let _ = merge(items, defs, a, b);
                }
                4 if !stacks.is_empty() => {
                    let stack = stacks[next(stacks.len())];
                    let count = items.get(stack).unwrap().count;
                    let _ = split(
                        items,
                        defs,
                        ground,
                        WHO,
                        stack,
                        next(usize::from(count)) as u16,
                        None,
                    );
                }
                5 if !holders.is_empty() => {
                    let _ = take_rounds(items, defs, ground, WHO, holders[next(holders.len())]);
                }
                _ => {}
            }
            // What was dropped for want of room lies within reach again.
            for (id, _) in std::mem::take(&mut bench.items.drops) {
                bench.ground.admit(&bench.items, &bench.defs, id);
            }
        }
        assert_eq!(bench.census(), before);
        for item in bench.items.iter() {
            let def = bench.defs.get(item.def);
            if let Some(ammo) = &def.ammo {
                assert!(item.count >= 1 && item.count <= ammo.stack);
            }
            if let Some(holds) = &def.magazine {
                assert!(item.rounds.len() <= usize::from(holds.capacity));
            }
        }
    }
}
