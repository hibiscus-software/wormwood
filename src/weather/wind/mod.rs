/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The wind from the weather: the surface wind that moves the grass and
//! drives the wind sound (written into `world::wind`, which adds the
//! travelling gust fronts, gust groups and the short-term wander), the
//! wind aloft that carries the clouds, and the Beaufort scale.
//!
//! The surface speed is at 2 m above the grass; the Beaufort scale and the
//! climate's station wind are at 10 m. Over short grass (roughness length
//! about 3 cm) the log wind profile puts the 10 m wind about 1.38 times
//! the 2 m wind.

use bevy::prelude::*;

use super::{WeatherState, WeatherSystems};
use crate::world::wind::{Wind, WindSystems, direction_from};

/// Wind aloft above the gradient level grows slowly with height: power law
/// with this exponent...
const ALOFT_EXPONENT: f32 = 0.1;
/// ...from the top of the boundary layer, metres.
const GRADIENT_HEIGHT: f32 = 1_000.0;
/// The gradient wind is veered clockwise from the surface wind by this
/// angle (Ekman turning, northern hemisphere).
pub const VEER_DEGREES: f32 = 25.0;
/// Roughness length of the meadow, metres.
const ROUGHNESS: f32 = 0.03;
/// Upper bounds of Beaufort forces 0 to 11, m/s at 10 m.
const BEAUFORT_LIMITS: [f32; 12] = [
    0.5, 1.6, 3.4, 5.5, 8.0, 10.8, 13.9, 17.2, 20.8, 24.5, 28.5, 32.7,
];

pub(super) fn build(app: &mut App) {
    app.configure_sets(Update, WeatherSystems::Wind.before(WindSystems))
        .add_systems(Update, feed_surface_wind.in_set(WeatherSystems::Wind));
}

/// Copies the state's mean wind into the wind field.
fn feed_surface_wind(weather: Res<WeatherState>, mut wind: ResMut<Wind>) {
    wind.set_mean(weather.wind_from, weather.wind_speed, weather.gustiness);
}

/// Wind speed at 10 m from the speed at 2 m (log profile over grass).
pub fn speed_at_10m(speed_2m: f32) -> f32 {
    speed_2m * (10.0 / ROUGHNESS).ln() / (2.0 / ROUGHNESS).ln()
}

/// Beaufort force (0 to 12) of a 10 m wind speed.
pub fn beaufort(speed_10m: f32) -> u8 {
    BEAUFORT_LIMITS
        .iter()
        .position(|&limit| speed_10m < limit)
        .unwrap_or(BEAUFORT_LIMITS.len()) as u8
}

/// Name of a Beaufort force.
pub fn beaufort_name(force: u8) -> &'static str {
    const NAMES: [&str; 13] = [
        "calm",
        "light air",
        "light breeze",
        "gentle breeze",
        "moderate breeze",
        "fresh breeze",
        "strong breeze",
        "near gale",
        "gale",
        "strong gale",
        "storm",
        "violent storm",
        "hurricane force",
    ];
    NAMES[usize::from(force.min(12))]
}

/// Wind velocity (m/s, world XZ) at a height above the ground: the
/// gradient wind, veered from the surface direction, a little faster still
/// higher up.
pub fn wind_aloft(weather: &WeatherState, height: f32) -> Vec2 {
    let factor = (height.max(100.0) / GRADIENT_HEIGHT).powf(ALOFT_EXPONENT);
    let towards = direction_from(weather.wind_from + VEER_DEGREES);
    towards * weather.gradient_wind * factor
}

/// The wind at the high cloud layer (7 km, `HIGH_CLOUD_HEIGHT` in
/// `shaders/sky/ambient_types.wesl`) against the gradient wind: stronger
/// (the upper westerlies) and veered further.
const HIGH_SPEEDUP: f32 = 2.5;
const HIGH_VEER_DEGREES: f32 = 20.0;

/// Wind velocity (m/s, world XZ) at the high cloud layer.
pub fn wind_high(weather: &WeatherState) -> Vec2 {
    let towards = direction_from(weather.wind_from + VEER_DEGREES + HIGH_VEER_DEGREES);
    towards * weather.gradient_wind * HIGH_SPEEDUP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beaufort_scale() {
        assert_eq!(beaufort(0.2), 0);
        assert_eq!(beaufort(4.0), 3);
        assert_eq!(beaufort(18.0), 8);
        assert_eq!(beaufort_name(beaufort(18.0)), "gale");
        assert!((speed_at_10m(1.0) - 1.383).abs() < 0.01);
    }

    #[test]
    fn aloft_is_faster_and_veered() {
        let weather = WeatherState {
            wind_from: 270.0,
            wind_speed: 3.0,
            gradient_wind: 9.0,
            ..default()
        };
        let aloft = wind_aloft(&weather, 1_000.0);
        assert!((aloft.length() - 9.0).abs() < 1e-3);
        // A westerly blows east (+X); veered clockwise it comes from the
        // west-north-west and gains a southward (+Z) part.
        assert!(aloft.x > 0.0 && aloft.y > 0.0, "{aloft}");
        let angle = aloft.y.atan2(aloft.x).to_degrees();
        assert!((angle - VEER_DEGREES).abs() < 1e-3, "{angle}");
    }
}
