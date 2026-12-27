/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle is: one data file each in `assets/data/vehicles/`, and
//! what is read out of its full-detail model (`model`). Nothing about a
//! particular vehicle is in code.

pub mod access;
pub mod audio;
pub mod cargo;
pub mod chassis;
pub mod controls;
pub mod effects;
mod load;
pub mod model;
pub mod parts;
pub mod powertrain;
pub mod save;
pub mod wear;

use bevy::prelude::*;
use serde::Deserialize;

pub use access::{AccessRig, InteractionDef, PanelDef, SeatDef, Seating};
pub use chassis::Chassis;

use super::dash::DashRig;
pub use model::{Model, Shape};

/// Reads a field that a data file may leave out, written plainly where
/// it is there (`lamp: (..)`, not `lamp: Some((..))`): with
/// `#[serde(default, deserialize_with = "present")]`.
pub(crate) fn present<'de, D, T>(from: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(from).map(Some)
}

/// Index of a definition in [`Definitions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DefId(pub usize);

/// Every vehicle definition, in the order of their file names.
#[derive(Resource, Debug, Default)]
pub struct Definitions(Vec<VehicleDef>);

impl Definitions {
    pub fn get(&self, id: DefId) -> &VehicleDef {
        &self.0[id.0]
    }

    /// For the panel's tuning.
    pub fn get_mut(&mut self, id: DefId) -> &mut VehicleDef {
        &mut self.0[id.0]
    }

    /// The definition with this `id` in its file.
    pub fn find(&self, id: &str) -> Option<DefId> {
        self.0.iter().position(|def| def.id == id).map(DefId)
    }

    pub fn iter(&self) -> impl Iterator<Item = (DefId, &VehicleDef)> {
        self.0.iter().enumerate().map(|(at, def)| (DefId(at), def))
    }
}

/// How a vehicle's body takes part in physics.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
    /// A rigid body that falls, rests and can be pushed.
    Dynamic,
    /// Fixed where it is put (a wreck).
    Static,
}

/// Whether a detail level casts shadows.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelShadows {
    Always,
    /// As far plants do: only where the tier lets their impostors cast.
    Far,
    Never,
}

/// Where the definition's named nodes are in its full-detail model.
#[derive(Clone, Debug, Default)]
pub struct ModelRig {
    /// One for each of `parts`.
    pub parts: Vec<usize>,
    /// The wheel node and its steered hub, one for each wheel.
    pub wheels: Vec<(usize, Option<usize>)>,
    /// One for each of `collision`.
    pub collision: Vec<usize>,
    /// The axle nodes, one for each of the chassis's axles.
    pub axles: Vec<usize>,
    /// Where each wheel's centre rests, in the vehicle's frame.
    pub wheel_centres: Vec<Vec3>,
    /// The part that is the steering wheel.
    pub steering_wheel: Option<usize>,
    /// The parts that are the dashboard's.
    pub dash: Option<DashRig>,
    /// What the driver's controls name.
    pub controls: Option<controls::ControlsRig>,
    /// One for each of `dampers`.
    pub dampers: Vec<DamperRig>,
    /// Where what the fittings name is.
    pub fittings: parts::FittingsRig,
    /// Where what the cargo names is.
    pub cargo: cargo::CargoRig,
}

/// A damper in two halves, each aimed at the other's eye.
#[derive(Deserialize, Clone, Debug)]
pub struct Damper {
    /// The half on the body and the half on the axle: nodes whose
    /// origins are the eyes.
    pub upper: String,
    pub lower: String,
}

/// Where a damper's halves are in the model, and the way each points at
/// rest in its parent's frame.
#[derive(Clone, Copy, Debug)]
pub struct DamperRig {
    pub upper: usize,
    pub lower: usize,
    pub upper_rest: Vec3,
    pub lower_rest: Vec3,
}

