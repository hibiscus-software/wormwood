/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the vehicle condition panel says (handoff V6, step 7; grouped in
//! handoff U1): the engine's parts, the fluids and the wheels, each line
//! from the vehicle's true state. It is only read; everything is done at
//! the part.
//!
//! Nothing here knows a particular vehicle: the lines are the slots of
//! the definition's `fittings` by their roles, and the levels its
//! capacities.

use super::{Parts, STARTER_CHARGE, work::litres};
use crate::vehicle::definition::{VehicleDef, parts::Role};

/// How a line stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// The part is in its place.
    Fitted,
    /// The part is not there.
    Missing,
    /// The battery is there and cannot turn the starter.
    Flat,
    /// So many litres of so many; none at all is still a level, not a
    /// missing part.
    Level,
}

/// One line of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusLine {
    pub name: String,
    pub value: String,
    pub standing: Standing,
}

/// The lines of one system of the vehicle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusGroup {
    pub title: &'static str,
    pub lines: Vec<StatusLine>,
}

const MISSING: &str = "Missing";
const FITTED: &str = "Fitted";
const FLAT: &str = "Flat";

/// What a wheel's slot is called under the heading that already says
/// wheels: "Front left wheel" is "Front left".
fn wheel_name(name: &str) -> &str {
    name.strip_suffix(" wheel").unwrap_or(name)
}

/// The panel for a vehicle: its engine's parts, its fluids, then each
/// road wheel and the spare by its own slot. Nothing for a vehicle
/// without fittings.
pub fn condition(def: &VehicleDef, parts: &Parts) -> Vec<StatusGroup> {
    let Some(fittings) = &def.fittings else {
        return Vec::new();
    };
    let part = |name: &str, there: bool| StatusLine {
        name: name.to_owned(),
        value: if there { FITTED } else { MISSING }.to_owned(),
        standing: if there {
            Standing::Fitted
        } else {
            Standing::Missing
        },
    };
    let level = |name: &str, now: f32, full: f32| StatusLine {
        name: name.to_owned(),
        value: format!("{now:.1} / {} L", litres(full)),
        standing: Standing::Level,
    };
    let there = |slot: usize| parts.slots.get(slot).is_some_and(Option::is_some);

    let mut engine = Vec::new();
    let mut wheels = Vec::new();
    for (slot, def) in fittings.slots.iter().enumerate() {
        match def.role {
            Role::Battery if there(slot) && parts.charge < STARTER_CHARGE.0 => {
                engine.push(StatusLine {
                    name: def.name.clone(),
                    value: FLAT.to_owned(),
                    standing: Standing::Flat,
                });
            }
            Role::Battery | Role::Radiator | Role::Plugs => {
                engine.push(part(&def.name, there(slot)));
            }
            // Each position answers for itself: the spare on its
            // bracket says nothing of a bare hub.
            Role::Wheel(_) | Role::Spare => {
                wheels.push(part(wheel_name(&def.name), there(slot)));
            }
        }
    }

    let mut fluids = vec![level("Oil", parts.oil, fittings.fluids.oil_l)];
    // Coolant is carried in the radiator: without one there is no level
    // to give, and the engine's lines say it is missing.
    if fittings.role(Role::Radiator).is_none_or(there) {
        fluids.push(level("Coolant", parts.coolant, fittings.fluids.coolant_l));
    }
    if let Some(chassis) = &def.chassis {
        let tank = chassis.powertrain.fuel.tank_l;
        for (name, litres) in ["Left tank", "Right tank"].into_iter().zip(parts.fuel) {
            fluids.push(level(name, litres, tank));
        }
    }

    [("Engine", engine), ("Fluids", fluids), ("Wheels", wheels)]
        .into_iter()
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(title, lines)| StatusGroup { title, lines })
        .collect()
}
