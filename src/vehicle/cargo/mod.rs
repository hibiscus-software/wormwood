/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle carries (handoff V8). Each vehicle whose definition
//! has `cargo` owns a store of the inventory (`inventory::storage::store`):
//! its compartments, which take anything up to the payload, and a place
//! for each stowed tool, which takes that tool and nothing else. The
//! items in it are the inventory's; here is what the vehicle makes of
//! them: the weight on its body ([`Cargo`], read by `access::seats`),
//! who may get at it and when it is shut on them, the stowed tools drawn
//! at their sockets, and what is told to the rest of the game.
//!
//! What lies in the compartments is not drawn in the world: only the
//! stowed tools are. See `docs/decisions/0059-cargo.md`.

pub mod debug;
#[cfg(test)]
mod tests;

use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;

use crate::inventory::{
    Definitions as ItemDefs, Items,
    instance::{Holder, ItemId, Location},
    placement::Reject,
    scene::item_scene,
    storage::{Compartment, Store, StoreId},
    world::HolderPose,
};

use super::{
    Fitout, Panels, Preset, Vehicle, VehiclePose,
    definition::{Definitions, VehicleDef, cargo::CargoDef},
};

/// Someone stands on a floor when their eyes are this far above it,
/// metres.
const ABOARD_EYE: f32 = 0.8;
/// What is said as the cargo is shut on somebody.
pub const TOO_FAR: &str = "Too far";
pub const MOVING: &str = "Stop the vehicle";

/// The store that is a vehicle's.
pub fn store_of(vehicle: Entity) -> StoreId {
    StoreId(vehicle.to_bits())
}

/// A vehicle's load: what its store weighs on its body. Changed only
/// when what is in the store changes.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Cargo {
    pub store: StoreId,
    /// What lies in the compartments, kg.
    pub kg: f32,
    /// The loads on the body: place in the vehicle's frame, kg. The
    /// stowed tools' are differences from the vehicle as it is defined,
    /// which has each of them.
    pub loads: Vec<(Vec3, f32)>,
    /// What is in each place for a tool.
    pub stowed: Vec<Option<ItemId>>,
    /// Somebody has it open.
    pub open: bool,
}

/// Dead weight at the cargo's socket, kg: the debug panel's, for loads
/// that no set of items makes (a truck at its full payload).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Ballast(pub f32);

/// Somebody opened a vehicle's cargo, or it was shut (for the sounds,
/// handoff V9).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct CargoOpened {
    pub vehicle: Entity,
}

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct CargoClosed {
    pub vehicle: Entity,
}

/// Something went into a vehicle's compartments: by hand, by a drag on
/// the screen or by [`fill`].
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct CargoLoaded {
    pub vehicle: Entity,
    pub item: ItemId,
}

/// A tool went into its place, or came out of it.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ToolStowed {
    pub vehicle: Entity,
    /// Index into the cargo's `stowage`.
    pub place: usize,
    pub stowed: bool,
}

/// The model of a stowed tool, a child of the vehicle.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct StowedModel {
    pub place: usize,
    pub scene: String,
}

/// The cargo as whoever looks at the vehicle finds it: what
/// `access::target` needs to say what is offered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hold {
    /// The looker's eyes, in the vehicle's frame.
    pub eye: Vec3,
    pub speed_kmh: f32,
    /// Something is carried in both hands; why it cannot go in, if it
    /// cannot.
    pub carried: Option<Option<&'static str>>,
    /// For each place for a tool: it is full, and the looker carries a
    /// tool that goes there.
    pub places: Vec<(bool, bool)>,
}

impl Hold {
    pub fn of(
        def: &VehicleDef,
        items: &Items,
        defs: &ItemDefs,
        vehicle: Entity,
        holder: Holder,
        eye: Vec3,
        speed_kmh: f32,
    ) -> Option<Self> {
        let cargo = def.cargo.as_ref()?;
        let store = store_of(vehicle);
        items.store(store)?;
        let carried = items.in_hands(holder).map(|id| {
            items
                .place_in_store(defs, id, store, &cargo.open_compartments())
                .err()
                .map(Reject::text)
        });
        let places = (0..cargo.stowage.len())
            .map(|place| {
                (
                    stowed_in(items, store, cargo, place).is_some(),
                    tool_for(items, defs, holder, cargo, place).is_some(),
                )
            })
            .collect();
        Some(Self {
            eye,
            speed_kmh,
            carried,
            places,
        })
    }
}

