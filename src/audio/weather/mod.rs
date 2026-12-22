/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weather sound, read from the weather and the wind field.
//!
//! - [`wind`]: the wind ladder, buffeting and howl, grass rustle and gust
//!   swells.
//! - [`rain`]: the rain ladder, the surfaces it falls on, single drops,
//!   the distant wash, shelter and the dripping afterwards.
//! - [`foliage`]: leaves, needles, reeds and timber in the wind, and the
//!   rain on the leaves overhead.
//! - [`thunder`]: what each lightning flash is heard as, after its sound
//!   has travelled to the listener.

pub mod foliage;
pub mod rain;
pub mod thunder;
pub mod wind;

use bevy::prelude::*;

pub(super) fn build(app: &mut App) {
    wind::build(app);
    rain::build(app);
    foliage::build(app);
    thunder::build(app);
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{rain, wind};
    use crate::weather::{
        WeatherPreset,
        storm::{
            StormCells,
            cells::{passage::Passage, with_passage},
        },
    };

    /// The rain and wind sounds follow the rain rate and the wind speed,
    /// and a storm cell moves both: nothing far ahead of it, the top of
    /// both ladders as it passes over.
    #[test]
    fn a_storm_drives_the_rain_and_wind_to_the_top() {
        let weather = WeatherPreset::Thunderstorm.state();
        let mut storms = StormCells::default();
        storms.place(&weather, Vec2::ZERO, (0.0, 0.0), 0.5, 1.0);
        let cell = storms.cells[0];
        let at = |along: f32| {
            let passage = Passage::of(&cell, cell.position + cell.heading() * along);
            let felt = with_passage(&weather, &passage, |_| false);
            (passage.rain, felt.wind_speed)
        };
        let (rain_ahead, wind_ahead) = at(40_000.0);
        assert_eq!(rain_ahead, 0.0);
        assert!(wind_ahead < wind::LADDER[3].1, "{wind_ahead}");
        let steps = (-20..=20).map(|step| at(step as f32 * 0.1 * cell.radius));
        let (rain, wind) = steps.fold((0.0f32, 0.0f32), |most, (rain, wind)| {
            (most.0.max(rain), most.1.max(wind))
        });
        assert!(rain >= rain::LADDER[3].1, "{rain} mm/h");
        assert!(wind >= wind::LADDER[4].1, "{wind} m/s");
    }
}
