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

pub mod bounds;
pub mod load;

pub use bounds::Bounds;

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
        }
    }

    /// Medical items are the ones a Quick Use key can be given to.
    pub fn medical(self) -> bool {
        !matches!(self, Self::Backpack | Self::Supplies | Self::Tools)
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
}

impl ItemDef {
    pub fn is_pack(&self) -> bool {
        self.fits == Some(Mount::Backpack)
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
        }
    }

    pub fn get(&self, id: DefId) -> &ItemDef {
        &self.defs[usize::from(id.0)]
    }

    /// The bounds of a scene, where its file was there to be read.
    pub fn bounds(&self, scene: &str) -> Option<Bounds> {
        self.bounds.get(scene).copied()
    }

    /// Every scene the definitions name.
    pub fn scenes(&self) -> impl Iterator<Item = &str> {
        self.defs.iter().flat_map(|def| {
            std::iter::once(&def.models)
                .chain(def.finishes.iter().map(|finish| &finish.models))
                .chain(def.poses.iter().map(|pose| &pose.models))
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