/// Why the cargo cannot be got at by someone whose eyes are at `eye` in
/// the vehicle's frame: it moves, or its tailgate is shut and they do
/// not stand on its floor.
pub fn barred(def: &VehicleDef, panels: &Panels, eye: Vec3, speed_kmh: f32) -> Option<String> {
    let cargo = def.cargo.as_ref()?;
    if speed_kmh > cargo.still_below_kmh {
        return Some(MOVING.to_owned());
    }
    let at = def.rig.cargo.at;
    let aboard = cargo.floor.is_some_and(|floor| {
        eye.y > floor + ABOARD_EYE && eye.xz().distance(at.xz()) < cargo.reach
    });
    (!aboard && !gate_open(def, panels)).then(|| cargo.refusal.clone())
}

/// The cargo's panel stands out of the way.
pub fn gate_open(def: &VehicleDef, panels: &Panels) -> bool {
    let Some(cargo) = &def.cargo else {
        return false;
    };
    match def.rig.cargo.panel.and_then(|panel| panels.0.get(panel)) {
        Some(panel) if cargo.lies_open => panel.is_closed(),
        Some(panel) => panel.is_open(),
        None => true,
    }
}

/// What is in a place for a tool.
pub fn stowed_in(items: &Items, store: StoreId, cargo: &CargoDef, place: usize) -> Option<ItemId> {
    let compartment = cargo.stow_compartment(place);
    items
        .in_store(store)
        .find(|(at, _)| *at == compartment)
        .map(|(_, item)| item)
}

/// The tool a holder carries that goes in a place: in their grids
/// before their hands.
pub fn tool_for(
    items: &Items,
    defs: &ItemDefs,
    holder: Holder,
    cargo: &CargoDef,
    place: usize,
) -> Option<ItemId> {
    let takes = &cargo.stowage.get(place)?.takes;
    let carried = |hands: bool| {
        items
            .iter()
            .filter(|item| takes.contains(&defs.get(item.def).id))
            .filter(|item| !matches!(item.loc, Location::Fitted { .. }))
            .filter(|item| items.carried(item.id, holder))
            .find(|item| (item.loc == Location::Hands(holder)) == hands)
            .map(|item| item.id)
    };
    carried(false).or_else(|| carried(true))
}

/// The store a definition's cargo is: its compartments, then a place
/// for each tool, as big as the biggest tool it takes.
pub fn store(def: &VehicleDef, defs: &ItemDefs) -> Option<Store> {
    let cargo = def.cargo.as_ref()?;
    let mut compartments: Vec<Compartment> = cargo
        .compartments
        .iter()
        .map(|compartment| Compartment {
            name: compartment.name.clone(),
            size: compartment.cells,
            only: Vec::new(),
            counted: true,
            shut: false,
        })
        .collect();
    for place in &cargo.stowage {
        let only: Vec<_> = place.takes.iter().filter_map(|id| defs.find(id)).collect();
        let size = only.iter().fold((1, 1), |size: (u8, u8), id| {
            let (w, h) = defs.get(*id).size_in(0);
            (size.0.max(w), size.1.max(h))
        });
        compartments.push(Compartment {
            name: place.name.clone(),
            size,
            only,
            counted: false,
            shut: false,
        });
    }
    Some(Store::new(def.name.clone(), cargo.payload_kg, compartments))
}

/// Puts a new tool in each place of a vehicle's store that is empty and
/// that `wanted` names: the first kind the place takes. Says how many
/// went in.
pub fn stow_tools(
    items: &mut Items,
    defs: &ItemDefs,
    def: &VehicleDef,
    store: StoreId,
    wanted: impl Fn(usize) -> bool,
) -> usize {
    let Some(cargo) = &def.cargo else {
        return 0;
    };
    let mut made = 0;
    for (place, data) in cargo.stowage.iter().enumerate() {
        if !wanted(place) || stowed_in(items, store, cargo, place).is_some() {
            continue;
        }
        let Some(kind) = data.takes.first().and_then(|id| defs.find(id)) else {
            continue;
        };
        let id = items.create(defs, kind, 0, Location::World);
        match items.stow(defs, id, store, &[cargo.stow_compartment(place)]) {
            Ok(_) => made += 1,
            Err(_) => {
                items.take(id);
            }
        }
    }
    made
}

