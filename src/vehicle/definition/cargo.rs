/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle carries (handoff V8): the definition's `cargo`. One or
//! more named compartments of cells that take anything, with the weight
//! they carry between them, and the places a tool is stowed: each a
//! socket of the hull and the items it takes.

use bevy::prelude::*;
use serde::Deserialize;

use super::VehicleDef;

/// One grid of cells.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CompartmentDef {
    /// What the screen calls it: "Cargo", "Bed".
    pub name: String,
    /// Columns and rows.
    pub cells: (u8, u8),
}

/// A place a tool is stowed.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StowDef {
    pub id: String,
    /// What the prompt and the screen call it: "Jack".
    pub name: String,
    /// The node the tool is drawn at.
    pub socket: String,
    /// The items it takes, by their ids in the inventory's definitions.
    /// The first is the one a complete vehicle is made with, and the
    /// one the vehicle's own mass has in it.
    pub takes: Vec<String>,
    /// The panel it is under: got at only while that stands open.
    #[serde(default)]
    pub panel: Option<String>,
    /// Where the tool's own origin is from the socket, in the socket's
    /// frame, metres: the hull's `itemOffsetLocal` where it gives one.
    #[serde(default)]
    pub offset: (f32, f32, f32),
    /// How the tool is turned there, degrees about the socket's X, Y
    /// and Z.
    #[serde(default)]
    pub turn: (f32, f32, f32),
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CargoDef {
    /// Where the load weighs on the body, and where it is reached.
    pub socket: String,
    /// The most the compartments carry between them, kg. The stowed
    /// tools are not counted.
    pub payload_kg: f32,
    /// The panel that must stand open for it to be got at from the
    /// ground. Without one it is always open (a wreck whose tailgate
    /// lies where it fell).
    #[serde(default)]
    pub panel: Option<String>,
    /// That panel lies open while it is "closed" and stands shut when
    /// it is "opened" (a wreck's tailgate that hangs down at rest).
    #[serde(default)]
    pub lies_open: bool,
    /// What the prompt says while that panel is shut.
    #[serde(default = "open_the_tailgate")]
    pub refusal: String,
    /// The height of a floor that is stood on, in the vehicle's frame,
    /// metres (a truck's bed): whoever stands on it gets at the cargo
    /// whatever the panel does.
    #[serde(default, deserialize_with = "super::present")]
    pub floor: Option<f32>,
    /// It is got at from within this of the socket, metres, by the
    /// chest of whoever does; further off it is shut on them.
    pub reach: f32,
    /// And only while the vehicle goes no faster than this, km/h.
    pub still_below_kmh: f32,
    pub compartments: Vec<CompartmentDef>,
    #[serde(default)]
    pub stowage: Vec<StowDef>,
}

fn open_the_tailgate() -> String {
    "Open the tailgate".to_owned()
}

/// Where what the cargo names is in the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CargoRig {
    /// The socket's node, and where it is at rest in the vehicle's
    /// frame.
    pub socket: usize,
    pub at: Vec3,
    pub panel: Option<usize>,
    /// The node and the panel of each place a tool is stowed.
    pub stowage: Vec<(usize, Option<usize>)>,
}

impl CargoDef {
    pub fn stow(&self, id: &str) -> Option<usize> {
        self.stowage.iter().position(|place| place.id == id)
    }

    /// The compartment of the store that is this place for a tool: they
    /// come after the cargo's own.
    pub fn stow_compartment(&self, place: usize) -> u8 {
        (self.compartments.len() + place) as u8
    }

    /// The compartments that take anything, in order.
    pub fn open_compartments(&self) -> Vec<u8> {
        (0..self.compartments.len() as u8).collect()
    }
}

impl VehicleDef {
    /// Checks the cargo against the rest of the definition and finds
    /// its nodes.
    pub(super) fn cargo_rig(&self) -> Result<CargoRig, String> {
        let Some(cargo) = &self.cargo else {
            return Ok(CargoRig::default());
        };
        let node = |name: &str| {
            self.model
                .index(name)
                .ok_or_else(|| format!("cargo: no node {name}"))
        };
        let panel = |id: &Option<String>| match id {
            Some(id) => self
                .panel(id)
                .map(Some)
                .ok_or_else(|| format!("cargo: no panel {id}")),
            None => Ok(None),
        };
        if cargo.compartments.is_empty()
            || cargo
                .compartments
                .iter()
                .any(|compartment| compartment.cells.0 == 0 || compartment.cells.1 == 0)
        {
            return Err("cargo: needs a compartment, each with cells".to_owned());
        }
        if cargo.payload_kg <= 0.0 || cargo.reach <= 0.0 || cargo.still_below_kmh <= 0.0 {
            return Err("cargo: the payload, the reach and the speed are above zero".to_owned());
        }
        if cargo.compartments.len() + cargo.stowage.len() > usize::from(u8::MAX) {
            return Err("cargo: too many compartments".to_owned());
        }
        let mut stowage = Vec::new();
        for (at, place) in cargo.stowage.iter().enumerate() {
            if cargo.stow(&place.id) != Some(at) {
                return Err(format!("cargo: stowage {} is defined twice", place.id));
            }
            if place.takes.is_empty() {
                return Err(format!("cargo: stowage {} takes nothing", place.id));
            }
            stowage.push((node(&place.socket)?, panel(&place.panel)?));
        }
        let socket = node(&cargo.socket)?;
        Ok(CargoRig {
            socket,
            at: self.model.to_root(socket, |_, rest| *rest).translation,
            panel: panel(&cargo.panel)?,
            stowage,
        })
    }
}
