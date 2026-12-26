/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle is made of that comes off by hand, and what is in it
//! (handoff V6). [`Parts`] is the truth: what sits in each slot of the
//! definition's `fittings`, the litres of fuel, coolant and oil, the
//! battery's charge and the jack. It is changed by the work done on the
//! vehicle (`work`), by the engine (fuel burnt, the battery charged) and
//! by the debug panel. [`PartsState`] is what everything else reads: it
//! is made from `Parts` once a fixed step and written by nothing else.
//!
//! A fitted part is the item instance itself, taken out of the
//! inventory's [`Items`] whole and given back as it was when it comes
//! off; a part the vehicle was made with has no instance until then.

pub mod status;
pub mod work;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

use crate::inventory::{
    Definitions as ItemDefs, Items,
    instance::{Instance, Location},
    scene::item_scene,
};

use super::{
    Drivetrain, LevelRig, RunningGear, Vehicle, VehicleControls, VehicleLod, VehiclePose,
    definition::{
        Definitions, VehicleDef,
        parts::{Drawn, Role},
    },
    wear::{
        Wear,
        health::{self, Health, Seen, Tyre},
    },
};
use crate::weather::WeatherState;

pub use work::{Handy, Job, Step, ToolsWaived};

/// A battery below this share of its charge makes no spark.
pub const SPARK_ABOVE: f32 = 0.02;
/// The starter gets nothing from a battery below the first share of its
/// charge and everything above the second.
const STARTER_CHARGE: (f32, f32) = (0.1, 0.6);
/// The loads on the body follow the fluids in steps of this many litres.
const LOAD_STEP: f32 = 0.5;

/// A part in its slot.
#[derive(Clone, Debug)]
pub struct Fit {
    /// Which of the slot's `fits` it is.
    pub kind: usize,
    /// 0 to 100, as the inventory has it.
    pub condition: f32,
    /// The instance that was fitted; none for a part the vehicle was made
    /// with, which gets one when it is taken off.
    pub instance: Option<Instance>,
    /// A tyre's puncture: seconds until it is flat, and flat at none.
    /// Nothing in a tyre that holds its air.
    pub puncture: Option<f32>,
}

impl Fit {
    /// A new part of the slot's first kind.
    pub fn new() -> Self {
        Self {
            kind: 0,
            condition: 100.0,
            instance: None,
            puncture: None,
        }
    }

    /// Its tyre has no air in it.
    pub fn flat(&self) -> bool {
        self.puncture.is_some_and(|left| left <= 0.0)
    }
}

impl Default for Fit {
    fn default() -> Self {
        Self::new()
    }
}

