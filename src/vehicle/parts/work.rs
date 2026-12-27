/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The work done on a vehicle by hand: fitting and removing parts, the
//! jack, pouring, siphoning and draining. What is offered for a slot or a
//! filler is worked out from the vehicle and what whoever looks at it has
//! to hand ([`Handy`]); a [`Job`] is then carried through by
//! [`advance`], a step at a time, by whoever does it (the player's
//! `interact::work`). Nothing here knows who that is.

use bevy::prelude::*;

use crate::inventory::{
    Definitions as ItemDefs, Items,
    actions::{hands_take, receive},
    defs::Fluid,
    instance::{Contents, Holder, Instance, ItemId, Location},
    storage::{Grid, Ground},
    world::WorldItem,
};

use super::{
    super::{
        Definitions, EngineState, Vehicle,
        definition::{
            VehicleDef,
            parts::{Fittings, Reservoir, Role, SlotDef},
        },
    },
    Fit, JackLowered, JackRaised, Jacked, PartFitted, PartRemoved, Parts, WheelOnHub, instance_of,
};

/// The debug panel's override: every tool counts as to hand.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolsWaived(pub bool);

/// One piece of work on a vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// Fit what is to hand to this slot, or take what is in it off.
    Fit(usize),
    Remove(usize),
    /// Wind the jack under this wheel's corner up, or down and out.
    Jack {
        wheel: usize,
        up: bool,
    },
    /// Pour from the can in the hands.
    Pour(Reservoir),
    /// Draw fuel out of this tank into the can in the hands.
    Siphon(usize),
    /// Let the coolant out onto the ground.
    Drain,
    /// Put an engine repair kit into the engine (handoff V7).
    RepairEngine,
    /// Patch the punctured tyre of the wheel in this slot.
    PatchTyre(usize),
}

/// How a job goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// It takes this many seconds and is then done at once.
    Timed(f32),
    /// It goes on by itself until it is done.
    Runs,
    /// It goes on only while the key is held.
    Held,
}

impl Job {
    pub fn pace(self, def: &VehicleDef) -> Pace {
        let slots = |slot: usize| def.fittings.as_ref().map(|fittings| &fittings.slots[slot]);
        let repairs = def.wear.as_ref().map(|wear| &wear.repairs);
        match self {
            Job::Fit(slot) => Pace::Timed(slots(slot).map_or(0.0, |slot| slot.fit_s)),
            Job::Remove(slot) => Pace::Timed(slots(slot).map_or(0.0, |slot| slot.remove_s)),
            Job::Jack { .. } => Pace::Runs,
            Job::Pour(_) | Job::Siphon(_) | Job::Drain => Pace::Held,
            Job::RepairEngine => Pace::Timed(repairs.map_or(0.0, |repairs| repairs.engine_s)),
            Job::PatchTyre(_) => Pace::Timed(repairs.map_or(0.0, |repairs| repairs.tyre_s)),
        }
    }

    /// What is said when the job ends, done or given up. Pouring and
    /// siphoning say their levels as they go and nothing after.
    pub fn ended(self, fittings: &Fittings, done: bool) -> Option<String> {
        let name = |slot: usize| fittings.slots.get(slot).map(|slot| slot.name.as_str());
        match self {
            Job::Pour(_) | Job::Siphon(_) | Job::Drain => None,
            _ if !done => Some("Stopped".to_owned()),
            Job::Fit(slot) => Some(format!("{} fitted", name(slot)?)),
            Job::Remove(slot) => Some(format!("{} removed", name(slot)?)),
            Job::Jack { up: true, .. } => Some("Jack raised".to_owned()),
            Job::Jack { up: false, .. } => Some("Jack lowered".to_owned()),
            Job::RepairEngine => Some("Engine repaired".to_owned()),
            Job::PatchTyre(_) => Some("Tyre patched".to_owned()),
        }
    }
}

/// How far a job has got.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    /// The share done, where the job has an end that can be seen coming.
    pub share: Option<f32>,
    /// What the prompt says meanwhile.
    pub text: String,
    pub done: bool,
}

/// What came of a step, for the messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Fitted(usize),
    Removed(usize),
    JackRaised(usize),
    JackLowered(usize),
    WheelOnHub(usize),
}

