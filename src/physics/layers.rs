/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Collision layers.

use avian3d::prelude::*;

/// Collision layers. Every collider in the game picks one of the presets
/// below instead of building masks ad hoc.
#[derive(PhysicsLayer, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameLayer {
    /// Static ground. Also Avian's default layer (bit 0).
    #[default]
    Terrain,
    /// The player's character body.
    Player,
    /// Simulated props.
    Dynamic,
    /// Items lying in the world: they rest on the ground and on props,
    /// and the player walks through them.
    Item,
    /// The hulls and floors of vehicles. The player stands on them and
    /// walks into them; wheels have no colliders.
    Vehicle,
}

impl GameLayer {
    pub fn terrain() -> CollisionLayers {
        CollisionLayers::new(
            Self::Terrain,
            [Self::Player, Self::Dynamic, Self::Item, Self::Vehicle],
        )
    }

    pub fn player() -> CollisionLayers {
        CollisionLayers::new(Self::Player, [Self::Terrain, Self::Dynamic, Self::Vehicle])
    }

    pub fn dynamic() -> CollisionLayers {
        CollisionLayers::new(
            Self::Dynamic,
            [
                Self::Terrain,
                Self::Player,
                Self::Dynamic,
                Self::Item,
                Self::Vehicle,
            ],
        )
    }

    pub fn item() -> CollisionLayers {
        CollisionLayers::new(
            Self::Item,
            [Self::Terrain, Self::Dynamic, Self::Item, Self::Vehicle],
        )
    }

    /// Vehicles meet the ground, props, the player, loose items and each
    /// other.
    pub fn vehicle() -> CollisionLayers {
        CollisionLayers::new(
            Self::Vehicle,
            [
                Self::Terrain,
                Self::Player,
                Self::Dynamic,
                Self::Item,
                Self::Vehicle,
            ],
        )
    }

    /// What a look for something to pick up can hit: items, and whatever
    /// would hide one.
    pub fn interact_query_mask() -> LayerMask {
        [Self::Terrain, Self::Dynamic, Self::Item, Self::Vehicle].into()
    }

    /// What a vehicle's panel must not swing into: the ground, props,
    /// other vehicles and whoever stands in its way.
    pub fn panel_query_mask() -> LayerMask {
        [Self::Terrain, Self::Player, Self::Dynamic, Self::Vehicle].into()
    }

    /// What a bullet can strike: everything but what lies loose.
    pub fn bullet_query_mask() -> LayerMask {
        [Self::Terrain, Self::Player, Self::Dynamic, Self::Vehicle].into()
    }

    /// What the player's movement queries collide with.
    pub fn player_query_mask() -> LayerMask {
        [Self::Terrain, Self::Dynamic, Self::Vehicle].into()
    }
}
