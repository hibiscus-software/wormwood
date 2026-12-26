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

use super::{Fit, Parts, STARTER_CHARGE, work::litres};
use crate::vehicle::{
    definition::{VehicleDef, parts::Role},
    wear::{health, share},
};

/// How a line stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// The part is in its place, and good where it wears.
    Fitted,
    /// It works and is not what it was: worn, or leaking.
    Worn,
    /// It hardly works, or not at all: poor, failed, overheating.
    Failed,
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
const LEAKING: &str = "Leaking";
const OVERHEATING: &str = "Overheating";

/// What a wheel's slot is called under the heading that already says
/// wheels: "Front left wheel" is "Front left".
fn wheel_name(name: &str) -> &str {
    name.strip_suffix(" wheel").unwrap_or(name)
}

/// The panel for a vehicle: its engine and its parts, its fluids, then
/// each road wheel and the spare by its own slot. Nothing for a vehicle
/// without fittings. `overheating`: its coolant is too hot now.
///
/// Where the vehicle wears (handoff V7) a part that is there is Good,
/// Worn, Poor or Failed by its condition, and what is wrong with it now
/// comes first: Leaking, Flat, Overheating.
pub fn condition(def: &VehicleDef, parts: &Parts, overheating: bool) -> Vec<StatusGroup> {
    let Some(fittings) = &def.fittings else {
        return Vec::new();
    };
    let line = |name: &str, value: &str, standing: Standing| StatusLine {
        name: name.to_owned(),
        value: value.to_owned(),
        standing,
    };
    // The word for a condition, 0 to 1.
    let worded = |name: &str, condition: f32| match &def.wear {
        Some(wear) => {
            let word = health::word(&wear.words, condition);
            let standing = match word {
                "Good" => Standing::Fitted,
                "Worn" => Standing::Worn,
                _ => Standing::Failed,
            };
            line(name, word, standing)
        }
        None => line(name, FITTED, Standing::Fitted),
    };
    let part = |name: &str, fit: Option<&Fit>| match fit {
        Some(fit) => worded(name, share(fit.condition)),
        None => line(name, MISSING, Standing::Missing),
    };
    let level = |name: &str, now: f32, full: f32| StatusLine {
        name: name.to_owned(),
        value: format!("{now:.1} / {} L", litres(full)),
        standing: Standing::Level,
    };
    let there = |slot: usize| parts.slots.get(slot).is_some_and(Option::is_some);
    let fit = |slot: usize| parts.slots.get(slot).and_then(Option::as_ref);

    let mut engine = Vec::new();
    let mut wheels = Vec::new();
    // The engine itself is no part that comes off: it has a line only
    // where it wears.
    if def.wear.is_some() {
        engine.push(if overheating && !parts.wear.seized {
            line("Engine", OVERHEATING, Standing::Failed)
        } else {
            worded("Engine", parts.wear.engine)
        });
    }
    for (slot, slot_def) in fittings.slots.iter().enumerate() {
        match slot_def.role {
            Role::Battery if there(slot) && parts.charge < STARTER_CHARGE.0 => {
                engine.push(line(&slot_def.name, FLAT, Standing::Flat));
            }
            Role::Radiator
                if parts.coolant > 0.0
                    && def.wear.as_ref().zip(fit(slot)).is_some_and(|(wear, fit)| {
                        health::radiator_leak(wear, share(fit.condition)) > 0.0
                    }) =>
            {
                engine.push(line(&slot_def.name, LEAKING, Standing::Worn));
            }
            Role::Battery | Role::Radiator | Role::Plugs => {
                engine.push(part(&slot_def.name, fit(slot)));
            }
            // Each position answers for itself: the spare on its
            // bracket says nothing of a bare hub.
            Role::Wheel(_) | Role::Spare => {
                let name = wheel_name(&slot_def.name);
                wheels.push(match fit(slot).and_then(|fit| fit.puncture) {
                    Some(left) if left <= 0.0 => line(name, FLAT, Standing::Flat),
                    Some(_) => line(name, LEAKING, Standing::Worn),
                    None => part(name, fit(slot)),
                });
            }
        }
    }

    let mut fluids = vec![level("Oil", parts.oil, fittings.fluids.oil_l)];
    if parts.wear.oil_leak > 0.0 && parts.oil > 0.0 {
        fluids[0] = line(
            "Oil",
            &format!("{}, leaking", fluids[0].value),
            Standing::Worn,
        );
    }
    // Coolant is carried in the radiator: without one there is no level
    // to give, and the engine's lines say it is missing.
    if fittings.role(Role::Radiator).is_none_or(there) {
        fluids.push(level("Coolant", parts.coolant, fittings.fluids.coolant_l));
    }
    if let Some(chassis) = &def.chassis {
        let tank = chassis.powertrain.fuel.tank_l;
        let names = if chassis.powertrain.tanks == 1 {
            &["Fuel tank"][..]
        } else {
            &["Left tank", "Right tank"][..]
        };
        for (at, (&name, litres)) in names.iter().zip(parts.fuel).enumerate() {
            let mut tank = level(name, litres, tank);
            if parts.wear.fuel_leak[at] {
                tank = line(name, &format!("{}, leaking", tank.value), Standing::Worn);
            }
            fluids.push(tank);
        }
    }

    [("Engine", engine), ("Fluids", fluids), ("Wheels", wheels)]
        .into_iter()
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(title, lines)| StatusGroup { title, lines })
        .collect()
}
