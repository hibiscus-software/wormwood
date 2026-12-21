/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The fog that goes with the weather: radiation mist scaled by the state
//! (clouds and wind stop the night-time cooling that forms it), haze from
//! the air mass, fog that stands at any time of day, and the rain itself,
//! which closes the distance in as it gets heavier.

use bevy::prelude::*;

use super::{FogLayer, FogState};
use crate::weather::{
    WeatherState,
    precipitation::{Rain, shower_share},
};

/// Applies the weather to the time-of-day fog (the end of
/// `FogSystems::Drive`).
pub(super) fn apply_weather(weather: Res<WeatherState>, mut fog: ResMut<FogState>) {
    let next = with_weather(&fog, &weather);
    fog.set_if_neq(next);
}

pub fn with_weather(fog: &FogState, w: &WeatherState) -> FogState {
    let radiation = fog.mist.extinction * w.mist.max(0.0);
    let standing = w.fog_density.max(0.0);
    let mist_extinction = radiation + standing;
    // One layer carries both: its scale height is their weighted mean.
    let mist_height = if mist_extinction > 0.0 {
        (radiation * fog.mist.scale_height + standing * w.fog_height.max(1.0)) / mist_extinction
    } else {
        fog.mist.scale_height
    };
    // Steady rain fills the air from the ground to the cloud base for
    // kilometres around. It rides in the haze layer, whose scale height
    // moves towards the base's. Showers end a little way off: the clouds'
    // march draws them (`shaders/clouds/march.wesl`).
    let haze = fog.haze.extinction * w.haze.max(0.0);
    let haze_height = fog.haze.scale_height * w.haze_height.max(0.1);
    let rain = Rain::of(w).extinction * (1.0 - shower_share(w));
    let deep = haze + rain;
    let deep_height = if deep > 0.0 {
        (haze * haze_height + rain * w.cloud_base.max(haze_height)) / deep
    } else {
        haze_height
    };
    FogState {
        mist: FogLayer {
            extinction: mist_extinction,
            scale_height: mist_height,
        },
        haze: FogLayer {
            extinction: deep,
            scale_height: deep_height,
        },
        ..fog.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::WeatherPreset;

    /// Heavier rain, shorter view; none of it without rain.
    #[test]
    fn rain_closes_the_distance() {
        let fog = FogState {
            haze: FogLayer {
                extinction: 2.0e-4,
                scale_height: 250.0,
            },
            ..default()
        };
        let visibility = |rate: f32| {
            let weather = WeatherState {
                precipitation: rate,
                snow_fraction: 0.0,
                ..WeatherPreset::Rain.state()
            };
            with_weather(&fog, &weather).visibility_at(0.0)
        };
        let dry = visibility(0.0);
        assert!(visibility(1.0) < dry && visibility(1.0) > 4_000.0);
        assert!(visibility(10.0) < 2_000.0);
        assert!(visibility(50.0) < 800.0 && visibility(50.0) > 300.0);
        // A shower is not fog: it ends a little way off.
        let shower = WeatherState {
            precipitation: 10.0,
            snow_fraction: 0.0,
            ..WeatherPreset::Showers.state()
        };
        let no_rain = WeatherState {
            precipitation: 0.0,
            ..shower
        };
        assert_eq!(with_weather(&fog, &shower), with_weather(&fog, &no_rain));
        let mut previous = dry;
        for step in 1..=2000 {
            let now = visibility(step as f32 * 0.01);
            assert!(
                now <= previous && previous - now < 0.12 * previous,
                "{step}"
            );
            previous = now;
        }
    }
}
