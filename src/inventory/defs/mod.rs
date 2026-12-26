/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What an item is: its definition, read from `assets/data/items/*.ron`
//! (one file per category). An instance ([`super::instance::Instance`])
//! points at its definition and adds what differs from one to the next.

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::*;
use serde::Deserialize;

pub mod ammo;
pub mod bounds;
pub mod load;
pub mod rig;
pub mod weapon;

pub use ammo::{AmmoDef, CartonDef, MagazineDef};
pub use bounds::Bounds;
pub use rig::Rig;
pub use weapon::{
    ActionDef, Anchor, Contact, CycleDef, Detached, FireMode, Hand, Motion, PartDef, Placement,
    SlotDef, StateDef, WeaponDef,
};

/// The place of a definition in [`Definitions`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct DefId(pub u16);

/// What an item is filed under. The inspector shows it; the rules use it
/// only through [`Category::medical`].
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Backpack,
    Dressing,
    Tourniquet,
    Splint,
    Medkit,
    Painkiller,
    Stimulant,
    Surgical,
    General,
    Supplies,
    Tools,
    /// A part of a vehicle, fitted to it by hand (handoff V6).
    Part,
    /// A can that fluids are carried in.
    Container,
    /// What a repair uses up (handoff V7).
    Repair,
    /// The base item of a weapon: what its parts are fitted to (handoff
    /// W1).
    Weapon,
    /// A part of a weapon.
    WeaponPart,
    Magazine,
    /// A cartridge: it stacks (handoff W4).
    Ammo,
    /// A carton of cartridges.
    AmmoBox,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Backpack => "Backpack",
            Self::Dressing => "Dressing",
            Self::Tourniquet => "Tourniquet",
            Self::Splint => "Splint",
            Self::Medkit => "Medkit",
            Self::Painkiller => "Painkiller",
            Self::Stimulant => "Stimulant",
            Self::Surgical => "Surgical",
            Self::General => "Medical",
            Self::Supplies => "Supplies",
            Self::Tools => "Tools",
            Self::Part => "Vehicle part",
            Self::Container => "Container",
            Self::Repair => "Repair",
            Self::Weapon => "Weapon",
            Self::WeaponPart => "Weapon part",
            Self::Magazine => "Magazine",
            Self::Ammo => "Ammunition",
            Self::AmmoBox => "Ammunition carton",
        }
    }

    /// Medical items are the ones a Quick Use key can be given to.
    pub fn medical(self) -> bool {
        !matches!(
            self,
            Self::Backpack
                | Self::Supplies
                | Self::Tools
                | Self::Part
                | Self::Container
                | Self::Repair
                | Self::Weapon
                | Self::WeaponPart
                | Self::Magazine
                | Self::Ammo
                | Self::AmmoBox
        )
    }
}

/// How an item is carried (handoff V6).
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Carry {
    /// In cells only: it is never held in both hands.
    #[default]
    Pocket,
    /// In cells or in both hands.
    Either,
    /// In both hands only: it goes into no grid but the ground's, where
    /// its `size` is only how it is drawn among what lies in reach.
    Hands,
}

/// What a container is filled with.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fluid {
    Petrol,
    Diesel,
    Water,
    Oil,
}

impl Fluid {
    pub fn name(self) -> &'static str {
        match self {
            Self::Petrol => "petrol",
            Self::Diesel => "diesel",
            Self::Water => "water",
            Self::Oil => "oil",
        }
    }

    /// As a line begins: "Petrol".
    pub fn title(self) -> &'static str {
        match self {
            Self::Petrol => "Petrol",
            Self::Diesel => "Diesel",
            Self::Water => "Water",
            Self::Oil => "Oil",
        }
    }
}

/// What a container holds: so many litres of one of these fluids at a
/// time, never mixed, each with its weight in kilograms a litre.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Holds {
    pub litres: f32,
    pub fluids: Vec<(Fluid, f32)>,
}

impl Holds {
    /// Kilograms a litre of a fluid this takes; none for one it does not.
    pub fn density(&self, fluid: Fluid) -> Option<f32> {
        self.fluids
            .iter()
            .find(|(takes, _)| *takes == fluid)
            .map(|(_, density)| *density)
    }
}

/// Where an item is held when it is carried in both hands: the middle of
/// its base from the carrier's chest (metres: +X right, +Y up, -Z ahead)
/// and how it is turned there (degrees about X, Y and Z, in that order).
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Hold {
    pub offset: (f32, f32, f32),
    pub rotation: (f32, f32, f32),
}

