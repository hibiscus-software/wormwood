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
//! - [`occlusion`]: the top-down cover depth that stops rain under roofs
//!   and trees.
//!
//! [`Rain`] holds the rain falling now. It is derived from
//! [`WeatherState`] every frame (the liquid share of its precipitation)
//! and read by everything that shows or sounds rain.

pub mod intensity;
pub mod occlusion;
pub mod rain;

use bevy::prelude::*;

use super::{WeatherState, WeatherSystems};
pub use intensity::RainModel;

/// The rain falling now.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Deref)]
pub struct Rain(pub RainModel);

impl Rain {
    /// The rain of a weather state: its precipitation less the share that
    /// falls as snow.
    pub fn of(weather: &WeatherState) -> Self {
        let liquid = weather.precipitation * (1.0 - weather.snow_fraction);
        Self(RainModel::for_rate(liquid))
    }
}

/// Cloud types (`WeatherState::cloud_type`) over which rain turns from an
/// even fall out of a layer into showers under the cells of convective
/// cloud.
const SHOWER_TYPES: (f32, f32) = (0.3, 0.8);

/// How much of the rain falls as showers, 0 (steady rain from a layer: the
/// same for kilometres around) to 1 (showers: shafts under single cells,
/// with clear air between).
pub fn shower_share(weather: &WeatherState) -> f32 {
    let (low, high) = SHOWER_TYPES;
    let t = ((weather.cloud_type - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Rain>()
        .add_systems(Update, derive_rain.in_set(WeatherSystems::Precipitation));
    occlusion::build(app);
    rain::build(app);
}

fn derive_rain(weather: Res<WeatherState>, mut rain: ResMut<Rain>) {
    rain.set_if_neq(Rain::of(&weather));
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
    }
}
