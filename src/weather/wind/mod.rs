/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The wind from the weather: the surface wind that moves the grass
//! (written into `world::wind`) and the wind aloft that carries the clouds.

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

pub(super) fn build(app: &mut App) {
    app.configure_sets(Update, WeatherSystems::Wind.before(WindSystems))
        .add_systems(Update, feed_surface_wind.in_set(WeatherSystems::Wind));
}

/// Copies the state's mean wind into the wind field.
fn feed_surface_wind(weather: Res<WeatherState>, mut wind: ResMut<Wind>) {
    wind.direction = direction_from(weather.wind_from);
    wind.speed = weather.wind_speed;
    wind.gustiness = weather.gustiness;
}

/// Wind velocity (m/s, world XZ) at a height above the ground: the
/// gradient wind, veered from the surface direction, a little faster still
/// higher up.
pub fn wind_aloft(weather: &WeatherState, height: f32) -> Vec2 {
    let factor = (height.max(100.0) / GRADIENT_HEIGHT).powf(ALOFT_EXPONENT);
    let towards = direction_from(weather.wind_from + VEER_DEGREES);
    towards * weather.gradient_wind * factor
}

#[cfg(test)]
mod tests {
    use super::*;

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