/// The share of the starter's torque a battery of this charge gives by
/// its charge alone.
pub fn charge_share(charge: f32) -> f32 {
    let (none, all) = STARTER_CHARGE;
    let share = ((charge - none) / (all - none)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// The jack under a corner.
#[derive(Clone, Debug)]
pub struct Jacked {
    pub wheel: usize,
    /// 0 just put under, 1 fully raised.
    pub raised: f32,
    pub instance: Option<Instance>,
}

/// What is fitted to a vehicle and what is in it.
#[derive(Component, Clone, Debug, Default)]
pub struct Parts {
    /// One for each of the fittings' slots.
    pub slots: Vec<Option<Fit>>,
    /// Litres in each tank: left, right.
    pub fuel: [f32; 2],
    /// Litres of coolant and of oil.
    pub coolant: f32,
    pub oil: f32,
    /// The fitted battery's charge, 0 to 1.
    pub charge: f32,
    pub jack: Option<Jacked>,
    /// What of its wear is not a part's own condition (handoff V7).
    pub wear: Wear,
}

/// The road wheels a bare vehicle is without: front left, rear right.
const BARE_WITHOUT: [usize; 2] = [0, 3];

/// A vehicle as it is made.
#[derive(Clone, Debug, PartialEq)]
pub enum Preset {
    /// Everything fitted, every fluid full, the battery charged.
    Complete,
    /// No battery, plugs or radiator, two road wheels gone, and nothing
    /// in the tanks, the radiator or the sump.
    Bare,
    Custom(Loadout),
}

/// What a custom vehicle has.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Loadout {
    /// The ids of the slots that are fitted.
    pub fitted: Vec<String>,
    pub fuel: [f32; 2],
    pub coolant: f32,
    pub oil: f32,
    pub charge: f32,
}

/// Put on a vehicle as it is spawned: what it is made with. Without one
/// it is complete.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Fitout(pub Preset);

impl Parts {
    pub fn new(def: &VehicleDef, preset: &Preset) -> Self {
        let slots = def.fittings.as_ref().map_or(&[][..], |f| &f.slots[..]);
        let tanks = def.chassis.as_ref().map_or([0.0; 2], |chassis| {
            [chassis.powertrain.tank(0), chassis.powertrain.tank(1)]
        });
        let (coolant, oil) = def.fittings.as_ref().map_or((0.0, 0.0), |fittings| {
            (fittings.fluids.coolant_l, fittings.fluids.oil_l)
        });
        let new = Fit::new();
        let wear = Wear::new(def.wear.as_ref().map_or(0, |wear| wear.seed));
        match preset {
            Preset::Complete => Self {
                slots: vec![Some(new); slots.len()],
                fuel: tanks,
                coolant,
                oil,
                charge: 1.0,
                jack: None,
                wear,
            },
            // Two road wheels gone, on opposite corners, so that it
            // stands level on the other two and two drums.
            Preset::Bare => Self {
                slots: slots
                    .iter()
                    .map(|slot| match slot.role {
                        Role::Wheel(wheel) if !BARE_WITHOUT.contains(&wheel) => Some(new.clone()),
                        Role::Spare => Some(new.clone()),
                        _ => None,
                    })
                    .collect(),
                wear,
                ..default()
            },
            Preset::Custom(loadout) => Self {
                slots: slots
                    .iter()
                    .map(|slot| loadout.fitted.contains(&slot.id).then(|| new.clone()))
                    .collect(),
                fuel: [
                    loadout.fuel[0].clamp(0.0, tanks[0]),
                    loadout.fuel[1].clamp(0.0, tanks[1]),
                ],
                coolant: loadout.coolant.clamp(0.0, coolant),
                oil: loadout.oil.clamp(0.0, oil),
                charge: loadout.charge.clamp(0.0, 1.0),
                jack: None,
                wear,
            },
        }
    }

    /// Whether the part of this role is there: every one of them, where
    /// the vehicle has several slots for it. A vehicle with no slot for
    /// it has it built in.
    pub fn has(&self, def: &VehicleDef, role: Role) -> bool {
        def.fittings.as_ref().is_none_or(|fittings| {
            fittings
                .roles(role)
                .all(|slot| self.slots.get(slot).is_some_and(Option::is_some))
        })
    }

    /// Fits a new part of the slot's first kind, or takes what is there
    /// away for good: for the debug panel and the presets.
    pub fn set(&mut self, slot: usize, fitted: bool) {
        self.slots[slot] = fitted.then(Fit::new);
    }
}

/// What the rest of the game reads of a vehicle's parts. Written here
/// and nowhere else: handoffs V7 (wear), V8 (cargo) and V11 (wrecks)
/// read this and change [`Parts`].
#[derive(Component, Clone, Debug, PartialEq)]
pub struct PartsState {
    /// The fitted battery's charge, 0 to 1.
    pub battery: Option<f32>,
    pub plugs: bool,
    pub radiator: bool,
    /// Litres in each tank: left, right.
    pub fuel: [f32; 2],
    /// Coolant and oil as shares of full, 0 to 1. No radiator holds no
    /// coolant.
    pub coolant: f32,
    pub oil: f32,
    /// One for each road wheel.
    pub wheels: Vec<bool>,
    pub spare: bool,
    /// The wheel the jack is under and how far it is raised, 0 to 1.
    pub jacked: Option<(usize, f32)>,
    pub overheating: bool,
    pub oil_low: bool,
    /// Each slot's condition, 0 to 100; none where nothing is fitted.
    pub condition: Vec<Option<f32>>,
    /// What the engine and its starter can do as they are (handoff V7).
    pub engine: Health,
    /// Each road wheel's tyre.
    pub tyres: Vec<Tyre>,
    /// Each headlamp is whole: left, right.
    pub lamps: [bool; 2],
}

impl PartsState {
    /// The state with the coolant at `temperature`, on a mild day, the
    /// choke where the engine wants it.
    pub fn of(def: &VehicleDef, parts: &Parts, temperature: f32) -> Self {
        let air_c = def
            .chassis
            .as_ref()
            .map_or(temperature, |chassis| chassis.powertrain.cooling.air_c);
        let choke = def.wear.as_ref().map_or(0.0, |wear| {
            health::wants(&wear.heat, &wear.choke, temperature, parts.wear.run_for)
        });
        Self::seen(
            def,
            parts,
            &Seen {
                engine_c: temperature,
                air_c,
                choke,
            },
        )
    }

    /// The state as the engine's heat, the air and the choke have it.
    pub fn seen(def: &VehicleDef, parts: &Parts, seen: &Seen) -> Self {
        let temperature = seen.engine_c;
        let fluids = def.fittings.as_ref().map(|fittings| &fittings.fluids);
        let radiator = parts.has(def, Role::Radiator);
        let share = |litres: f32, full: Option<f32>| match full {
            Some(full) => (litres / full).clamp(0.0, 1.0),
            None => 1.0,
        };
        let coolant = if radiator {
            share(parts.coolant, fluids.map(|fluids| fluids.coolant_l))
        } else {
            0.0
        };
        let oil = share(parts.oil, fluids.map(|fluids| fluids.oil_l));
        Self {
            battery: parts
                .has(def, Role::Battery)
                .then_some(parts.charge.clamp(0.0, 1.0)),
            plugs: parts.has(def, Role::Plugs),
            radiator,
            fuel: parts.fuel,
            coolant,
            oil,
            // A tyre run to nothing is no tyre: the corner is on its
            // drum.
            wheels: (0..def.wheels.nodes.len())
                .map(|wheel| {
                    let slot = def
                        .fittings
                        .as_ref()
                        .and_then(|f| f.role(Role::Wheel(wheel)));
                    match slot {
                        Some(slot) => parts
                            .slots
                            .get(slot)
                            .and_then(Option::as_ref)
                            .is_some_and(|fit| fit.condition > 0.0 || !fit.flat()),
                        None => true,
                    }
                })
                .collect(),
            spare: parts.has(def, Role::Spare),
            jacked: parts.jack.as_ref().map(|jack| (jack.wheel, jack.raised)),
            overheating: fluids.is_some_and(|fluids| temperature > fluids.overheat_c),
            oil_low: fluids.is_some_and(|fluids| oil < fluids.oil_low),
            condition: parts
                .slots
                .iter()
                .map(|slot| slot.as_ref().map(|fit| fit.condition))
                .collect(),
            engine: health::engine(def, parts, seen),
            tyres: health::tyres(def, parts),
            lamps: parts.wear.lamps_broken.map(|broken| !broken),
        }
    }

    /// The electrics have something to run on.
    pub fn live(&self) -> bool {
        self.battery.is_some_and(|charge| charge > SPARK_ABOVE)
    }

    /// There is a spark with the key on.
    pub fn sparks(&self) -> bool {
        self.live() && self.plugs
    }

    /// The share of the starter's torque the battery gives.
    pub fn starter(&self) -> f32 {
        self.engine.starter
    }
}

/// Work began on a slot, and ended: done, or given up.
#[derive(Message, Clone, Copy, Debug)]
pub struct PartWorkStarted {
    pub vehicle: Entity,
    pub job: Job,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PartWorkEnded {
    pub vehicle: Entity,
    pub job: Job,
    pub done: bool,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PartFitted {
    pub vehicle: Entity,
    pub slot: usize,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PartRemoved {
    pub vehicle: Entity,
    pub slot: usize,
}

/// The jack came up to its full height under this wheel's corner.
#[derive(Message, Clone, Copy, Debug)]
pub struct JackRaised {
    pub vehicle: Entity,
    pub wheel: usize,
}

/// The jack came down and out.
#[derive(Message, Clone, Copy, Debug)]
pub struct JackLowered {
    pub vehicle: Entity,
    pub wheel: usize,
}

/// A wheel went onto its hub.
#[derive(Message, Clone, Copy, Debug)]
pub struct WheelOnHub {
    pub vehicle: Entity,
    pub wheel: usize,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PourStarted {
    pub vehicle: Entity,
    pub job: Job,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct PourStopped {
    pub vehicle: Entity,
    pub job: Job,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SiphonStarted {
    pub vehicle: Entity,
    pub tank: usize,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SiphonStopped {
    pub vehicle: Entity,
    pub tank: usize,
}

/// The loads the parts and fluids make on the body, as differences from
/// the vehicle as it is defined (complete and full): place in the
/// vehicle's frame, kg.
pub fn part_loads(def: &VehicleDef, parts: &Parts) -> Vec<(Vec3, f32)> {
    let Some(fittings) = &def.fittings else {
        return Vec::new();
    };
    let mut loads = Vec::new();
    for (at, slot) in fittings.slots.iter().enumerate() {
        let fitted = parts
            .slots
            .get(at)
            .and_then(Option::as_ref)
            .map_or(0.0, |fit| slot.fits[fit.kind.min(slot.fits.len() - 1)].kg);
        let kg = fitted - slot.fits[0].kg;
        if kg != 0.0 {
            let socket = def.rig.fittings.slots[at].socket;
            let place = def.model.to_root(socket, |_, rest| *rest).translation;
            loads.push((place, kg));
        }
    }
    let fluids = &fittings.fluids;
    let tanks = def.chassis.as_ref().map_or([0.0; 2], |chassis| {
        [chassis.powertrain.tank(0), chassis.powertrain.tank(1)]
    });
    let (petrol, water, oil) = fluids.kg_per_l;
    // What is short of full, in whole steps: full is no load at all.
    let short = |litres: f32, full: f32| ((full - litres) / LOAD_STEP).round() * LOAD_STEP;
    let mut fluid = |place: (f32, f32, f32), litres: f32, full: f32, kg_per_l: f32| {
        let kg = -short(litres, full) * kg_per_l;
        if kg != 0.0 {
            loads.push((Vec3::from(place), kg));
        }
    };
    fluid(fluids.tanks_at[0], parts.fuel[0], tanks[0], petrol);
    fluid(fluids.tanks_at[1], parts.fuel[1], tanks[1], petrol);
    fluid(fluids.coolant_at, parts.coolant, fluids.coolant_l, water);
    fluid(fluids.oil_at, parts.oil, fluids.oil_l, oil);
    loads
}

/// The model of a part that is drawn by its own item, a child of the
/// vehicle.
#[derive(Component, Clone, Debug, PartialEq)]
struct SlotModel {
    slot: usize,
    scene: String,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<ToolsWaived>()
        .add_message::<PartWorkStarted>()
        .add_message::<PartWorkEnded>()
        .add_message::<PartFitted>()
        .add_message::<PartRemoved>()
        .add_message::<JackRaised>()
        .add_message::<JackLowered>()
        .add_message::<WheelOnHub>()
        .add_message::<PourStarted>()
        .add_message::<PourStopped>()
        .add_message::<SiphonStarted>()
        .add_message::<SiphonStopped>()
        .add_systems(FixedFirst, publish)
        .add_systems(
            Update,
            (draw_nodes, draw_items).after(super::lod::LevelSystems),
        );
}

/// Makes [`PartsState`] of [`Parts`], and tells the running gear which
/// wheels it has.
pub(super) fn publish(
    defs: Res<Definitions>,
    air: Option<Res<WeatherState>>,
    mut vehicles: Query<(
        &Vehicle,
        &Parts,
        &Drivetrain,
        &VehicleControls,
        &mut PartsState,
        &mut RunningGear,
    )>,
) {
    for (vehicle, parts, drivetrain, controls, mut state, mut gear) in &mut vehicles {
        let def = defs.get(vehicle.def);
        let air_c = match (&air, &def.chassis) {
            (Some(air), _) => air.temperature,
            (None, Some(chassis)) => chassis.powertrain.cooling.air_c,
            (None, None) => drivetrain.temperature,
        };
        let now = PartsState::seen(
            def,
            parts,
            &Seen {
                engine_c: drivetrain.temperature,
                air_c,
                choke: controls.choke,
            },
        );
        for (wheel, fitted) in gear.wheels.iter_mut().zip(&now.wheels) {
            if wheel.fitted != *fitted {
                wheel.fitted = *fitted;
            }
        }
        if *state != now {
            *state = now;
        }
    }
}

/// Shows and hides the nodes of the vehicle's own model that are parts,
/// at every detail level that is spawned.
fn draw_nodes(
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, Ref<Parts>, &VehicleLod)>,
    rigs: Query<Ref<LevelRig>>,
    mut shown: Query<&mut Visibility>,
) {
    for (vehicle, parts, lod) in &vehicles {
        let def = defs.get(vehicle.def);
        let Some(fittings) = &def.fittings else {
            continue;
        };
        for level in 0..def.levels() {
            let Some(rig) = lod.holder(level).and_then(|holder| rigs.get(holder).ok()) else {
                continue;
            };
            if !parts.is_changed() && !rig.is_changed() {
                continue;
            }
            for (at, slot) in fittings.slots.iter().enumerate() {
                let Drawn::Nodes(names) = &slot.drawn else {
                    continue;
                };
                let wanted = if parts.slots[at].is_some() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                for name in names {
                    // A wheel's node is among the wheels, the rest by name.
                    let wheel = def
                        .wheels
                        .nodes
                        .iter()
                        .position(|wheel| &wheel.node == name)
                        .and_then(|wheel| rig.wheels[wheel].wheel)
                        .map(|(entity, _)| entity);
                    let Some(entity) = wheel.or_else(|| rig.nodes.get(name).copied()) else {
                        continue;
                    };
                    if let Ok(mut visibility) = shown.get_mut(entity)
                        && *visibility != wanted
                    {
                        *visibility = wanted;
                    }
                }
            }
        }
    }
}

/// A vehicle whose parts have changed.
type Refitted<'a> = (
    Entity,
    &'a Vehicle,
    &'a Parts,
    &'a VehiclePose,
    Option<&'a Children>,
);

/// Puts the model of each part that is drawn by its item at its socket.
fn draw_items(
    mut commands: Commands,
    defs: Res<Definitions>,
    items: Option<Res<ItemDefs>>,
    vehicles: Query<Refitted, Changed<Parts>>,
    models: Query<(Entity, &SlotModel)>,
) {
    let Some(items) = items else {
        return;
    };
    for (entity, vehicle, parts, pose, children) in &vehicles {
        let def = defs.get(vehicle.def);
        let Some(fittings) = &def.fittings else {
            continue;
        };
        let mine: Vec<(Entity, &SlotModel)> = children
            .into_iter()
            .flatten()
            .filter_map(|child| models.get(*child).ok())
            .collect();
        for (at, slot) in fittings.slots.iter().enumerate() {
            let scene = match (&slot.drawn, &parts.slots[at]) {
                (Drawn::Item, Some(fit)) => {
                    let kind = &slot.fits[fit.kind.min(slot.fits.len() - 1)];
                    items.find(&kind.item).map(|id| {
                        let finish = fit.instance.as_ref().map_or(0, |item| item.finish);
                        let models = items.get(id).models(finish, 0);
                        models.world.clone().unwrap_or(models.inventory.clone())
                    })
                }
                _ => None,
            };
            let wanted = scene.map(|scene| SlotModel { slot: at, scene });
            let there = mine.iter().find(|(_, model)| model.slot == at);
            if there.map(|(_, model)| *model) == wanted.as_ref() {
                continue;
            }
            if let Some((old, _)) = there {
                commands.entity(*old).despawn();
            }
            if let Some(model) = wanted {
                let socket = def.rig.fittings.slots[at].socket;
                commands.spawn((
                    item_scene(&model.scene, pose.to_root(def, socket)),
                    model,
                    ChildOf(entity),
                ));
            }
        }
    }
}

/// Makes the instance of a part that comes off: the one that was fitted,
/// or a new one for a part the vehicle was made with. It is out of the
/// game until it is given to someone.
pub(crate) fn instance_of(
    items: &mut Items,
    defs: &ItemDefs,
    item: &str,
    fit: Option<Instance>,
) -> Option<Instance> {
    match fit {
        Some(instance) => Some(instance),
        None => {
            let id = items.create(defs, defs.find(item)?, 0, Location::World);
            items.take(id)
        }
    }
}