/// What whoever works on a vehicle has to hand.
#[derive(Clone, Copy)]
pub struct Handy<'a> {
    pub items: &'a Items,
    pub defs: &'a ItemDefs,
    pub holder: Holder,
    /// What lies within the tools' reach, nearest first, and then what
    /// is in the cargo and the tool places of the vehicle worked on
    /// (handoff V8).
    pub near: &'a [ItemId],
    /// Every tool counts as to hand.
    pub waived: bool,
}

impl<'a> Handy<'a> {
    /// The tool of this definition: looked for in the grids, then in the
    /// hands, then on the ground near by, then in the vehicle.
    pub fn tool(&self, id: &str) -> Option<ItemId> {
        let def = self.defs.find(id)?;
        let carried = |hands: bool| {
            self.items
                .iter()
                .filter(|item| item.def == def && self.items.carried(item.id, self.holder))
                .find(|item| (item.loc == Location::Hands(self.holder)) == hands)
                .map(|item| item.id)
        };
        carried(false).or_else(|| carried(true)).or_else(|| {
            self.near.iter().copied().find(|id| {
                self.items.get(*id).is_some_and(|item| {
                    item.def == def
                        && matches!(
                            item.loc,
                            Location::World | Location::Cell(Grid::Store { .. }, ..)
                        )
                })
            })
        })
    }

    /// What is carried in both hands.
    pub fn held(&self) -> Option<&'a Instance> {
        self.items
            .in_hands(self.holder)
            .and_then(|id| self.items.get(id))
    }

    /// The part to hand that fits a slot, and which of its kinds it is:
    /// what is in the hands first, then what is in the grids.
    pub fn part(&self, slot: &SlotDef) -> Option<(&'a Instance, usize)> {
        let kind = |item: &Instance| {
            let id = &self.defs.get(item.def).id;
            slot.fits.iter().position(|fits| &fits.item == id)
        };
        let carried = |hands: bool| {
            self.items
                .iter()
                .filter(|item| self.items.carried(item.id, self.holder))
                .filter(|item| (item.loc == Location::Hands(self.holder)) == hands)
                .find_map(|item| Some((item, kind(item)?)))
        };
        carried(true).or_else(|| carried(false))
    }

    /// Why the work cannot be done with what is to hand: the first tool
    /// that is missing.
    pub fn lacking(&self, tools: &[String]) -> Option<String> {
        if self.waived {
            return None;
        }
        tools
            .iter()
            .find(|tool| self.tool(tool).is_none())
            .map(|tool| needs(self.defs, tool))
    }
}

/// "Needs a wrench set".
fn needs(defs: &ItemDefs, tool: &str) -> String {
    let name = defs
        .find(tool)
        .map_or(tool.to_owned(), |def| defs.get(def).name.to_lowercase());
    format!("Needs a {name}")
}

/// One line the key offers: the job, its verb and why it cannot be done
/// now.
pub type Line = (Job, String, Option<String>);

fn jacked_up(parts: &Parts, wheel: usize) -> bool {
    parts
        .jack
        .as_ref()
        .is_some_and(|jack| jack.wheel == wheel && jack.raised >= 1.0)
}