/// What [`fill`] did.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "handoff V11 places wrecks' loot with it")
)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filled {
    pub placed: Vec<ItemId>,
    /// What there was no room for, or what was too heavy, or no item at
    /// all: as it was asked for.
    pub left: Vec<String>,
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "handoff V11 places wrecks' loot with it")
)]
/// Fills a vehicle's cargo from a list of item ids, in order, each a new
/// instance of the first finish: a tool goes to its own place while that
/// is empty, everything else to the compartments. For whoever places
/// wrecks and their loot (handoff V11). The vehicle's store must be
/// there: it is from the moment the vehicle is spawned and its commands
/// are applied.
pub fn fill(
    items: &mut Items,
    defs: &ItemDefs,
    def: &VehicleDef,
    vehicle: Entity,
    list: &[&str],
) -> Filled {
    let mut filled = Filled::default();
    let store = store_of(vehicle);
    let Some(cargo) = def.cargo.as_ref().filter(|_| items.store(store).is_some()) else {
        filled.left = list.iter().map(|id| (*id).to_owned()).collect();
        return filled;
    };
    for &wanted in list {
        let Some(kind) = defs.find(wanted) else {
            filled.left.push(wanted.to_owned());
            continue;
        };
        let id = items.create(defs, kind, 0, Location::World);
        // Its own place first, then the compartments.
        let mut places: Vec<u8> = cargo
            .stowage
            .iter()
            .enumerate()
            .filter(|(_, place)| place.takes.iter().any(|takes| takes == wanted))
            .map(|(place, _)| cargo.stow_compartment(place))
            .collect();
        places.extend(cargo.open_compartments());
        match items.stow(defs, id, store, &places) {
            Ok(_) => filled.placed.push(id),
            Err(_) => {
                items.take(id);
                filled.left.push(wanted.to_owned());
            }
        }
    }
    filled
}

/// The loads a store makes on its vehicle's body, and what is stowed
/// where.
pub fn weigh(
    def: &VehicleDef,
    items: &Items,
    defs: &ItemDefs,
    store: StoreId,
    ballast: f32,
) -> Cargo {
    let mut cargo = Cargo {
        store,
        kg: 0.0,
        loads: Vec::new(),
        stowed: Vec::new(),
        open: items
            .store(store)
            .is_some_and(|store| store.open_to().next().is_some()),
    };
    let Some(data) = &def.cargo else {
        return cargo;
    };
    cargo.kg = items.store_weight(defs, store, true);
    if cargo.kg + ballast > 0.0 {
        cargo.loads.push((def.rig.cargo.at, cargo.kg + ballast));
    }
    // The vehicle as it is defined has its tools: one that is not
    // there is that much off its weight, as a part that is not fitted
    // is. A vehicle without fittings (a wreck) was never complete.
    let made_with = def.fittings.is_some();
    for (place, stow) in data.stowage.iter().enumerate() {
        let item = stowed_in(items, store, data, place);
        cargo.stowed.push(item);
        let there = item.map_or(0.0, |id| items.loaded_weight(defs, id));
        let made = stow
            .takes
            .first()
            .and_then(|id| defs.find(id))
            .filter(|_| made_with)
            .map_or(0.0, |id| defs.get(id).weight_kg);
        let kg = there - made;
        if kg != 0.0 {
            let (socket, _) = def.rig.cargo.stowage[place];
            let at = def.model.to_root(socket, |_, rest| *rest).translation;
            cargo.loads.push((at, kg));
        }
    }
    cargo
}

pub(super) fn build(app: &mut App) {
    app.add_message::<CargoOpened>()
        .add_message::<CargoClosed>()
        .add_message::<CargoLoaded>()
        .add_message::<ToolStowed>()
        .add_observer(add_cargo)
        .add_observer(remove_cargo)
        .add_systems(
            Update,
            (watch, reweigh, draw)
                .chain()
                .before(super::access::seats::carry)
                .after(super::lod::LevelSystems),
        );
    debug::build(app);
}

