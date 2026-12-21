/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Showers: rain that falls under single cells of convective cloud, with
//! dry air between.
//!
//! A regime's precipitation is its rain over the country around. Out of a
//! layer of cloud it falls evenly, and that is the rain at the player too.
//! Out of convective cloud it falls in cores, a few hundred metres across
//! and some kilometres apart, much heavier than the regime's rate and dry
//! in between. Where the cores are is the clouds' business (their weather
//! map: the thick cells of the deepest parts of the field, the same ones
//! `shaders/clouds/medium.wesl` hangs its shafts under), so the sky hands
//! [`ShowerOverhead`] back: how much of a core stands over the player.
//! The rain at the player follows it. A shaft on the horizon is then rain
//! that is really falling there and may arrive, and a shower passes over
//! in minutes as its cloud does.

use bevy::prelude::*;

use super::{intensity::RainModel, liquid_rate};
use crate::{
    weather::{WeatherState, wind::wind_aloft},
    world::wind::direction_from,
};

/// Cloud types (`WeatherState::cloud_type`) over which rain turns from an
/// even fall out of a layer into showers under the cells of convective
/// cloud.
const SHOWER_TYPES: (f32, f32) = (0.3, 0.8);
/// Rain rate in the core of a shower, mm/h, for 1 mm/h over the country:
/// a core is heavy whatever the mean, and grows with the square root of
/// it (6 mm/h for 0.25, 21 for 3, 42 for 12).
const CORE_RATE: f32 = 12.0;

/// The ramp of the cloud cover over the coverage field, and the bands of
/// the thickness field and of the cell field that hold a core. The same
/// numbers as `COVER_RAMP`, `SHAFT_FIELD` and `SHAFT_CELLS` in
/// `shaders/clouds/medium.wesl`: the rain falls where the shafts hang.
const COVER_RAMP: f32 = 0.18;
const CORE_FIELD: (f32, f32) = (0.78, 0.86);
const CORE_CELLS: (f32, f32) = (0.15, 0.5);

/// How much of a shower's core stands over the player, 0 (between
/// showers) to 1 (in the middle of one). Written by the clouds.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShowerOverhead(pub f32);

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much of the rain falls as showers, 0 (steady rain from a layer: the
/// same for kilometres around) to 1 (showers: shafts under single cells,
/// with clear air between).
pub fn shower_share(weather: &WeatherState) -> f32 {
    smoothstep(SHOWER_TYPES.0, SHOWER_TYPES.1, weather.cloud_type)
}

/// Rain rate in the cores of a weather state's showers, mm/h.
pub fn core_rate(weather: &WeatherState) -> f32 {
    liquid_rate(weather).sqrt() * CORE_RATE
}

/// The share of a core over a point of the weather map, from the map's
/// coverage, cell and thickness fields there (0 to 1) and the cloud cover.
pub fn core_share(coverage: f32, cells: f32, field: f32, cover: f32) -> f32 {
    let threshold = 1.0 - cover.clamp(0.0, 1.0);
    smoothstep(threshold, threshold + COVER_RAMP, coverage)
        * smoothstep(CORE_FIELD.0, CORE_FIELD.1, field)
        * smoothstep(CORE_CELLS.0, CORE_CELLS.1, cells)
}

/// How far behind its cloud a shower's rain lands, metres (XZ). A drop
/// leaves the cloud with the cloud's wind and falls into slower air: with
/// the wind falling off evenly to the ground it lands
/// (aloft − surface) × fall time / 2 behind.
pub fn trail(weather: &WeatherState) -> Vec2 {
    let core = RainModel::for_rate(core_rate(weather));
    let aloft = wind_aloft(weather, weather.cloud_base);
    let surface = direction_from(weather.wind_from) * weather.wind_speed;
    let fall_time = weather.cloud_base / core.fall_speed.max(1.0);
    (aloft - surface) * 0.5 * fall_time
}

/// The rain rate at the player, mm/h: the steady share of the weather's
/// rain, and the showers' share where a core is overhead.
pub fn rate_at_player(weather: &WeatherState, overhead: f32) -> f32 {
    let showers = shower_share(weather);
    liquid_rate(weather) * (1.0 - showers) + core_rate(weather) * showers * overhead.clamp(0.0, 1.0)
}

/// The part of a rain rate at the player that is a shower's, mm/h.
pub fn shower_rate(weather: &WeatherState, rate: f32) -> f32 {
    (rate - liquid_rate(weather) * (1.0 - shower_share(weather))).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::WeatherPreset;

    #[test]
    fn steady_rain_ignores_the_cores() {
        let rain = WeatherPreset::Rain.state();
        assert_eq!(shower_share(&rain), 0.0);
        assert_eq!(rate_at_player(&rain, 0.0), rain.precipitation);
        assert_eq!(rate_at_player(&rain, 1.0), rain.precipitation);
        assert_eq!(shower_rate(&rain, rain.precipitation), 0.0);
    }

    #[test]
    fn showers_fall_under_their_cores() {
        let showers = WeatherPreset::Showers.state();
        assert_eq!(shower_share(&showers), 1.0);
        // Dry between them, heavy in the middle of one.
        assert_eq!(rate_at_player(&showers, 0.0), 0.0);
        let core = rate_at_player(&showers, 1.0);
        assert!(core > 5.0 * showers.precipitation, "{core}");
        assert_eq!(core, core_rate(&showers));
        assert_eq!(shower_rate(&showers, core), core);
        // And continuous on the way in.
        let mut previous = 0.0;
        for step in 1..=100 {
            let rate = rate_at_player(&showers, step as f32 / 100.0);
            assert!(rate > previous && rate - previous < 0.3);
            previous = rate;
        }
    }

    #[test]
    fn cores_are_a_small_part_of_the_cloud() {
        // No core without cloud, in thin cloud or at a cell's rim.
        assert_eq!(core_share(0.1, 1.0, 1.0, 0.6), 0.0);
        assert_eq!(core_share(1.0, 1.0, 0.5, 0.6), 0.0);
        assert_eq!(core_share(1.0, 0.1, 1.0, 0.6), 0.0);
        assert_eq!(core_share(1.0, 1.0, 1.0, 0.6), 1.0);
        // The map's fields are uniform on 0..1: the mean share of a core
        // over a covered sky is about a tenth.
        let steps = 40;
        let mut sum = 0.0;
        for i in 0..steps {
            for j in 0..steps {
                let at = |k: i32| (k as f32 + 0.5) / steps as f32;
                sum += core_share(1.0, at(i), at(j), 1.0);
            }
        }
        let mean = sum / (steps * steps) as f32;
        assert!((0.08..0.16).contains(&mean), "{mean}");
    }
}