/// What is offered for a slot.
pub fn slot_offers(def: &VehicleDef, parts: &Parts, hand: &Handy, slot: usize) -> Vec<Line> {
    let Some(fittings) = &def.fittings else {
        return Vec::new();
    };
    let data = &fittings.slots[slot];
    let name = data.name.to_lowercase();
    let on_jack = match data.role {
        Role::Wheel(wheel) if !jacked_up(parts, wheel) => Some("Jack it up first".to_owned()),
        _ => None,
    };
    let tools = || hand.lacking(&data.tools);
    match &parts.slots[slot] {
        Some(fit) => {
            let item = &data.fits[fit.kind.min(data.fits.len() - 1)].item;
            // What is carried by hand comes off into the hands.
            let full = hand.defs.find(item).is_some_and(|id| {
                hand.defs.get(id).carried_by_hand()
                    && !hands_take(hand.items, hand.defs, hand.holder, id)
            });
            let blocked = on_jack
                .clone()
                .or_else(tools)
                .or(full.then(|| "Hands full".to_owned()));
            let mut lines = vec![(Job::Remove(slot), format!("Remove {name}"), blocked)];
            // A punctured tyre is patched where it is, off the ground.
            if let (Some(wear), Some(_), Role::Wheel(_)) = (&def.wear, fit.puncture, data.role) {
                let repairs = &wear.repairs;
                let past = fit.condition <= 100.0 * repairs.tyre_least;
                let blocked = past
                    .then(|| "Tyre is past patching".to_owned())
                    .or(on_jack)
                    .or_else(tools)
                    .or_else(|| hand.lacking(std::slice::from_ref(&repairs.tyre_item)));
                lines.push((Job::PatchTyre(slot), "Patch tyre".to_owned(), blocked));
            }
            lines
        }
        None => {
            let blocked = match hand.part(data) {
                Some(_) => on_jack.or_else(tools),
                None => Some(format!("No {name} to fit")),
            };
            vec![(Job::Fit(slot), format!("Fit {name}"), blocked)]
        }
    }
}

/// What is offered at a road wheel for the jack. `held` says the vehicle
/// cannot roll: its handbrake is on or it is in gear.
pub fn jack_offers(
    def: &VehicleDef,
    parts: &Parts,
    hand: &Handy,
    wheel: usize,
    held: bool,
) -> Vec<Line> {
    let Some(fittings) = &def.fittings else {
        return Vec::new();
    };
    let up = Job::Jack { wheel, up: true };
    let down = Job::Jack { wheel, up: false };
    match &parts.jack {
        None => {
            let blocked = hand
                .lacking(std::slice::from_ref(&fittings.jack.item))
                .or((!held).then(|| "Set the handbrake".to_owned()));
            vec![(up, "Place jack".to_owned(), blocked)]
        }
        Some(jack) if jack.wheel == wheel => {
            let mut lines = Vec::new();
            if jack.raised < 1.0 {
                lines.push((up, "Raise jack".to_owned(), None));
            }
            let bare = !parts.has(def, Role::Wheel(wheel));
            lines.push((
                down,
                "Lower jack".to_owned(),
                bare.then(|| "No wheel on the hub".to_owned()),
            ));
            lines
        }
        Some(_) => vec![(
            up,
            "Place jack".to_owned(),
            Some("The jack is under another wheel".to_owned()),
        )],
    }
}

/// What is offered at the engine for a repair kit. `engine`: it runs,
/// and its coolant's temperature, °C. Nothing while it needs none.
pub fn repair_offers(
    def: &VehicleDef,
    parts: &Parts,
    hand: &Handy,
    (running, engine_c): (bool, f32),
) -> Vec<Line> {
    let Some(wear) = &def.wear else {
        return Vec::new();
    };
    let (repairs, state) = (&wear.repairs, &parts.wear);
    let wanted = state.seized || state.engine < repairs.engine_ceiling || state.oil_leak > 0.0;
    if !wanted {
        return Vec::new();
    }
    let blocked = running
        .then(|| "Stop the engine".to_owned())
        .or((engine_c > repairs.engine_cool_c).then(|| "Engine is too hot".to_owned()))
        .or_else(|| hand.lacking(&repairs.engine_tools))
        .or_else(|| hand.lacking(std::slice::from_ref(&repairs.engine_item)));
    vec![(Job::RepairEngine, "Repair engine".to_owned(), blocked)]
}

/// What a reservoir takes, what it is called and what it holds, litres.
fn reservoir(def: &VehicleDef, into: Reservoir) -> (Fluid, &'static str, f32) {
    let fluids = def.fittings.as_ref().map(|fittings| &fittings.fluids);
    match into {
        Reservoir::Fuel(tank) => {
            let train = def.chassis.as_ref().map(|chassis| &chassis.powertrain);
            (
                train.map_or(Fluid::Petrol, |train| train.fuel_kind.fluid()),
                "Tank",
                train.map_or(0.0, |train| train.tank(tank)),
            )
        }
        Reservoir::Coolant => (
            Fluid::Water,
            "Radiator",
            fluids.map_or(0.0, |fluids| fluids.coolant_l),
        ),
        Reservoir::Oil => (
            Fluid::Oil,
            "Engine",
            fluids.map_or(0.0, |fluids| fluids.oil_l),
        ),
    }
}