impl Hold {
    /// The item's place in the frame of the carrier's chest.
    pub fn transform(&self) -> Transform {
        let (x, y, z) = self.rotation;
        Transform {
            translation: Vec3::from(self.offset),
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                x.to_radians(),
                y.to_radians(),
                z.to_radians(),
            ),
            scale: Vec3::ONE,
        }
    }
}

/// The mount an item can be worn on. Only the backpack in this stage.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mount {
    Backpack,
}

/// The scenes of an item: asset paths with their label, as
/// `models/items/<ID>/<file>.gltf#Scene0`.
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Models {
    /// Shown in cells and in the inspector.
    #[serde(default)]
    pub inventory: String,
    /// Hung on the character while worn: the scene fitted to each body,
    /// by the body's key in `characters.ron`.
    #[serde(default)]
    pub worn: BTreeMap<String, String>,
    /// Lying in the world, where the asset has a lighter mesh for that.
    /// The inventory scene when there is none.
    #[serde(default)]
    pub world: Option<String>,
}

/// One finish of an item: the same thing in another colour.
#[derive(Deserialize, Clone, Debug)]
pub struct Finish {
    pub name: String,
    pub models: Models,
    /// Whether the finish's files are there. Filled in on loading: a finish
    /// whose files are kept off the repository loads where they exist.
    #[serde(skip, default = "yes")]
    pub present: bool,
}

fn yes() -> bool {
    true
}

/// Another shape the same item can be put in (the tool roll, unrolled).
#[derive(Deserialize, Clone, Debug)]
pub struct Pose {
    /// What the action that puts the item in this pose is called, and the
    /// one that takes it back out.
    pub action: String,
    pub back: String,
    pub models: Models,
    /// The cells it takes in this pose, if they differ.
    #[serde(default)]
    pub size: Option<(u8, u8)>,
}

/// What an item holds to be used up.
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Charges {
    /// So many applications.
    Uses(u32),
    /// So much health to give out in all.
    Pool(f32),
}

/// What an effect that lasts changes while it does.
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Lasting {
    /// Pain does not block the sprint.
    NoPain,
    /// Stamina comes back this many times as fast.
    StaminaRecovery(f32),
    /// The stamina pool is this much larger (or smaller, below zero).
    StaminaPool(f32),
    /// Both weight limits are this many kilograms higher.
    CarryLimit(f32),
}

/// One thing a use does.
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Effect {
    StopLightBleed,
    StopHeavyBleed,
    FixFracture,
    /// Restores health from the pool.
    Heal,
    /// At once: hydration and energy change by these amounts.
    Vitals {
        hydration: f32,
        energy: f32,
    },
    /// After `delay` seconds and for `seconds`: `what` holds.
    Timed {
        what: Lasting,
        seconds: f32,
        #[serde(default)]
        delay: f32,
    },
    /// After `delay` seconds: hydration and energy change.
    After {
        delay: f32,
        hydration: f32,
        energy: f32,
    },
}

/// How an item is used.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Use {
    /// Seconds one application takes.
    pub seconds: f32,
    pub charges: Charges,
    pub effects: Vec<Effect>,
}

/// One kind of item.
#[derive(Deserialize, Clone, Debug)]
pub struct ItemDef {
    /// Also the name of its asset folder.
    pub id: String,
    pub name: String,
    /// The short name drawn on a cell.
    pub label: String,
    pub category: Category,
    pub description: String,
    /// Columns and rows it takes.
    pub size: (u8, u8),
    /// Empty.
    pub weight_kg: f32,
    #[serde(default)]
    pub fits: Option<Mount>,
    /// Bands of compartments, each `(columns, rows)`: the format of the
    /// prototype's `storage.js`.
    #[serde(default)]
    pub storage: Vec<Vec<(u8, u8)>>,
    #[serde(default)]
    pub finishes: Vec<Finish>,
    #[serde(default)]
    pub models: Models,
    /// One label and value for the inspector.
    #[serde(default)]
    pub detail: Option<(String, String)>,
    #[serde(default, rename = "use")]
    pub usage: Option<Use>,
    #[serde(default)]
    pub poses: Vec<Pose>,
    /// In cells, in both hands, or either.
    #[serde(default)]
    pub carry: Carry,
    /// Where it is held in both hands; needed by all that can be.
    #[serde(default)]
    pub hold: Option<Hold>,
    /// What it can be filled with, if it is a container.
    #[serde(default)]
    pub holds: Option<Holds>,
    /// It has a charge, 0 to 1 (a battery).
    #[serde(default)]
    pub charged: bool,
    /// It is the base item of a weapon.
    #[serde(default)]
    pub weapon: Option<WeaponDef>,
    /// It fits a slot of a weapon or of another part.
    #[serde(default)]
    pub part: Option<PartDef>,
    /// The places parts fit on it.
    #[serde(default)]
    pub slots: Vec<SlotDef>,
    /// Its picture is drawn from its left side, as a weapon's is: the
    /// model's -Z (a bullet's nose) points to the left of its cell.
    #[serde(default)]
    pub side_on: bool,
    /// It is a cartridge.
    #[serde(default)]
    pub ammo: Option<AmmoDef>,
    /// It is a carton of cartridges.
    #[serde(default)]
    pub carton: Option<CartonDef>,
    /// It is a magazine: it holds rounds as well as fitting a weapon.
    #[serde(default)]
    pub magazine: Option<MagazineDef>,
}

