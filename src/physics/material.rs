/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a collider is made of, as far as what is shot at it goes
//! (handoff W4). A collider, or the body it is part of, says so with
//! [`MadeOf`]; one that does not is taken for what its layer and its
//! footstep surface make likely ([`Material::guess`]).

use bevy::prelude::*;
use serde::Deserialize;

use super::GameLayer;

/// The stuff a bullet meets. What each does to it is in
/// `assets/data/ballistics.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum Material {
    /// Boards, planks, crates, doors.
    SoftWood,
    /// Trunks, beams, logs.
    ThickWood,
    Brick,
    Concrete,
    /// Bodywork, roofing, drums: a skin with air behind it.
    SteelSheet,
    /// Plate, girders, engine blocks.
    ThickSteel,
    Glass,
    /// The ground, and what is heaped up of it.
    Soil,
    Flesh,
}

impl Material {
    pub const ALL: [Self; 9] = [
        Self::SoftWood,
        Self::ThickWood,
        Self::Brick,
        Self::Concrete,
        Self::SteelSheet,
        Self::ThickSteel,
        Self::Glass,
        Self::Soil,
        Self::Flesh,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::SoftWood => "soft wood",
            Self::ThickWood => "thick wood",
            Self::Brick => "brick",
            Self::Concrete => "concrete",
            Self::SteelSheet => "steel sheet",
            Self::ThickSteel => "thick steel",
            Self::Glass => "glass",
            Self::Soil => "soil",
            Self::Flesh => "flesh",
        }
    }

    /// What a collider that does not say is taken to be made of: a body
    /// is flesh, a vehicle sheet steel, a loose prop soft wood; what
    /// has a footstep surface is concrete under tarmac and soil under
    /// anything else; the rest of what stands still is concrete.
    pub fn guess(layers: LayerHas, tarmac: Option<bool>) -> Self {
        match (layers, tarmac) {
            (LayerHas::Player, _) => Self::Flesh,
            (LayerHas::Vehicle, _) => Self::SteelSheet,
            (LayerHas::Dynamic, _) => Self::SoftWood,
            (_, Some(false)) => Self::Soil,
            _ => Self::Concrete,
        }
    }
}

/// The one layer of a collider that says most about what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerHas {
    Player,
    Vehicle,
    Dynamic,
    Other,
}

impl LayerHas {
    pub fn of(layers: &avian3d::prelude::CollisionLayers) -> Self {
        let has = |layer: GameLayer| layers.memberships.has_all(layer);
        if has(GameLayer::Player) {
            Self::Player
        } else if has(GameLayer::Vehicle) {
            Self::Vehicle
        } else if has(GameLayer::Dynamic) {
            Self::Dynamic
        } else {
            Self::Other
        }
    }
}

/// On a collider or on the body it belongs to: what it is made of.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MadeOf(pub Material);