fn level(parts: &mut Parts, into: Reservoir) -> &mut f32 {
    match into {
        Reservoir::Fuel(tank) => &mut parts.fuel[tank.min(1)],
        Reservoir::Coolant => &mut parts.coolant,
        Reservoir::Oil => &mut parts.oil,
    }
}

/// A container counts as full, and a reservoir as empty, within this.
const DROP: f32 = 1e-3;

/// What is offered at a filler.
pub fn fill_offers(def: &VehicleDef, parts: &Parts, hand: &Handy, into: Reservoir) -> Vec<Line> {
    let Some(fittings) = &def.fittings else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    if into == Reservoir::Coolant && !parts.has(def, Role::Radiator) {
        return lines;
    }
    let (wanted, name, full) = reservoir(def, into);
    let now = *level(&mut parts.clone(), into);
    let can = hand.held().and_then(|item| {
        let holds = hand.defs.get(item.def).holds.as_ref()?;
        Some((item, holds, &hand.defs.get(item.def).label))
    });
    if let Some((item, holds, label)) = can {
        let blocked = if holds.density(wanted).is_none() {
            Some("Wrong fluid".to_owned())
        } else {
            match item.contents {
                None => Some(format!("{label} is empty")),
                Some(contents) if contents.fluid != wanted => Some("Wrong fluid".to_owned()),
                Some(_) if now >= full - DROP => Some(format!("{name} is full")),
                Some(_) => None,
            }
        };
        lines.push((Job::Pour(into), format!("Pour {}", wanted.name()), blocked));
        if let Reservoir::Fuel(tank) = into {
            let blocked = if holds.density(wanted).is_none() {
                Some("Wrong fluid".to_owned())
            } else if let Some(why) =
                hand.lacking(std::slice::from_ref(&fittings.fluids.siphon_tool))
            {
                Some(why)
            } else {
                match item.contents {
                    Some(contents) if contents.fluid != wanted => Some("Wrong fluid".to_owned()),
                    Some(contents) if contents.litres >= holds.litres - DROP => {
                        Some(format!("{label} is full"))
                    }
                    _ if now <= DROP => Some(format!("{name} is empty")),
                    _ => None,
                }
            };
            lines.push((Job::Siphon(tank), "Siphon petrol".to_owned(), blocked));
        }
    }
    if into == Reservoir::Coolant && now > DROP {
        lines.push((Job::Drain, "Drain coolant".to_owned(), None));
    }
    lines
}

/// A vehicle and whoever works on it, for a step of the work.
pub struct Bench<'a> {
    pub def: &'a VehicleDef,
    pub parts: &'a mut Parts,
    pub items: &'a mut Items,
    pub defs: &'a ItemDefs,
    pub ground: &'a Ground,
    pub holder: Holder,
    pub near: &'a [ItemId],
    pub waived: bool,
    /// The engine runs, and its coolant's temperature, °C.
    pub engine: (bool, f32),
}

impl Bench<'_> {
    /// Uses up the kit of this item that is to hand. With the tools
    /// waived a kit that is not there is not needed.
    fn spend(&mut self, item: &str) -> Result<(), String> {
        match self.hand().tool(item) {
            Some(id) => {
                self.items.take(id).ok_or(String::new())?;
                Ok(())
            }
            None if self.waived => Ok(()),
            None => Err(needs(self.defs, item)),
        }
    }

    fn hand(&self) -> Handy<'_> {
        Handy {
            items: self.items,
            defs: self.defs,
            holder: self.holder,
            near: self.near,
            waived: self.waived,
        }
    }

    /// Why a line is refused now, if it is.
    fn refusal(&self, lines: Vec<Line>, job: Job) -> Result<(), String> {
        match lines.into_iter().find(|(offered, ..)| *offered == job) {
            Some((_, _, None)) => Ok(()),
            Some((_, _, Some(why))) => Err(why),
            None => Err(String::new()),
        }
    }
}