/// An axis of a node's own frame.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    X,
    Y,
    Z,
    /// Any other direction (a prop that folds askew).
    Free(f32, f32, f32),
}

impl Axis {
    pub fn vector(self) -> Vec3 {
        match self {
            Axis::X => Vec3::X,
            Axis::Y => Vec3::Y,
            Axis::Z => Vec3::Z,
            Axis::Free(x, y, z) => Vec3::new(x, y, z).normalize_or(Vec3::Y),
        }
    }
}

/// One look of a vehicle: a scene for each detail level and the folders
/// its materials' maps are in.
#[derive(Deserialize, Clone, Debug)]
pub struct Finish {
    pub id: String,
    pub name: String,
    /// Asset paths, full detail first.
    pub levels: Vec<String>,
    /// Asset folders, looked through in order.
    pub textures: Vec<String>,
}

/// A road wheel: the node that spins and, on a steered wheel, the node
/// that turns about Y above it.
#[derive(Deserialize, Clone, Debug)]
pub struct Wheel {
    pub node: String,
    #[serde(default)]
    pub steer: Option<String>,
    /// 1 or -1: which way the node's own X axis turns it forward.
    pub spin_sign: f32,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Wheels {
    pub radius: f32,
    pub width: f32,
    /// Steering lock, degrees (right, left).
    pub steer_range: (f32, f32),
    pub nodes: Vec<Wheel>,
}

/// A part that turns about one axis of its own frame, or slides along it
/// (a knob that is pulled).
#[derive(Deserialize, Clone, Debug)]
pub struct Part {
    pub node: String,
    pub axis: Axis,
    /// Travel from the rest pose: degrees, or millimetres if it slides.
    pub range: (f32, f32),
    #[serde(default)]
    pub slides: bool,
    /// The line it turns about, where that is not the axis through the
    /// node's origin: a steering wheel modelled off its column (handoff
    /// VT1c). Left out, it turns about `axis` through the origin.
    #[serde(default, deserialize_with = "present")]
    pub pivot: Option<Pivot>,
}

/// A line in a part's own frame: a point on it, metres, and its
/// direction (any length).
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pivot {
    pub at: (f32, f32, f32),
    pub axis: (f32, f32, f32),
}

/// Something a vehicle is spawned with or without (handoff VT1): a bed
/// cover, a roof rack. Without it its nodes are not drawn and its
/// collision shapes are not there.
#[derive(Deserialize, Clone, Debug)]
pub struct OptionDef {
    pub id: String,
    pub name: String,
    /// Nodes of the model, each hidden with all below it.
    pub nodes: Vec<String>,
    /// Of the definition's `collision`.
    #[serde(default)]
    pub collision: Vec<String>,
    /// The first detail level that has it in its one mesh, where it
    /// cannot be hidden: a vehicle without it stops at the level before.
    #[serde(default, deserialize_with = "present")]
    pub baked_from: Option<usize>,
}

/// A vehicle, as its data file has it.
#[derive(Deserialize, Clone, Debug)]
pub struct VehicleDef {
    pub id: String,
    pub name: String,
    pub body: BodyKind,
    pub finishes: Vec<Finish>,
    /// Camera distances at which one level gives way to the next: one
    /// fewer than there are levels.
    pub level_distances: Vec<f32>,
    /// What each level casts shadows for; a level left out always does.
    #[serde(default)]
    pub shadows: Vec<LevelShadows>,
    pub mass_kg: f32,
    centre_of_mass: (f32, f32, f32),
    inertia_box: (f32, f32, f32),
    inertia_scale: (f32, f32, f32),
    #[serde(default)]
    pub wheels: Wheels,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub dampers: Vec<Damper>,
    /// Other moving nodes code reaches for by name.
    #[serde(default)]
    pub nodes: Vec<String>,
    #[serde(default)]
    pub sockets: Vec<String>,
    #[serde(default)]
    pub lights: Vec<String>,
    #[serde(default)]
    pub collision: Vec<String>,
    #[serde(default)]
    pub clips: Vec<String>,
    /// What it may be spawned without (`spawn::Omitted`).
    #[serde(default)]
    pub options: Vec<OptionDef>,
    /// What opens and closes, the seats, what the look can rest on and
    /// how one rides (handoff V4, `access`).
    #[serde(default)]
    pub panels: Vec<PanelDef>,
    #[serde(default)]
    pub seats: Vec<SeatDef>,
    #[serde(default)]
    pub interactions: Vec<InteractionDef>,
    #[serde(default)]
    pub seating: Option<Seating>,
    /// What is fitted and removed by hand and what is poured in (handoff
    /// V6, `parts`).
    #[serde(default)]
    pub fittings: Option<parts::Fittings>,
    /// What it carries: its compartments and the places its tools are
    /// stowed (handoff V8, `cargo`). Without it nothing goes in.
    #[serde(default)]
    pub cargo: Option<cargo::CargoDef>,
    /// The running gear: what a dynamic body on wheels stands and drives
    /// on.
    #[serde(default)]
    pub chassis: Option<Chassis>,
    /// How its parts wear and fail (handoff V7, `wear`). Without it
    /// nothing wears.
    #[serde(default)]
    pub wear: Option<wear::WearDef>,
    /// What it sounds like (handoff V9, `audio::vehicle`). Without it
    /// the vehicle is silent.
    #[serde(default)]
    pub audio: Option<audio::AudioDef>,
    /// What it leaves in the air and on the ground (handoff V10,
    /// `vehicle::effects`). Without it the vehicle has no effects.
    #[serde(default)]
    pub effects: Option<effects::EffectsDef>,
    /// The file this was read from, for writing tuned numbers back.
    #[serde(skip)]
    pub source: std::path::PathBuf,
    /// The full-detail model's nodes, read when the definitions load.
    #[serde(skip)]
    pub model: Model,
    /// Where the named nodes are in `model`.
    #[serde(skip)]
    pub rig: ModelRig,
    /// Where what the access data names is.
    #[serde(skip)]
    pub access: AccessRig,
    /// Triangles drawn at each level.
    #[serde(skip)]
    pub triangles: Vec<u32>,
}

impl VehicleDef {
    pub fn levels(&self) -> usize {
        self.level_distances.len() + 1
    }