impl ItemDef {
    /// It goes in cells: everything but what is carried in the hands
    /// only.
    pub fn stows(&self) -> bool {
        self.carry != Carry::Hands
    }

    /// It can be carried in both hands.
    pub fn carried_by_hand(&self) -> bool {
        self.carry != Carry::Pocket
    }

    pub fn is_pack(&self) -> bool {
        self.fits == Some(Mount::Backpack)
    }

    /// It is a weapon, a part of one or something parts fit: its model
    /// is put together from the tree of what is fitted to it.
    pub fn assembles(&self) -> bool {
        self.weapon.is_some() || self.part.is_some() || !self.slots.is_empty()
    }

    /// What moves on it and stays where it is put.
    pub fn states(&self) -> &[StateDef] {
        match (&self.weapon, &self.part) {
            (Some(weapon), _) => &weapon.states,
            (None, Some(part)) => &part.states,
            (None, None) => &[],
        }
    }

    /// The clips of it that are played once.
    pub fn cycles(&self) -> &[CycleDef] {
        match (&self.weapon, &self.part) {
            (Some(weapon), _) => &weapon.cycles,
            (None, Some(part)) => &part.cycles,
            (None, None) => &[],
        }
    }

    /// Where hands go on it.
    pub fn contacts(&self) -> &[Contact] {
        match (&self.weapon, &self.part) {
            (Some(weapon), _) => &weapon.contacts,
            (None, Some(part)) => &part.contacts,
            (None, None) => &[],
        }
    }

    /// The place of a state among [`ItemDef::states`], by its id.
    pub fn state(&self, id: &str) -> Option<u8> {
        self.states()
            .iter()
            .position(|state| state.id == id)
            .map(|at| at as u8)
    }

    /// The place of a slot, by its id.
    #[cfg(test)]
    pub fn slot(&self, id: &str) -> Option<u8> {
        self.slots
            .iter()
            .position(|slot| slot.id == id)
            .map(|at| at as u8)
    }