/// Fits the part to hand to a slot: the instance leaves the inventory
/// and sits in the slot as it is.
pub fn fit(bench: &mut Bench, slot: usize) -> Result<Vec<Event>, String> {
    let lines = slot_offers(bench.def, bench.parts, &bench.hand(), slot);
    bench.refusal(lines, Job::Fit(slot))?;
    let fittings = bench.def.fittings.as_ref().ok_or(String::new())?;
    let data = &fittings.slots[slot];
    let (id, kind) = bench
        .hand()
        .part(data)
        .map(|(item, kind)| (item.id, kind))
        .ok_or(String::new())?;
    let instance = bench.items.take(id).ok_or(String::new())?;
    if data.role == Role::Battery {
        bench.parts.charge = instance.power.unwrap_or(1.0);
    }
    bench.parts.slots[slot] = Some(Fit {
        kind,
        condition: instance.condition,
        puncture: instance.puncture,
        instance: Some(instance),
    });
    let mut events = vec![Event::Fitted(slot)];
    if let Role::Wheel(wheel) = data.role {
        events.push(Event::WheelOnHub(wheel));
    }
    Ok(events)
}

/// Takes the part out of a slot and hands it over as it is: the same
/// instance that went in, in the state it is in now.
pub fn remove(bench: &mut Bench, slot: usize) -> Result<Vec<Event>, String> {
    let lines = slot_offers(bench.def, bench.parts, &bench.hand(), slot);
    bench.refusal(lines, Job::Remove(slot))?;
    let fittings = bench.def.fittings.as_ref().ok_or(String::new())?;
    let data = &fittings.slots[slot];
    let fit = bench.parts.slots[slot].take().ok_or(String::new())?;
    let item = &data.fits[fit.kind.min(data.fits.len() - 1)].item;
    let mut instance =
        instance_of(bench.items, bench.defs, item, fit.instance).ok_or(String::new())?;
    instance.condition = fit.condition;
    instance.puncture = fit.puncture;
    match data.role {
        Role::Battery => {
            instance.power = Some(bench.parts.charge);
            bench.parts.charge = 0.0;
        }
        // An undrained radiator spills what is in it.
        Role::Radiator => bench.parts.coolant = 0.0,
        _ => {}
    }
    receive(
        bench.items,
        bench.defs,
        bench.ground,
        bench.holder,
        instance,
    );
    Ok(vec![Event::Removed(slot)])
}

/// Puts an engine kit into the engine: its condition comes up by what
/// a kit restores, as far as the ceiling; a holed sump is mended; a
/// seized engine takes two kits and is then as good as one kit makes it.
pub fn repair_engine(bench: &mut Bench) -> Result<(), String> {
    let lines = repair_offers(bench.def, bench.parts, &bench.hand(), bench.engine);
    bench.refusal(lines, Job::RepairEngine)?;
    let repairs = &bench.def.wear.as_ref().ok_or(String::new())?.repairs;
    bench.spend(&repairs.engine_item)?;
    let state = &mut bench.parts.wear;
    state.oil_leak = 0.0;
    if state.seized {
        state.kits += 1;
        if state.kits >= 2 {
            state.seized = false;
            state.kits = 0;
            state.engine = repairs.engine_restores.min(repairs.engine_ceiling);
            (state.hot_for, state.dry_for) = (0.0, 0.0);
        }
    } else if state.engine < repairs.engine_ceiling {
        state.engine = (state.engine + repairs.engine_restores).min(repairs.engine_ceiling);
    }
    Ok(())
}

/// Patches the punctured tyre in a slot: it holds its air again, as
/// worn as it was.
pub fn patch_tyre(bench: &mut Bench, slot: usize) -> Result<(), String> {
    let lines = slot_offers(bench.def, bench.parts, &bench.hand(), slot);
    bench.refusal(lines, Job::PatchTyre(slot))?;
    let repairs = &bench.def.wear.as_ref().ok_or(String::new())?.repairs;
    bench.spend(&repairs.tyre_item)?;
    let fit = bench.parts.slots[slot].as_mut().ok_or(String::new())?;
    fit.puncture = None;
    Ok(())
}