/// Gives a new vehicle its store, and a complete one its tools.
fn add_cargo(
    add: On<Add<Vehicle>>,
    mut commands: Commands,
    defs: Res<Definitions>,
    items: Option<ResMut<Items>>,
    item_defs: Option<Res<ItemDefs>>,
    vehicles: Query<(&Vehicle, Option<&Fitout>)>,
) {
    let (Some(mut items), Some(item_defs)) = (items, item_defs) else {
        return;
    };
    let Ok((vehicle, fitout)) = vehicles.get(add.entity) else {
        return;
    };
    let def = defs.get(vehicle.def);
    let Some(made) = store(def, &item_defs) else {
        return;
    };
    let id = store_of(add.entity);
    items.add_store(id, made);
    // Complete, it has its jack, its tool roll and its wheel wrench; bare
    // or made to order it has none, and a wreck starts empty.
    let complete = fitout.is_none_or(|fitout| fitout.0 == Preset::Complete);
    if complete && def.fittings.is_some() {
        stow_tools(&mut items, &item_defs, def, id, |_| true);
    }
    commands
        .entity(add.entity)
        .insert(weigh(def, &items, &item_defs, id, 0.0));
}

/// A vehicle that goes takes its store and all that is in it with it:
/// nothing is dropped, and no instance is left behind.
fn remove_cargo(gone: On<Remove<Cargo>>, cargos: Query<&Cargo>, items: Option<ResMut<Items>>) {
    let (Ok(cargo), Some(mut items)) = (cargos.get(gone.entity), items) else {
        return;
    };
    items.remove_store(cargo.store);
}

/// A vehicle whose cargo somebody may have open.
type Watched<'a> = (
    Entity,
    &'a Vehicle,
    &'a Transform,
    &'a Panels,
    Option<&'a LinearVelocity>,
);

/// Shuts a vehicle's cargo on whoever has it open and has walked off,
/// or whose vehicle has moved off or had its tailgate shut; and keeps
/// what is under a lid shut while the lid is down.
fn watch(
    defs: Res<Definitions>,
    items: Option<ResMut<Items>>,
    holders: Query<(&Holder, &HolderPose)>,
    vehicles: Query<Watched, With<Cargo>>,
) {
    let Some(mut items) = items else {
        return;
    };
    for (entity, vehicle, place, panels, velocity) in &vehicles {
        let def = defs.get(vehicle.def);
        let Some(cargo) = &def.cargo else {
            continue;
        };
        let id = store_of(entity);
        for (place_at, &(_, panel)) in def.rig.cargo.stowage.iter().enumerate() {
            let shut = panel.is_some_and(|panel| !panels.0[panel].is_open());
            let compartment = cargo.stow_compartment(place_at);
            // Asked first, so that the inventory is marked changed only
            // when a lid has moved.
            let is = items
                .store(id)
                .and_then(|store| store.compartments.get(usize::from(compartment)))
                .is_some_and(|compartment| compartment.shut);
            if is != shut {
                items.set_shut(id, compartment, shut);
            }
        }
        let open: Vec<Holder> = match items.store(id) {
            Some(store) => store.open_to().collect(),
            None => continue,
        };
        if open.is_empty() {
            continue;
        }
        let speed = velocity.map_or(0.0, |velocity| velocity.0.length() * 3.6);
        let into = place.compute_affine().inverse();
        let socket = place.transform_point(def.rig.cargo.at);
        for holder in open {
            let why = match holders.iter().find(|(found, _)| **found == holder) {
                None => Some(TOO_FAR.to_owned()),
                Some((_, pose)) if pose.chest.distance(socket) > cargo.reach => {
                    Some(TOO_FAR.to_owned())
                }
                Some((_, pose)) => barred(def, panels, into.transform_point3(pose.eye), speed),
            };
            if let Some(why) = why {
                items.close_store(holder, Some(&why));
            }
        }
    }
}

