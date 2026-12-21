/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The fog that goes with the weather: radiation mist scaled by the state
//! (clouds and wind stop the night-time cooling that forms it), haze from
//! the air mass, and fog that stands at any time of day.

use bevy::prelude::*;

use super::{FogLayer, FogState};
use crate::weather::WeatherState;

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
    FogState {
        mist: FogLayer {
            extinction: mist_extinction,
            scale_height: mist_height,
        },
        haze: FogLayer {
            extinction: fog.haze.extinction * w.haze.max(0.0),
            scale_height: fog.haze.scale_height * w.haze_height.max(0.1),
        },
        ..fog.clone()
    }
}