/// Winds the jack a step up or down. Going up it is first put under,
/// which takes it out of the inventory; come all the way down it is
/// handed back.
fn jack(bench: &mut Bench, wheel: usize, up: bool, dt: f32) -> Result<(Step, Vec<Event>), String> {
    let fittings = bench.def.fittings.as_ref().ok_or(String::new())?;
    let rate = dt / fittings.jack.seconds;
    let mut events = Vec::new();
    if bench.parts.jack.is_none() {
        if !up {
            return Err(String::new());
        }
        let tool = bench.hand().tool(&fittings.jack.item);
        let instance = match tool {
            Some(id) => bench.items.take(id),
            None if bench.waived => None,
            None => return Err(needs(bench.defs, &fittings.jack.item)),
        };
        bench.parts.jack = Some(Jacked {
            wheel,
            raised: 0.0,
            instance,
        });
    }
    let bare = !bench.parts.has(bench.def, Role::Wheel(wheel));
    let Some(under) = bench.parts.jack.as_mut().filter(|jack| jack.wheel == wheel) else {
        return Err("The jack is under another wheel".to_owned());
    };
    let done = if up {
        under.raised = (under.raised + rate).min(1.0);
        under.raised >= 1.0
    } else {
        if bare {
            return Err("No wheel on the hub".to_owned());
        }
        under.raised = (under.raised - rate).max(0.0);
        under.raised <= 0.0
    };
    let share = if up { under.raised } else { 1.0 - under.raised };
    if done && up {
        events.push(Event::JackRaised(wheel));
    }
    if done && !up {
        let under = bench.parts.jack.take().ok_or(String::new())?;
        let item = &fittings.jack.item;
        if let Some(instance) = instance_of(bench.items, bench.defs, item, under.instance) {
            receive(
                bench.items,
                bench.defs,
                bench.ground,
                bench.holder,
                instance,
            );
        }
        events.push(Event::JackLowered(wheel));
    }
    Ok((
        Step {
            share: Some(share),
            text: if up { "Raising jack" } else { "Lowering jack" }.to_owned(),
            done,
        },
        events,
    ))
}

/// The can in the hands: its id, what it is called, what is in it and
/// how much it holds.
fn can(bench: &Bench) -> Option<(ItemId, String, Option<Contents>, f32)> {
    let item = bench.hand().held()?;
    let def = bench.defs.get(item.def);
    let holds = def.holds.as_ref()?;
    Some((item.id, def.label.clone(), item.contents, holds.litres))
}

/// A capacity as it is said: whole litres without a decimal.
pub(super) fn litres(full: f32) -> String {
    if full.fract().abs() < 0.05 {
        format!("{full:.0}")
    } else {
        format!("{full:.1}")
    }
}

fn levels(label: &str, in_can: f32, name: &str, now: f32, full: f32) -> String {
    format!(
        "{label} {in_can:.1} L, {name} {now:.1} / {} L",
        litres(full)
    )
}

/// Pours a step's worth out of the can in the hands. Stops when the can
/// is empty or the reservoir full.
pub fn pour(bench: &mut Bench, into: Reservoir, dt: f32) -> Result<Step, String> {
    let lines = fill_offers(bench.def, bench.parts, &bench.hand(), into);
    bench.refusal(lines, Job::Pour(into))?;
    let fluids = &bench.def.fittings.as_ref().ok_or(String::new())?.fluids;
    let (wanted, name, full) = reservoir(bench.def, into);
    let rate = match into {
        Reservoir::Fuel(_) => fluids.pour_fuel,
        Reservoir::Coolant => fluids.pour_water,
        Reservoir::Oil => fluids.pour_oil,
    };
    let (id, label, contents, _) = can(bench).ok_or(String::new())?;
    let in_can = contents.map_or(0.0, |contents| contents.litres);
    let now = level(bench.parts, into);
    let moved = (rate * dt).min(in_can).min(full - *now).max(0.0);
    *now += moved;
    let now = *now;
    let left = in_can - moved;
    bench.items.set_contents(
        bench.defs,
        id,
        Some(Contents {
            fluid: wanted,
            litres: left,
        }),
    );
    Ok(Step {
        share: None,
        text: levels(&label, left, name, now, full),
        done: left <= DROP || now >= full - DROP,
    })
}

