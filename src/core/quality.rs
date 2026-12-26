/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Graphics quality tiers, the per-tier budgets later stages read, and the
//! tier chosen for each feature.

use std::fmt;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// A graphics quality tier.
///
/// Systems that scale with quality read [`GraphicsQuality::budget`] instead of
/// matching on the tier themselves, so all budgets live in one table. Each
/// feature has its own tier ([`QualityLevels`]); a system reads its feature's
/// resource ([`TextureQuality`], [`ShadowQuality`], [`GrassQuality`],
/// [`FogQuality`], [`CloudQuality`], [`WeatherQuality`], [`WaterQuality`]) and the part of the
/// budget that belongs to it. The cloud budgets live with the clouds (`sky::clouds::settings`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    /// Plants: how far the full mesh of a tree is drawn, and how far its
    /// reduced mesh before the impostor takes over (metres, for a plant at
    /// its grown size). See `world::vegetation::render::lod`.
    pub tree_near: f32,
    pub tree_mesh: f32,
    /// How far from the camera the plants of a map made from data stand
    /// at all, metres: the 64 m cells of the stand within it are spawned,
    /// the rest wait (the far wood is handoff 08b's). Never less than the
    /// reduced mesh's range and a cell. See
    /// `world::vegetation::placement`.
    pub stand_range: f32,
    /// Whether the far level of a vehicle casts shadows
    /// (`vehicle::lod`). It was the plants' cards' switch as well; those
    /// cast on every tier since handoff 08f, into the far cascades only
    /// (`render::shadow_reach`).
    pub tree_far_shadows: bool,
    /// Terrain: the distances (metres) at which a chunk goes from every
    /// height sample to every 2nd, 4th and 8th. They follow the grass
    /// tier. See `world::terrain::lod`.
    pub terrain_levels: [f32; 3],
    /// Fog ray-march segments inside the shadow distance (light shafts).
    pub fog_near_steps: u32,
    /// Fog segments beyond the shadow distance (unshadowed, smooth light).
    pub fog_far_steps: u32,
    /// Fog segments for the ambient light (full resolution, no shadows).
    pub fog_ambient_steps: u32,
    /// Rain: the most streaks drawn (a downpour uses them all), and the
    /// edge in texels of the top-down cover depth that stops rain under
    /// roofs and trees. See `weather::precipitation`.
    pub rain_streaks: u32,
    pub rain_cover_size: u32,
    /// Most rain splashes on the ground around the camera.
    pub rain_splashes: u32,
}

impl GraphicsQuality {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Ultra];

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
                tree_near: 7.0,
                tree_mesh: 30.0,
                stand_range: 130.0,
                tree_far_shadows: false,
                terrain_levels: [120.0, 300.0, 650.0],
                fog_near_steps: 10,
                fog_far_steps: 4,
                fog_ambient_steps: 4,
                rain_streaks: 30_000,
                rain_cover_size: 128,
                rain_splashes: 1_500,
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
                tree_near: 9.0,
                tree_mesh: 40.0,
                stand_range: 160.0,
                tree_far_shadows: false,
                terrain_levels: [160.0, 380.0, 800.0],
                fog_near_steps: 16,
                fog_far_steps: 6,
                fog_ambient_steps: 6,
                rain_streaks: 60_000,
                rain_cover_size: 256,
                rain_splashes: 3_000,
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
                tree_near: 12.0,
                tree_mesh: 50.0,
                stand_range: 200.0,
                tree_far_shadows: false,
                terrain_levels: [200.0, 450.0, 900.0],
                fog_near_steps: 24,
                fog_far_steps: 8,
                fog_ambient_steps: 8,
                rain_streaks: 120_000,
                rain_cover_size: 512,
                rain_splashes: 6_000,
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
                tree_near: 20.0,
                tree_mesh: 90.0,
                stand_range: 280.0,
                tree_far_shadows: true,
                terrain_levels: [300.0, 650.0, 1300.0],
                fog_near_steps: 40,
                fog_far_steps: 12,
                fog_ambient_steps: 8,
                rain_streaks: 200_000,
                rain_cover_size: 1024,
                rain_splashes: 12_000,
            },
        }
    }
}

impl fmt::Display for GraphicsQuality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// The tier of each feature. All four equal is one of the presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QualityLevels {
    /// Texture resolution: ground, grass, moon, stars.
    pub textures: GraphicsQuality,
    /// Sun and moon shadow maps: cascades, size and distance.
    pub shadows: GraphicsQuality,
    /// Grass density and range.
    pub grass: GraphicsQuality,
    /// Fog ray-march steps and the sky's scattering tables.
    pub fog: GraphicsQuality,
    /// Cloud ray-march steps, resolution and reprojection.
    pub clouds: GraphicsQuality,
    /// Rain: streak count and the resolution of its maps.
    pub weather: GraphicsQuality,
    /// The river and the brook: reflection, refraction, detail, mesh.
    pub water: GraphicsQuality,
}

impl QualityLevels {
    /// Every feature at `tier`.
    pub fn uniform(tier: GraphicsQuality) -> Self {
        Self {
            textures: tier,
            shadows: tier,
            grass: tier,
            fog: tier,
            clouds: tier,
            weather: tier,
            water: tier,
        }
    }

    /// The preset these levels match, or `None` for a custom mix.
    pub fn preset(self) -> Option<GraphicsQuality> {
        (self == Self::uniform(self.textures)).then_some(self.textures)
    }
}

impl fmt::Display for QualityLevels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.preset() {
            Some(tier) => write!(f, "{tier}"),
            None => write!(
                f,
                "Custom (textures {}, shadows {}, grass {}, fog {}, clouds {}, weather {}, \
                 water {})",
                self.textures,
                self.shadows,
                self.grass,
                self.fog,
                self.clouds,
                self.weather,
                self.water
            ),
        }
    }
}

macro_rules! feature_quality {
    ($(#[$doc:meta] $name:ident => $field:ident),* $(,)?) => {
        $(
            #[$doc]
            #[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Deref)]
            pub struct $name(pub GraphicsQuality);
        )*

        /// Inserts the feature tiers for `levels`.
        pub(super) fn insert_feature_quality(app: &mut App, levels: QualityLevels) {
            $(app.insert_resource($name(levels.$field));)*
        }

        /// Copies changed tiers from the settings, so each feature's systems
        /// only see a change to their own tier.
        #[allow(clippy::too_many_arguments)]
        pub(super) fn follow_settings(
            settings: Res<super::Settings>,
            $(mut $field: ResMut<$name>,)*
        ) {
            let levels = settings.graphics.quality;
            $($field.set_if_neq($name(levels.$field));)*
        }
    };
}

feature_quality! {
    /// The texture tier.
    TextureQuality => textures,
    /// The shadow tier.
    ShadowQuality => shadows,
    /// The grass tier.
    GrassQuality => grass,
    /// The fog and sky tier.
    FogQuality => fog,
    /// The cloud tier.
    CloudQuality => clouds,
    /// The rain tier.
    WeatherQuality => weather,
    /// The tier of the river and the brook.
    WaterQuality => water,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_custom() {
        for tier in GraphicsQuality::ALL {
            assert_eq!(QualityLevels::uniform(tier).preset(), Some(tier));
        }
        let mixed = QualityLevels {
            grass: GraphicsQuality::Low,
            ..default()
        };
        assert_eq!(mixed.preset(), None);
    }
}
