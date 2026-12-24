/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the list shown with the hood up says (handoff V6, step 7): one
//! line a part and a fluid, from the vehicle's true state. It is only
//! read; everything is done at the part.

use super::Parts;
use crate::vehicle::definition::{VehicleDef, parts::Role};

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusLine {
    pub name: String,
    pub value: String,
    /// The part is not there: said in the warning colour.
    pub missing: bool,
}

const MISSING: &str = "Missing";

/// The list for a vehicle: battery, radiator, plugs, oil, each tank, then
/// the wheels. Nothing for a vehicle without fittings.
pub fn status_lines(def: &VehicleDef, parts: &Parts) -> Vec<StatusLine> {
    let Some(fittings) = &def.fittings else {
        return Vec::new();
    };
    let line = |name: &str, value: Option<String>| StatusLine {
        name: name.to_owned(),
        missing: value.is_none(),
        value: value.unwrap_or_else(|| MISSING.to_owned()),
    };
    let fitted = |role: Role| {
        fittings
            .role(role)
            .map(|slot| (slot, parts.slots[slot].is_some()))
    };
    let of = |litres: f32, most: f32| format!("{litres:.1} / {most:.0} L");
    let mut lines = Vec::new();
    for (slot, def) in fittings.slots.iter().enumerate() {
        let there = parts.slots[slot].is_some();
        let value = match def.role {
            Role::Battery => format!("Fitted, {:.0}%", parts.charge * 100.0),
            Role::Radiator => format!("Fitted, {}", of(parts.coolant, fittings.fluids.coolant_l)),
            Role::Plugs => "Fitted".to_owned(),
            Role::Wheel(_) | Role::Spare => continue,
        };
        lines.push(line(&def.name, there.then_some(value)));
    }
    let oil = fittings.fluids.oil_l;
    lines.push(line("Oil", Some(format!("{:.1} / {oil:.1} L", parts.oil))));
    let tank = def
        .chassis
        .as_ref()
        .map_or(0.0, |chassis| chassis.powertrain.fuel.tank_l);
    for (name, litres) in ["Left tank", "Right tank"].into_iter().zip(parts.fuel) {
        lines.push(line(name, Some(of(litres, tank))));
    }
    for (slot, def) in fittings.slots.iter().enumerate() {
        if matches!(def.role, Role::Wheel(_) | Role::Spare) {
            let there = fitted(def.role).is_some_and(|(at, there)| at == slot && there);
            lines.push(line(&def.name, there.then(|| "Fitted".to_owned())));
        }
    }
    lines
}
