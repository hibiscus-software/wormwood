/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Graphics quality tiers and the per-tier budgets later stages read.

use std::fmt;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// The active graphics quality tier.
///
/// Systems that scale with quality read [`GraphicsQuality::budget`] instead of
/// matching on the tier themselves, so all budgets live in one table.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GraphicsQuality {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

/// Per-tier resource budgets.
#[derive(Clone, Copy, Debug)]
pub struct QualityBudget {
    /// Largest texture edge in pixels. Ultra uses the source's full size.
    #[expect(dead_code, reason = "read once textures land")]
    pub max_texture_size: u32,
    /// Number of directional-light shadow cascades.
    pub shadow_cascades: usize,
    /// Distance in metres covered by directional shadows.
    pub shadow_distance: f32,
    /// Shadow map edge in pixels.
    pub shadow_map_size: u32,
    /// Grass: blades per square metre at full density, the radius (metres)
    /// that keeps full density, the far limit (metres) and the range within
    /// which blades cast shadows. See `world::grass::settings`.
    pub grass_density: f32,
    pub grass_near: f32,
    pub grass_distance: f32,
    pub grass_shadow_distance: f32,
    /// Fog ray-march segments inside the shadow distance (light shafts).
    pub fog_near_steps: u32,
    /// Fog segments beyond the shadow distance (unshadowed, smooth light).
    pub fog_far_steps: u32,
}

impl GraphicsQuality {
    pub fn budget(self) -> QualityBudget {
        match self {
            Self::Low => QualityBudget {
                max_texture_size: 1024,
                shadow_cascades: 2,
                shadow_distance: 60.0,
                shadow_map_size: 1024,
                grass_density: 400.0,
                grass_near: 5.0,
                grass_distance: 60.0,
                grass_shadow_distance: 8.0,
                fog_near_steps: 10,
                fog_far_steps: 4,
            },
            Self::Medium => QualityBudget {
                max_texture_size: 2048,
                shadow_cascades: 3,
                shadow_distance: 100.0,
                shadow_map_size: 2048,
                grass_density: 900.0,
                grass_near: 7.0,
                grass_distance: 90.0,
                grass_shadow_distance: 12.0,
                fog_near_steps: 16,
                fog_far_steps: 6,
            },
            Self::High => QualityBudget {
                max_texture_size: 4096,
                shadow_cascades: 4,
                shadow_distance: 150.0,
                shadow_map_size: 2048,
                grass_density: 1600.0,
                grass_near: 9.0,
                grass_distance: 120.0,
                grass_shadow_distance: 16.0,
                fog_near_steps: 24,
                fog_far_steps: 8,
            },
            Self::Ultra => QualityBudget {
                max_texture_size: u32::MAX,
                shadow_cascades: 4,
                shadow_distance: 250.0,
                shadow_map_size: 4096,
                grass_density: 1800.0,
                grass_near: 10.0,
                grass_distance: 150.0,
                grass_shadow_distance: 24.0,
                fog_near_steps: 40,
                fog_far_steps: 12,
            },
        }
    }
}

impl fmt::Display for GraphicsQuality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