    /// The detail levels of one spawned without the options of `without`
    /// (a bit for each of `options`).
    pub fn levels_without(&self, without: u32) -> usize {
        self.options
            .iter()
            .enumerate()
            .filter(|(at, _)| without & (1 << at) != 0)
            .filter_map(|(_, option)| option.baked_from)
            .fold(self.levels(), usize::min)
            .max(1)
    }

    /// Whether a collision shape is one of an option in `without`.
    pub fn collision_without(&self, shape: usize, without: u32) -> bool {
        self.options.iter().enumerate().any(|(at, option)| {
            without & (1 << at) != 0 && option.collision.contains(&self.collision[shape])
        })
    }

    /// In the vehicle's frame.
    pub fn centre_of_mass(&self) -> Vec3 {
        Vec3::from(self.centre_of_mass)
    }

    /// The box the inertia is taken from: width, height, length.
    pub fn inertia_box(&self) -> Vec3 {
        Vec3::from(self.inertia_box)
    }

    /// Principal moments of inertia about the centre of mass (X, Y, Z of
    /// the vehicle's frame), kg m²: a solid box of `inertia_box` at the
    /// mass, each axis scaled.
    pub fn inertia(&self) -> Vec3 {
        let size = Vec3::from(self.inertia_box);
        let square = size * size;
        let box_inertia = Vec3::new(
            square.y + square.z,
            square.x + square.z,
            square.x + square.y,
        ) * (self.mass_kg / 12.0);
        box_inertia * Vec3::from(self.inertia_scale)
    }

