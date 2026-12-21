/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Precipitation: what falls, from the weather state alone.
//!
//! - [`intensity`]: what rain of a given rate is made of (drop size, fall
//!   speed, density, streak length).
//! - [`rain`]: the streaks around the camera.
//! - [`showers`]: where convective rain falls: under its cores, not
//!   everywhere.
//! - [`occlusion`]: the top-down cover depth that stops rain under roofs
//!   and trees.
//!
//! [`Rain`] holds the rain falling now at the player. It is derived from
//! [`WeatherState`] every frame (the liquid share of its precipitation,
//! and for showers the core overhead), with the rain of any storm cell
//! overhead (`weather::storm`), and read by everything that shows or
//! sounds rain.

pub mod intensity;
pub mod occlusion;
pub mod rain;
pub mod showers;

use bevy::prelude::*;

use super::{
    WeatherState, WeatherSystems,
    simulation::{Field, WeatherControl},
    storm::StormLocal,
};
pub use intensity::RainModel;
pub use showers::{ShowerOverhead, shower_share};

/// The rain falling now, at the player.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Deref)]
pub struct Rain(pub RainModel);

/// The liquid share of a weather state's precipitation, mm/h.
pub fn liquid_rate(weather: &WeatherState) -> f32 {
    weather.precipitation.max(0.0) * (1.0 - weather.snow_fraction.clamp(0.0, 1.0))
}

impl Rain {
    /// The rain of a weather state over the country around: its
    /// precipitation less the share that falls as snow.
    pub fn of(weather: &WeatherState) -> Self {
        Self(RainModel::for_rate(liquid_rate(weather)))
    }

    /// The rain of a weather state at the player, with that much of a
    /// shower's core overhead (0 to 1) and a storm cell's rain, mm/h.
    pub fn at_player(weather: &WeatherState, overhead: f32, storm: f32) -> Self {
        let liquid = 1.0 - weather.snow_fraction.clamp(0.0, 1.0);
        Self(RainModel::for_rate(
            showers::rate_at_player(weather, overhead) + storm.max(0.0) * liquid,
        ))
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Rain>()
        .init_resource::<ShowerOverhead>()
        .add_systems(Update, derive_rain.in_set(WeatherSystems::Precipitation));
    occlusion::build(app);
    rain::build(app);
}

fn derive_rain(
    weather: Res<WeatherState>,
    control: Res<WeatherControl>,
    overhead: Res<ShowerOverhead>,
    storm: Res<StormLocal>,
    mut rain: ResMut<Rain>,
) {
    // A rate set by hand is the rate at the player, wherever the showers
    // are.
    let next = if control.overrides.get(Field::Precipitation).is_some() {
        Rain::of(&weather)
    } else {
        Rain::at_player(&weather, overhead.0, storm.rain)
    };
    rain.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::{intensity::RainClass, *};
    use crate::weather::WeatherPreset;

    #[test]
    fn rain_is_the_liquid_share() {
        let mut weather = WeatherPreset::Rain.state();
        weather.precipitation = 4.0;
        assert_eq!(Rain::of(&weather).rate, 4.0);
        weather.snow_fraction = 0.75;
        assert_eq!(Rain::of(&weather).rate, 1.0);
        weather.snow_fraction = 1.0;
        assert_eq!(Rain::of(&weather).class(), RainClass::None);
        assert_eq!(Rain::of(&WeatherPreset::Clear.state()).density, 0.0);
        // A storm cell overhead rains whatever the country's rate is.
        let dry = WeatherPreset::Scattered.state();
        assert_eq!(Rain::at_player(&dry, 0.0, 0.0).rate, 0.0);
        assert_eq!(Rain::at_player(&dry, 0.0, 40.0).rate, 40.0);
    }
}
