/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What of a vehicle is fitted and removed by hand, and what is poured
//! into it (handoff V6): the definition's `fittings`. A slot is a place a
//! part goes: what fits it, which tools the work needs, how long it
//! takes, which panel must stand open and how the part is shown.

use bevy::prelude::*;
use serde::Deserialize;

use super::VehicleDef;

/// What a slot's part does for the vehicle.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Battery,
    Radiator,
    /// The whole set of plugs.
    Plugs,
    /// The road wheel of this index in the definition's wheels.
    Wheel(usize),
    Spare,
}

/// What is filled and emptied.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reservoir {
    /// The fuel tank of this index: 0 left, 1 right.
    Fuel(usize),
    Coolant,
    Oil,
}

/// How a fitted part is shown.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub enum Drawn {
    /// These nodes of the vehicle's own model are shown while it is
    /// fitted and hidden while it is not, at every detail level that has
    /// them.
    Nodes(Vec<String>),
    /// The part's own model is put at the socket.
    Item,
    /// Not shown at all.
    Nothing,
}

/// One thing that goes in a slot.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fits {
    /// The item's id in the inventory's definitions.
    pub item: String,
    /// What it weighs, kg. The first of a slot's is what the vehicle's
    /// own mass has in it.
    pub kg: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SlotDef {
    pub id: String,
    /// What the prompt and the status list call it: "Battery".
    pub name: String,
    pub role: Role,
    /// The node the part sits at.
    pub socket: String,
    pub fits: Vec<Fits>,
    /// The items the work needs, every one of them.
    #[serde(default)]
    pub tools: Vec<String>,
    /// Seconds to fit and to remove.
    pub fit_s: f32,
    pub remove_s: f32,
    /// The panel that must stand open.
    #[serde(default)]
    pub panel: Option<String>,
    pub drawn: Drawn,
}

/// The jack: one tool, put under the corner of a road wheel.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct JackDef {
    pub item: String,
    /// How far it raises the corner, metres, and in how many seconds.
    pub lift: f32,
    pub seconds: f32,
    /// Where it stands: this far inboard of the wheel's centre and this
    /// high above the ground at rest, metres.
    pub inset: f32,
    pub height: f32,
    /// Millimetres the corner's weight sinks it.
    pub sag_mm: f32,
    /// The model's own lifting points, one node for each road wheel in
    /// the wheels' order: the jack stands under these, and `inset` and
    /// `height` are not read (handoff VT1).
    #[serde(default)]
    pub points: Vec<String>,
}

/// What is poured, and how fast, litres a second.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FluidsDef {
    pub coolant_l: f32,
    pub oil_l: f32,
    pub pour_fuel: f32,
    pub siphon: f32,
    pub pour_water: f32,
    pub drain: f32,
    pub pour_oil: f32,
    /// The tool a siphon needs.
    pub siphon_tool: String,
    /// Below this share of its oil the engine's oil lamp lights.
    pub oil_low: f32,
    /// Coolant hotter than this is overheating, °C.
    pub overheat_c: f32,
    /// What a litre of each weighs, kg: petrol, water, oil.
    pub kg_per_l: (f32, f32, f32),
    /// Where each is carried, in the vehicle's frame: the two tanks, the
    /// coolant, the oil.
    pub tanks_at: [(f32, f32, f32); 2],
    pub coolant_at: (f32, f32, f32),
    pub oil_at: (f32, f32, f32),
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fittings {
    pub slots: Vec<SlotDef>,
    pub jack: JackDef,
    pub fluids: FluidsDef,
    /// Tools lying this near whoever works count as to hand, metres.
    pub tool_reach: f32,
    /// Work stops when whoever does it moves this far, metres.
    pub work_slack: f32,
    pub status: StatusDef,
}

/// When the list of parts is shown: with this panel open, to someone on
/// foot within this far of the radiator's filler, metres.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct StatusDef {
    pub panel: String,
    pub within: f32,
    /// The panel counts as open from this share of its travel.
    pub open_from: f32,
}

