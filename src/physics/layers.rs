/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Collision layers.

use avian3d::prelude::*;

/// Collision layers. Every collider in the game picks one of the presets
/// below instead of building masks ad hoc.
#[expect(dead_code, reason = "used once terrain and player land")]
#[derive(PhysicsLayer, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameLayer {
    /// Static ground. Also Avian's default layer (bit 0).
    #[default]
    Terrain,
    /// The player's character body.
    Player,
    /// Simulated props.
    Dynamic,
}

#[expect(dead_code, reason = "used once terrain and player land")]
impl GameLayer {
    pub fn terrain() -> CollisionLayers {
        CollisionLayers::new(Self::Terrain, [Self::Player, Self::Dynamic])
    }

    pub fn player() -> CollisionLayers {
        CollisionLayers::new(Self::Player, [Self::Terrain, Self::Dynamic])
    }

    pub fn dynamic() -> CollisionLayers {
        CollisionLayers::new(Self::Dynamic, [Self::Terrain, Self::Player, Self::Dynamic])
    }

    /// What the player's movement queries collide with.
    pub fn player_query_mask() -> LayerMask {
        [Self::Terrain, Self::Dynamic].into()
    }
}
