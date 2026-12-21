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
