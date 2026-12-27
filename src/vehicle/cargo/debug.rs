/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Cargo page of the Vehicle tab (`vehicle::debug::panel`): what the
//! nearest vehicle carries and what it weighs, filling it to a chosen
//! weight and emptying it, dead weight for loads no items make, and each
//! stowed tool put in and taken out.

use bevy::prelude::*;
use imgui::{Drag, TreeNodeFlags, Ui};

use crate::inventory::{Definitions as ItemDefs, Items, instance::Location};

use super::{
    super::definition::{Definitions, VehicleDef},
    Ballast, Cargo, store_of, stow_tools, stowed_in,
};
use crate::vehicle::Vehicle;

/// What the page keeps between frames.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CargoPanel {
    /// The weight the next fill goes to, kg.
    fill_kg: f32,
}

impl Default for CargoPanel {
    fn default() -> Self {
        Self { fill_kg: 100.0 }
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<CargoPanel>();
}

/// Fills a vehicle's compartments with new vehicle parts and tools, the
/// heaviest that still goes in first, until they weigh `kg` or nothing
/// more goes in. Says what they weigh then.
pub fn fill_to(
    items: &mut Items,
    defs: &ItemDefs,
    def: &VehicleDef,
    vehicle: Entity,
    kg: f32,
) -> f32 {
    let store = store_of(vehicle);
    let Some(cargo) = &def.cargo else {
        return 0.0;
    };
    let places = cargo.open_compartments();
    let mut kinds: Vec<_> = defs
        .iter()
        .filter(|(_, item)| item.id.starts_with("VEH_") && item.weight_kg > 0.0)
        .map(|(id, item)| (id, item.weight_kg))
        .collect();
    kinds.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (kind, weight) in kinds {
        while items.store_weight(defs, store, true) + weight <= kg + 1e-3 {
            let id = items.create(defs, kind, 0, Location::World);
            // What it weighs as it is made (a can comes empty).
            let fits =
                items.store_weight(defs, store, true) + items.loaded_weight(defs, id) <= kg + 1e-3;
            if !fits || items.stow(defs, id, store, &places).is_err() {
                items.take(id);
                break;
            }
        }
    }
    items.store_weight(defs, store, true)
}

/// Puts a new tool in a place, or takes away for good the one there.
pub fn set_tool(
    items: &mut Items,
    defs: &ItemDefs,
    def: &VehicleDef,
    vehicle: Entity,
    place: usize,
    stowed: bool,
) {
    let (store, Some(cargo)) = (store_of(vehicle), &def.cargo) else {
        return;
    };
    if stowed {
        stow_tools(items, defs, def, store, |at| at == place);
    } else if stowed_in(items, store, cargo, place).is_some() {
        items.empty_store(store, Some(cargo.stow_compartment(place)));
    }
}

/// Runs `what` on the inventory with a vehicle's definition, once the
/// frame's commands are applied.
fn later(
    commands: &mut Commands,
    vehicle: Entity,
    what: impl FnOnce(&mut Items, &ItemDefs, &VehicleDef) + Send + 'static,
) {
    commands.queue(move |world: &mut World| {
        let Some(def) = world.get::<Vehicle>(vehicle).map(|vehicle| vehicle.def) else {
            return;
        };
        world.resource_scope(|world, mut items: Mut<Items>| {
            let defs = world.resource::<Definitions>();
            what(&mut items, world.resource::<ItemDefs>(), defs.get(def));
        });
    });
}

/// The Cargo page.
pub fn page(
    ui: &Ui,
    commands: &mut Commands,
    panel: &mut CargoPanel,
    (entity, def): (Entity, &VehicleDef),
    (cargo, ballast): (Option<&Cargo>, Option<&Ballast>),
    (items, defs): (&Items, &ItemDefs),
) {
    let (Some(data), Some(cargo)) = (&def.cargo, cargo) else {
        ui.text_disabled("The nearest vehicle carries nothing.");
        return;
    };
    let store = cargo.store;
    ui.text(format!(
        "{}: {:.1} of {:.0} kg{}",
        def.name,
        cargo.kg,
        data.payload_kg,
        if cargo.open { ", open" } else { "" }
    ));
    ui.text(format!(
        "On the body: {:.1} kg",
        cargo.loads.iter().map(|(_, kg)| kg).sum::<f32>()
    ));
    panel.fill_kg = panel.fill_kg.clamp(0.0, data.payload_kg);
    Drag::new("Fill to, kg")
        .range(0.0, data.payload_kg)
        .speed(5.0)
        .display_format("%.0f")
        .build(ui, &mut panel.fill_kg);
    let kg = panel.fill_kg;
    if ui.button("Fill") {
        later(commands, entity, move |items, defs, def| {
            fill_to(items, defs, def, entity, kg);
        });
    }
    ui.same_line();
    if ui.button("Empty") {
        let compartments = data.open_compartments();
        later(commands, entity, move |items, _, _| {
            for compartment in compartments {
                items.empty_store(store, Some(compartment));
            }
        });
    }
    // Dead weight: the heaviest items there are do not fill a truck's
    // bed to its payload.
    let mut dead = ballast.map_or(0.0, |ballast| ballast.0);
    if Drag::new("Dead weight, kg")
        .range(0.0, data.payload_kg)
        .speed(10.0)
        .display_format("%.0f")
        .build(ui, &mut dead)
    {
        commands.entity(entity).insert(Ballast(dead));
    }
    if !data.stowage.is_empty() && ui.collapsing_header("Stowed tools", TreeNodeFlags::DEFAULT_OPEN)
    {
        for (place, stow) in data.stowage.iter().enumerate() {
            let _id = ui.push_id_usize(place);
            let mut stowed = cargo.stowed.get(place).is_some_and(Option::is_some);
            if ui.checkbox(&stow.name, &mut stowed) {
                later(commands, entity, move |items, defs, def| {
                    set_tool(items, defs, def, entity, place, stowed);
                });
            }
        }
    }
    if ui.collapsing_header("Contents", TreeNodeFlags::DEFAULT_OPEN) {
        let mut any = false;
        for (compartment, id) in items.in_store(store) {
            let Some(item) = items.get(id) else {
                continue;
            };
            any = true;
            let within = items
                .store(store)
                .and_then(|store| store.compartments.get(usize::from(compartment)))
                .map_or("", |compartment| compartment.name.as_str());
            ui.text(format!(
                "{within}: {} ({:.1} kg)",
                defs.get(item.def).name,
                items.loaded_weight(defs, id)
            ));
        }
        if !any {
            ui.text_disabled("Nothing");
        }
    }
}