    /// Finds the named nodes in the model. They must all be there
    /// (`load::check`).
    pub(super) fn index_nodes(&mut self) {
        let at = |name: &String| self.model.index(name).unwrap_or_default();
        self.rig = ModelRig {
            parts: self.parts.iter().map(|part| at(&part.node)).collect(),
            wheels: self
                .wheels
                .nodes
                .iter()
                .map(|wheel| (at(&wheel.node), wheel.steer.as_ref().map(at)))
                .collect(),
            collision: self.collision.iter().map(at).collect(),
            axles: self
                .chassis
                .iter()
                .flat_map(|chassis| &chassis.axles)
                .map(|axle| at(&axle.node))
                .collect(),
            wheel_centres: self
                .wheels
                .nodes
                .iter()
                .map(|wheel| {
                    self.model
                        .to_root(at(&wheel.node), |_, rest| *rest)
                        .translation
                })
                .collect(),
            steering_wheel: self.chassis.as_ref().and_then(|chassis| {
                self.parts
                    .iter()
                    .position(|part| part.node == chassis.steering.wheel_part)
            }),
            dash: self
                .chassis
                .as_ref()
                .and_then(|chassis| DashRig::find(self, &chassis.dash).ok()),
            controls: self
                .chassis
                .as_ref()
                .and_then(|chassis| controls::ControlsRig::find(self, &chassis.controls).ok()),
            dampers: self
                .dampers
                .iter()
                .map(|damper| {
                    let (upper, lower) = (at(&damper.upper), at(&damper.lower));
                    let rest = |node: usize| self.model.to_root(node, |_, rest| *rest);
                    let (high, low) = (rest(upper), rest(lower));
                    let along = low.translation - high.translation;
                    DamperRig {
                        upper,
                        lower,
                        upper_rest: (high.rotation.inverse() * along).normalize_or(Vec3::NEG_Y),
                        lower_rest: (low.rotation.inverse() * -along).normalize_or(Vec3::Y),
                    }
                })
                .collect(),
            fittings: self.fittings_rig().unwrap_or_default(),
            cargo: self.cargo_rig().unwrap_or_default(),
        };
        self.access = self.access_rig().unwrap_or_default();
    }

    pub fn finish(&self, id: &str) -> Option<usize> {
        self.finishes.iter().position(|finish| finish.id == id)
    }

    /// The level shown at `distance` from the camera.
    pub fn level_at(&self, distance: f32) -> usize {
        self.level_distances
            .iter()
            .take_while(|&&limit| distance >= limit)
            .count()
    }

    /// Every node name the data file gives, with what it is given as.
    pub fn named_nodes(&self) -> impl Iterator<Item = (&str, &'static str)> {
        let wheels = self.wheels.nodes.iter().flat_map(|wheel| {
            std::iter::once((wheel.node.as_str(), "wheel"))
                .chain(wheel.steer.as_deref().map(|steer| (steer, "steered hub")))
        });
        let axles = self
            .chassis
            .iter()
            .flat_map(|chassis| &chassis.axles)
            .map(|axle| (axle.node.as_str(), "axle"));
        let dampers = self.dampers.iter().flat_map(|damper| {
            [
                (damper.upper.as_str(), "damper half"),
                (damper.lower.as_str(), "damper half"),
            ]
        });
        wheels
            .chain(axles)
            .chain(dampers)
            .chain(self.parts.iter().map(|part| (part.node.as_str(), "part")))
            .chain(list(&self.nodes, "node"))
            .chain(list(&self.sockets, "socket"))
            .chain(list(&self.lights, "light"))
            .chain(list(&self.collision, "collision shape"))
    }
}

fn list<'a>(
    names: &'a [String],
    kind: &'static str,
) -> impl Iterator<Item = (&'a str, &'static str)> {
    names.iter().map(move |name| (name.as_str(), kind))
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(Definitions::load());
}