/// Brings each vehicle's [`Cargo`] in step with its store, and says what
/// went in and what was opened.
fn reweigh(
    defs: Res<Definitions>,
    items: Option<Res<Items>>,
    item_defs: Option<Res<ItemDefs>>,
    mut vehicles: Query<(Entity, &Vehicle, &mut Cargo, Option<&Ballast>)>,
    weighted: Query<(), Changed<Ballast>>,
    mut loaded: Local<bevy::platform::collections::HashMap<Entity, Vec<ItemId>>>,
    (mut opened, mut closed, mut went_in, mut tool): (
        MessageWriter<CargoOpened>,
        MessageWriter<CargoClosed>,
        MessageWriter<CargoLoaded>,
        MessageWriter<ToolStowed>,
    ),
) {
    let (Some(items), Some(item_defs)) = (items, item_defs) else {
        return;
    };
    // A vehicle not weighed yet is new.
    let all_known = vehicles
        .iter()
        .all(|(entity, ..)| loaded.contains_key(&entity));
    if !items.is_changed() && weighted.is_empty() && all_known {
        return;
    }
    loaded.retain(|entity, _| vehicles.contains(*entity));
    for (entity, vehicle, mut cargo, ballast) in &mut vehicles {
        let def = defs.get(vehicle.def);
        let Some(data) = &def.cargo else {
            continue;
        };
        let ballast = ballast.map_or(0.0, |ballast| ballast.0);
        let now = weigh(def, &items, &item_defs, cargo.store, ballast);
        // What lies in the compartments now that did not before.
        let counted = data.compartments.len() as u8;
        let inside: Vec<ItemId> = items
            .in_store(cargo.store)
            .filter(|(compartment, _)| *compartment < counted)
            .map(|(_, item)| item)
            .collect();
        let before = loaded.insert(entity, inside.clone());
        let new = before.is_none();
        if let Some(before) = before {
            for item in inside.iter().filter(|item| !before.contains(item)) {
                went_in.write(CargoLoaded {
                    vehicle: entity,
                    item: *item,
                });
            }
        }
        if *cargo == now {
            continue;
        }
        if cargo.open != now.open {
            if now.open {
                opened.write(CargoOpened { vehicle: entity });
            } else {
                closed.write(CargoClosed { vehicle: entity });
            }
        }
        if !new {
            for (place, (was, is)) in cargo.stowed.iter().zip(&now.stowed).enumerate() {
                if was.is_some() != is.is_some() {
                    tool.write(ToolStowed {
                        vehicle: entity,
                        place,
                        stowed: is.is_some(),
                    });
                }
            }
        }
        *cargo = now;
    }
}

/// A vehicle whose stowed tools may have changed.
type Stowed<'a> = (
    Entity,
    &'a Vehicle,
    &'a Cargo,
    &'a VehiclePose,
    Option<&'a Children>,
);

/// Where a stowed tool is drawn, in the vehicle's frame.
pub fn stowed_at(def: &VehicleDef, pose: &VehiclePose, place: usize) -> Transform {
    let Some(cargo) = &def.cargo else {
        return Transform::IDENTITY;
    };
    let data = &cargo.stowage[place];
    let (socket, _) = def.rig.cargo.stowage[place];
    let (x, y, z) = data.turn;
    pose.to_root(def, socket)
        * Transform::from_translation(Vec3::from(data.offset)).with_rotation(Quat::from_euler(
            EulerRot::XYZ,
            x.to_radians(),
            y.to_radians(),
            z.to_radians(),
        ))
}

/// Puts the model of each stowed tool at its socket, and takes away
/// that of a tool that is gone.
fn draw(
    mut commands: Commands,
    defs: Res<Definitions>,
    items: Option<Res<Items>>,
    item_defs: Option<Res<ItemDefs>>,
    vehicles: Query<Stowed, Changed<Cargo>>,
    models: Query<(Entity, &StowedModel)>,
) {
    let (Some(items), Some(item_defs)) = (items, item_defs) else {
        return;
    };
    for (entity, vehicle, cargo, pose, children) in &vehicles {
        let def = defs.get(vehicle.def);
        let mine: Vec<(Entity, &StowedModel)> = children
            .into_iter()
            .flatten()
            .filter_map(|child| models.get(*child).ok())
            .collect();
        for (place, item) in cargo.stowed.iter().enumerate() {
            let wanted = item.and_then(|id| items.get(id)).map(|item| {
                let models = item_defs.get(item.def).models(item.finish, 0);
                StowedModel {
                    place,
                    scene: models.world.clone().unwrap_or(models.inventory.clone()),
                }
            });
            let there = mine.iter().find(|(_, model)| model.place == place);
            if there.map(|(_, model)| *model) == wanted.as_ref() {
                continue;
            }
            if let Some((old, _)) = there {
                commands.entity(*old).despawn();
            }
            if let Some(model) = wanted {
                commands.spawn((
                    item_scene(&model.scene, stowed_at(def, pose, place)),
                    model,
                    ChildOf(entity),
                ));
            }
        }
    }
}
