/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weather: one simulation owns the state of the air and drives clouds,
//! fog, wind and sound.
//!
//! - [`state`]: [`WeatherState`], the single source of truth, and the
//!   named regimes it blends between.
//! - [`climate`]: monthly normals from a published station record, read
//!   for any date, and the season.
//! - [`simulation`]: moves the state on: seeded regimes weighted by the
//!   climate, the daily cycle, forced regimes and values.
//! - [`wind`]: turns the state's wind into the moving wind field
//!   (`world::wind`) and the wind aloft that carries the clouds.
//! - [`storm`]: thunderstorm cells, which travel across the country and
//!   bring their own wind, cold and rain where they pass.
//! - [`precipitation`]: the rain that falls, from its rate.
//! - [`debug`]: the Weather tab of the debug panel.

pub mod climate;
pub mod debug;
pub mod precipitation;
pub mod simulation;
pub mod state;
pub mod storm;
pub mod wetness;
pub mod wind;

use bevy::prelude::*;

pub use state::{WeatherState, presets::WeatherPreset};

/// Weather ordering in `Update`: the state is simulated, the storm cells
/// add what they bring to the player's place, then the wind (before
/// `world::wind` advances the gust field) and the precipitation are
/// derived from it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeatherSystems {
    Simulate,
    Storm,
    Wind,
    Precipitation,
}

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeatherState>().configure_sets(
            Update,
            (
                WeatherSystems::Simulate,
                WeatherSystems::Storm,
                (WeatherSystems::Wind, WeatherSystems::Precipitation),
            )
                .chain(),
        );
        climate::build(app);
        simulation::build(app);
        storm::build(app);
        wind::build(app);
        precipitation::build(app);
        wetness::build(app);
        debug::build(app);
    }
}