/// Where what the fittings name is in the model.
#[derive(Clone, Debug, Default)]
pub struct FittingsRig {
    /// Each slot's socket node, the panel it needs open and the nodes it
    /// is drawn by.
    pub slots: Vec<SlotRig>,
    /// The panel the list of parts is shown under.
    pub status_panel: Option<usize>,
    /// Where the jack stands under each wheel's corner, in the
    /// vehicle's frame, where the model says.
    pub jack_points: Vec<Vec3>,
}

#[derive(Clone, Debug, Default)]
pub struct SlotRig {
    pub socket: usize,
    pub panel: Option<usize>,
}

impl Fittings {
    pub fn slot(&self, id: &str) -> Option<usize> {
        self.slots.iter().position(|slot| slot.id == id)
    }

    /// The first slot with this role.
    pub fn role(&self, role: Role) -> Option<usize> {
        self.slots.iter().position(|slot| slot.role == role)
    }

    /// Every slot with this role: a vehicle may want two batteries, or
    /// a set of plugs for each bank of its engine (handoff VT1).
    pub fn roles(&self, role: Role) -> impl Iterator<Item = usize> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter(move |(_, slot)| slot.role == role)
            .map(|(at, _)| at)
    }
}

impl VehicleDef {
    /// Checks the fittings against the rest of the definition and finds
    /// their nodes.
    pub(super) fn fittings_rig(&self) -> Result<FittingsRig, String> {
        let Some(fittings) = &self.fittings else {
            return Ok(FittingsRig::default());
        };
        let node = |name: &str| {
            self.model
                .index(name)
                .ok_or_else(|| format!("fittings: no node {name}"))
        };
        let mut slots = Vec::new();
        for slot in &fittings.slots {
            if slot.fits.is_empty() || slot.fit_s <= 0.0 || slot.remove_s <= 0.0 {
                return Err(format!(
                    "slot {}: needs something that fits and times above zero",
                    slot.id
                ));
            }
            if let Role::Wheel(wheel) = slot.role
                && wheel >= self.wheels.nodes.len()
            {
                return Err(format!("slot {}: no wheel {wheel}", slot.id));
            }
            if let Drawn::Nodes(names) = &slot.drawn {
                for name in names {
                    node(name)?;
                }
            }
            slots.push(SlotRig {
                socket: node(&slot.socket)?,
                panel: match &slot.panel {
                    Some(panel) => Some(
                        self.panel(panel)
                            .ok_or_else(|| format!("slot {}: no panel {panel}", slot.id))?,
                    ),
                    None => None,
                },
            });
        }
        let ids: std::collections::HashSet<_> = fittings.slots.iter().map(|s| &s.id).collect();
        if ids.len() != fittings.slots.len() {
            return Err("fittings: two slots share an id".to_owned());
        }
        let fluids = &fittings.fluids;
        if fluids.coolant_l <= 0.0 || fluids.oil_l <= 0.0 || fittings.jack.seconds <= 0.0 {
            return Err("fittings: capacities and the jack's time are above zero".to_owned());
        }
        let status = &fittings.status;
        let status_panel = self
            .panel(&status.panel)
            .ok_or_else(|| format!("fittings: no panel {}", status.panel))?;
        let points = &fittings.jack.points;
        if !points.is_empty() && points.len() != self.wheels.nodes.len() {
            return Err("fittings: the jack needs a lifting point for each wheel".to_owned());
        }
        let jack_points = points
            .iter()
            .map(|name| Ok(self.model.to_root(node(name)?, |_, rest| *rest).translation))
            .collect::<Result<_, String>>()?;
        Ok(FittingsRig {
            slots,
            status_panel: Some(status_panel),
            jack_points,
        })
    }

    /// Where the jack stands under a wheel's corner, in the vehicle's
    /// frame.
    pub fn jack_point(&self, wheel: usize) -> Vec3 {
        if let Some(point) = self.rig.fittings.jack_points.get(wheel) {
            return *point;
        }
        let centre = self.rig.wheel_centres[wheel];
        let jack = self.fittings.as_ref().map(|fittings| &fittings.jack);
        let (inset, height) = jack.map_or((0.0, 0.0), |jack| (jack.inset, jack.height));
        Vec3::new(centre.x - inset * centre.x.signum(), height, centre.z)
    }
}