    /// The compartments in row order, each `(columns, rows)`.
    pub fn compartments(&self) -> impl Iterator<Item = (u8, u8)> + '_ {
        self.storage.iter().flatten().copied()
    }

    pub fn capacity(&self) -> u32 {
        self.compartments()
            .map(|(w, h)| u32::from(w) * u32::from(h))
            .sum()
    }

    /// The scenes for a finish and a pose. Pose 0 is the item as defined;
    /// pose `n` is `poses[n - 1]`.
    pub fn models(&self, finish: u8, pose: u8) -> &Models {
        if pose > 0
            && let Some(pose) = self.poses.get(usize::from(pose) - 1)
        {
            return &pose.models;
        }
        self.finishes
            .get(usize::from(finish))
            .map_or(&self.models, |finish| &finish.models)
    }

    /// The scenes an instance shows as it is now, and the nodes of them
    /// that are hidden: more than one round is the heap, a small stack a
    /// heap with rounds gone; an opened carton is the open one, less what
    /// has been taken from it.
    pub fn look(&self, item: &super::instance::Instance) -> (&Models, Vec<String>) {
        match (&self.ammo, &self.carton) {
            (Some(ammo), _) if item.count > 1 => {
                (&ammo.pile, ammo::hidden(&ammo.pile_hides, item.count))
            }
            (_, Some(carton)) if item.opened => {
                (&carton.open, ammo::hidden(&carton.hides, item.count))
            }
            _ => (self.models(item.finish, item.pose), Vec::new()),
        }
    }

    /// The same as [`ItemDef::look`] for a picture, which is made a step
    /// at a time and not for every round: the scene, what is hidden, and
    /// the count it stands for where that matters.
    pub fn pictured(
        &self,
        item: &super::instance::Instance,
    ) -> (&Models, Vec<String>, Option<u16>) {
        let stepped = |models, hides: &[ammo::Hides]| {
            let count = ammo::pictured(hides, item.count);
            let hidden = ammo::hidden(hides, count);
            let step = (!hidden.is_empty()).then_some(count);
            (models, hidden, step)
        };
        match (&self.ammo, &self.carton) {
            (Some(ammo), _) if item.count > 1 => stepped(&ammo.pile, &ammo.pile_hides),
            (_, Some(carton)) if item.opened => stepped(&carton.open, &carton.hides),
            _ => (self.models(item.finish, item.pose), Vec::new(), None),
        }
    }

    /// The cells it takes in a pose, before any turn.
    pub fn size_in(&self, pose: u8) -> (u8, u8) {
        usize::from(pose)
            .checked_sub(1)
            .and_then(|at| self.poses.get(at))
            .and_then(|pose| pose.size)
            .unwrap_or(self.size)
    }

    /// The name in full: with the finish in brackets where there is one,
    /// as "WARTECH Berkut BB-102 backpack (A-TACS FG)".
    pub fn full_name(&self, finish: u8) -> String {
        match self.finish_name(finish) {
            Some(finish) => format!("{} ({finish})", self.name),
            None => self.name.clone(),
        }
    }

    pub fn finish_name(&self, finish: u8) -> Option<&str> {
        self.finishes
            .get(usize::from(finish))
            .map(|finish| finish.name.as_str())
    }
}

/// Every definition there is.
#[derive(Resource, Default, Debug)]
pub struct Definitions {
    defs: Vec<ItemDef>,
    by_id: HashMap<String, DefId>,
    /// The bounds of each scene a definition names, by its path.
    bounds: HashMap<String, Bounds>,
    /// The nodes and clips of the scenes of what is assembled from parts,
    /// by their paths.
    rigs: HashMap<String, Rig>,
}

impl Definitions {
    pub fn new(defs: Vec<ItemDef>) -> Self {
        let by_id = defs
            .iter()
            .enumerate()
            .map(|(at, def)| (def.id.clone(), DefId(at as u16)))
            .collect();
        Self {
            defs,
            by_id,
            bounds: HashMap::new(),
            rigs: HashMap::new(),
        }
    }

    pub fn get(&self, id: DefId) -> &ItemDef {
        &self.defs[usize::from(id.0)]
    }

    /// The bounds of a scene, where its file was there to be read.
    pub fn bounds(&self, scene: &str) -> Option<Bounds> {
        self.bounds.get(scene).copied()
    }

    /// The nodes and clips of a scene, where it is one of a weapon or a
    /// part and its file was there to be read.
    pub fn rig(&self, scene: &str) -> Option<&Rig> {
        self.rigs.get(scene)
    }

    /// The nodes and clips of a definition's own model.
    pub fn rig_of(&self, def: &ItemDef) -> Option<&Rig> {
        self.rig(&def.models.inventory)
    }

    /// Every scene the definitions name.
    pub fn scenes(&self) -> impl Iterator<Item = &str> {
        self.defs.iter().flat_map(|def| {
            std::iter::once(&def.models)
                .chain(def.finishes.iter().map(|finish| &finish.models))
                .chain(def.poses.iter().map(|pose| &pose.models))
                .chain(def.ammo.iter().map(|ammo| &ammo.pile))
                .chain(def.carton.iter().map(|carton| &carton.open))
                .flat_map(|models| {
                    [Some(models.inventory.as_str()), models.world.as_deref()]
                        .into_iter()
                        .flatten()
                        .chain(models.worn.values().map(String::as_str))
                })
                .filter(|scene| !scene.is_empty())
        })
    }

    pub fn find(&self, id: &str) -> Option<DefId> {
        self.by_id.get(id).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (DefId, &ItemDef)> {
        self.defs
            .iter()
            .enumerate()
            .map(|(at, def)| (DefId(at as u16), def))
    }
}