/// Draws a step's worth of fuel out of a tank into the can in the hands.
/// Stops when the can is full or the tank empty.
pub fn siphon(bench: &mut Bench, tank: usize, dt: f32) -> Result<Step, String> {
    let into = Reservoir::Fuel(tank);
    let lines = fill_offers(bench.def, bench.parts, &bench.hand(), into);
    bench.refusal(lines, Job::Siphon(tank))?;
    let fluids = &bench.def.fittings.as_ref().ok_or(String::new())?.fluids;
    let (wanted, name, full) = reservoir(bench.def, into);
    let (id, label, contents, holds) = can(bench).ok_or(String::new())?;
    let in_can = contents.map_or(0.0, |contents| contents.litres);
    let now = level(bench.parts, into);
    let moved = (fluids.siphon * dt).min(*now).min(holds - in_can).max(0.0);
    *now -= moved;
    let now = *now;
    let filled = in_can + moved;
    bench.items.set_contents(
        bench.defs,
        id,
        Some(Contents {
            fluid: wanted,
            litres: filled.min(holds),
        }),
    );
    Ok(Step {
        share: None,
        text: levels(&label, filled, name, now, full),
        done: filled >= holds - DROP || now <= DROP,
    })
}

/// Lets a step's worth of coolant out onto the ground.
pub fn drain(bench: &mut Bench, dt: f32) -> Result<Step, String> {
    let fluids = &bench.def.fittings.as_ref().ok_or(String::new())?.fluids;
    let now = &mut bench.parts.coolant;
    *now = (*now - fluids.drain * dt).max(0.0);
    Ok(Step {
        share: Some(1.0 - *now / fluids.coolant_l),
        text: format!("Radiator {:.1} / {} L", *now, litres(fluids.coolant_l)),
        done: *now <= DROP,
    })
}

/// Carries a job a step on. `elapsed` is how long it has gone on with
/// this step in it.
pub fn advance(
    bench: &mut Bench,
    job: Job,
    elapsed: f32,
    dt: f32,
    events: &mut Vec<Event>,
) -> Result<Step, String> {
    let fittings = bench.def.fittings.as_ref().ok_or(String::new())?;
    let timed = |seconds: f32, doing: &str, slot: usize| Step {
        share: Some((elapsed / seconds).clamp(0.0, 1.0)),
        text: format!("{doing} {}", fittings.slots[slot].name.to_lowercase()),
        done: elapsed >= seconds,
    };
    match job {
        Job::Fit(slot) => {
            let step = timed(fittings.slots[slot].fit_s, "Fitting", slot);
            if step.done {
                events.extend(fit(bench, slot)?);
            } else {
                let lines = slot_offers(bench.def, bench.parts, &bench.hand(), slot);
                bench.refusal(lines, job)?;
            }
            Ok(step)
        }
        Job::Remove(slot) => {
            let step = timed(fittings.slots[slot].remove_s, "Removing", slot);
            if step.done {
                events.extend(remove(bench, slot)?);
            } else {
                let lines = slot_offers(bench.def, bench.parts, &bench.hand(), slot);
                bench.refusal(lines, job)?;
            }
            Ok(step)
        }
        Job::Jack { wheel, up } => {
            let (step, came) = jack(bench, wheel, up, dt)?;
            events.extend(came);
            Ok(step)
        }
        Job::Pour(into) => pour(bench, into, dt),
        Job::Siphon(tank) => siphon(bench, tank, dt),
        Job::Drain => drain(bench, dt),
        Job::RepairEngine => {
            let seconds = Job::RepairEngine.pace(bench.def);
            let Pace::Timed(seconds) = seconds else {
                return Err(String::new());
            };
            let done = elapsed >= seconds;
            if done {
                repair_engine(bench)?;
            } else {
                let lines = repair_offers(bench.def, bench.parts, &bench.hand(), bench.engine);
                bench.refusal(lines, job)?;
            }
            // A seized engine wants a second kit.
            let more = bench.parts.wear.seized && done;
            Ok(Step {
                share: Some((elapsed / seconds).clamp(0.0, 1.0)),
                text: if more {
                    "It needs another kit".to_owned()
                } else {
                    "Repairing engine".to_owned()
                },
                done,
            })
        }
        Job::PatchTyre(slot) => {
            let Pace::Timed(seconds) = job.pace(bench.def) else {
                return Err(String::new());
            };
            let done = elapsed >= seconds;
            if done {
                patch_tyre(bench, slot)?;
            } else {
                let lines = slot_offers(bench.def, bench.parts, &bench.hand(), slot);
                bench.refusal(lines, job)?;
            }
            Ok(Step {
                share: Some((elapsed / seconds).clamp(0.0, 1.0)),
                text: "Patching tyre".to_owned(),
                done,
            })
        }
    }
}

