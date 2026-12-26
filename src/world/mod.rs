/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The world: the map, terrain, water, wind, grass and vegetation.

mod crossings;
pub mod grass;
pub mod map;
mod props;
pub mod terrain;
pub mod vegetation;
pub mod water;
pub mod wind;

pub use props::Wettable;

use bevy::prelude::*;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            terrain::TerrainPlugin,
            wind::WindPlugin,
            grass::GrassPlugin,
            props::PropsPlugin,
            crossings::CrossingsPlugin,
            vegetation::VegetationPlugin,
            water::WaterPlugin,
        ));
    }
}