/// What is in a vehicle's cargo and its places for tools: it is to hand
/// for work on that vehicle, wherever whoever works carries nothing
/// (handoff V8).
pub fn in_vehicle(items: &Items, vehicle: Entity) -> impl Iterator<Item = ItemId> + '_ {
    items
        .in_store(crate::vehicle::cargo::store_of(vehicle))
        .map(|(_, id)| id)
}

/// What lies within `reach` of `at`, nearest first.
pub fn lying_near<'a>(
    lying: impl Iterator<Item = (&'a WorldItem, &'a Transform)>,
    at: Vec3,
    reach: f32,
) -> Vec<ItemId> {
    let mut near: Vec<(f32, ItemId)> = lying
        .map(|(item, place)| (place.translation.distance(at), item.0))
        .filter(|(distance, _)| *distance <= reach)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().map(|(_, id)| id).collect()
}

/// Carries a job on a vehicle a step on for `who`, with the whole world:
/// finds what is to hand, does the step and tells of what came of it.
pub fn work(
    world: &mut World,
    vehicle: Entity,
    who: Entity,
    job: Job,
    elapsed: f32,
    dt: f32,
) -> Result<Step, String> {
    let none = String::new;
    let def = world.get::<Vehicle>(vehicle).ok_or_else(none)?.def;
    let holder = *world.get::<Holder>(who).ok_or_else(none)?;
    let at = world.get::<Transform>(who).ok_or_else(none)?.translation;
    let ground = world.get::<Ground>(who).ok_or_else(none)?.clone();
    let mut parts = world.get::<Parts>(vehicle).ok_or_else(none)?.clone();
    let waived = world.resource::<ToolsWaived>().0;
    let engine = world
        .get::<EngineState>(vehicle)
        .map_or((false, 0.0), |state| (state.running, state.temperature));
    let reach = world
        .resource::<Definitions>()
        .get(def)
        .fittings
        .as_ref()
        .map_or(0.0, |fittings| fittings.tool_reach);
    let near = {
        let mut lying = world.query::<(&WorldItem, &Transform)>();
        let mut near = lying_near(lying.iter(world), at, reach);
        // The tools the vehicle carries are to hand for work on it.
        near.extend(in_vehicle(world.resource::<Items>(), vehicle));
        near
    };
    let mut events = Vec::new();
    let step = world.resource_scope(|world, mut items: Mut<Items>| {
        let defs = world.resource::<Definitions>();
        let mut bench = Bench {
            def: defs.get(def),
            parts: &mut parts,
            items: &mut items,
            defs: world.resource::<ItemDefs>(),
            ground: &ground,
            holder,
            near: &near,
            waived,
            engine,
        };
        advance(&mut bench, job, elapsed, dt, &mut events)
    });
    if let Some(mut now) = world.get_mut::<Parts>(vehicle) {
        *now = parts;
    }
    for event in events {
        match event {
            Event::Fitted(slot) => {
                world.write_message(PartFitted { vehicle, slot });
            }
            Event::Removed(slot) => {
                world.write_message(PartRemoved { vehicle, slot });
            }
            Event::JackRaised(wheel) => {
                world.write_message(JackRaised { vehicle, wheel });
            }
            Event::JackLowered(wheel) => {
                world.write_message(JackLowered { vehicle, wheel });
            }
            Event::WheelOnHub(wheel) => {
                world.write_message(WheelOnHub { vehicle, wheel });
            }
        }
    }
    step
}
