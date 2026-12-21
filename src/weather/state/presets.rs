/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The weather regimes: named targets the simulation blends towards.
//!
//! Values follow `docs/art-direction.md`: low stratus and stratocumulus are
//! the normal state, fair-weather cumulus the exception. Cloud cover is the
//! sky fraction an observer would report (oktas / 8). Cloud extinction comes
//! from liquid water content and droplet size, σ = 3 LWC / (2 ρ r): about
//! 0.035 /m for stratus, 0.045 /m for stratocumulus, 0.05 /m for small
//! cumulus (10 µm droplets), more in deep rain cloud. Fog extinction is
//! 3 / visibility (5% contrast).
//!
//! A regime's `temperature` is its anomaly from the month's climate (cloud
//! and rain keep the day cooler); `wind_from` is ignored (the direction is
//! the simulation's), as are `wetness` (it follows the rain) and
//! `snow_fraction` (it follows the temperature).

use std::fmt;

use super::WeatherState;

/// A weather regime. The keys `1` to `5` select the first five.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeatherPreset {
    Clear,
    Scattered,
    Broken,
    Overcast,
    LowOvercast,
    Fog,
    Rain,
    Showers,
    Thunderstorm,
}

impl WeatherPreset {
    pub const ALL: [Self; 9] = [
        Self::Clear,
        Self::Scattered,
        Self::Broken,
        Self::Overcast,
        Self::LowOvercast,
        Self::Fog,
        Self::Rain,
        Self::Showers,
        Self::Thunderstorm,
    ];

    /// Parses a regime name as written in capture variables.
    pub fn from_name(name: &str) -> Option<Self> {
        let key = name
            .trim()
            .to_ascii_lowercase()
            .replace(['-', '_', ' '], "");
        Self::ALL
            .into_iter()
            .find(|preset| preset.to_string().replace(' ', "") == key)
    }

    pub fn state(self) -> WeatherState {
        // Shared by most regimes; each overrides what differs.
        let base = WeatherState {
            cloud_cover: 0.75,
            cloud_type: 0.45,
            cloud_base: 800.0,
            cloud_top: 1_600.0,
            cloud_extinction: 0.045,
            cloud_fill: 0.1,
            high_cloud: 0.35,
            mist: 0.6,
            fog_density: 0.0,
            fog_height: 80.0,
            haze: 1.0,
            haze_height: 1.0,
            wind_from: 270.0,
            wind_speed: 3.0,
            gradient_wind: 9.0,
            gustiness: 0.5,
            precipitation: 0.0,
            snow_fraction: 0.0,
            temperature: 0.0,
            humidity: 0.78,
            wetness: 0.0,
            storm_energy: 0.0,
        };
        match self {
            // One okta of small fair-weather cumulus; cleaner, drier air.
            Self::Clear => WeatherState {
                cloud_cover: 0.06,
                cloud_type: 0.9,
                cloud_base: 1_400.0,
                cloud_top: 2_300.0,
                cloud_extinction: 0.05,
                cloud_fill: 0.0,
                high_cloud: 0.2,
                mist: 1.0,
                haze: 0.7,
                wind_speed: 2.5,
                gradient_wind: 7.0,
                gustiness: 0.6,
                temperature: 1.0,
                humidity: 0.66,
                ..base
            },
            // Three oktas of cumulus and stratocumulus; convective gusts.
            Self::Scattered => WeatherState {
                cloud_cover: 0.38,
                cloud_type: 0.75,
                cloud_base: 1_100.0,
                cloud_top: 2_200.0,
                cloud_extinction: 0.05,
                cloud_fill: 0.0,
                high_cloud: 0.25,
                mist: 0.85,
                haze: 0.85,
                wind_speed: 3.5,
                gradient_wind: 9.0,
                gustiness: 0.7,
                temperature: 0.8,
                humidity: 0.7,
                ..base
            },
            // Six oktas of stratocumulus with breaks: the usual sky.
            Self::Broken => base,
            // A closed stratocumulus deck with visible cells; no radiation
            // mist under it (clouds stop the night-time cooling).
            Self::Overcast => WeatherState {
                cloud_cover: 0.98,
                cloud_type: 0.25,
                cloud_base: 600.0,
                cloud_top: 1_400.0,
                cloud_extinction: 0.04,
                cloud_fill: 0.55,
                high_cloud: 0.5,
                mist: 0.3,
                haze: 1.6,
                haze_height: 1.5,
                wind_speed: 3.0,
                gradient_wind: 9.0,
                gustiness: 0.4,
                temperature: -0.5,
                humidity: 0.84,
                ..base
            },
            // Low stratus with a standing mist under it (about 2.5 km).
            Self::LowOvercast => WeatherState {
                cloud_cover: 1.0,
                cloud_type: 0.0,
                cloud_base: 180.0,
                cloud_top: 650.0,
                cloud_extinction: 0.035,
                cloud_fill: 0.8,
                high_cloud: 0.3,
                mist: 0.15,
                fog_density: 1.2e-3,
                fog_height: 80.0,
                haze: 3.0,
                haze_height: 2.5,
                wind_speed: 1.8,
                gradient_wind: 6.0,
                gustiness: 0.25,
                temperature: -1.0,
                humidity: 0.93,
                ..base
            },
            // Radiation fog under a lifting stratus: about 300 m at the
            // ground, nearly calm.
            Self::Fog => WeatherState {
                cloud_cover: 0.9,
                cloud_type: 0.0,
                cloud_base: 250.0,
                cloud_top: 600.0,
                cloud_extinction: 0.035,
                cloud_fill: 0.7,
                high_cloud: 0.1,
                mist: 0.5,
                fog_density: 1.0e-2,
                fog_height: 40.0,
                haze: 3.0,
                haze_height: 2.0,
                wind_speed: 0.7,
                gradient_wind: 4.0,
                gustiness: 0.2,
                temperature: -1.5,
                humidity: 0.98,
                ..base
            },
            // Nimbostratus: a deep, closed, dark deck with steady rain. The
            // rain itself takes the distance (`sky::fog::weather`): about
            // 5 km of visibility in it.
            Self::Rain => WeatherState {
                cloud_cover: 1.0,
                cloud_type: 0.05,
                cloud_base: 400.0,
                cloud_top: 2_500.0,
                cloud_extinction: 0.06,
                cloud_fill: 0.95,
                high_cloud: 0.9,
                mist: 0.1,
                haze: 1.0,
                haze_height: 2.0,
                wind_speed: 4.0,
                gradient_wind: 12.0,
                gustiness: 0.5,
                precipitation: 1.5,
                temperature: -2.0,
                humidity: 0.95,
                ..base
            },
            // Cumulus congestus with showers between sunny spells.
            Self::Showers => WeatherState {
                cloud_cover: 0.6,
                cloud_type: 1.0,
                cloud_base: 900.0,
                cloud_top: 3_500.0,
                cloud_extinction: 0.06,
                cloud_fill: 0.1,
                high_cloud: 0.45,
                mist: 0.5,
                haze: 0.9,
                wind_speed: 5.0,
                gradient_wind: 12.0,
                gustiness: 0.9,
                precipitation: 2.5,
                temperature: -0.5,
                humidity: 0.8,
                storm_energy: 0.3,
                ..base
            },
            // Thundery weather: the unstable air the storm cells grow in
            // (`weather::storm`). Towering cumulus over the country, dry
            // between the storms; the rain, the squall and the cold come
            // with a cell where it passes.
            Self::Thunderstorm => WeatherState {
                cloud_cover: 0.62,
                cloud_type: 1.0,
                cloud_base: 800.0,
                cloud_top: 4_000.0,
                cloud_extinction: 0.07,
                cloud_fill: 0.1,
                high_cloud: 0.8,
                mist: 0.2,
                haze: 1.0,
                haze_height: 1.5,
                wind_speed: 4.5,
                gradient_wind: 15.0,
                gustiness: 0.8,
                precipitation: 0.0,
                temperature: -1.0,
                humidity: 0.85,
                storm_energy: 1.0,
                ..base
            },
        }
    }
}

impl fmt::Display for WeatherPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Clear => "clear",
            Self::Scattered => "scattered",
            Self::Broken => "broken",
            Self::Overcast => "overcast",
            Self::LowOvercast => "low overcast",
            Self::Fog => "fog",
            Self::Rain => "rain",
            Self::Showers => "showers",
            Self::Thunderstorm => "thunderstorm",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for preset in WeatherPreset::ALL {
            assert_eq!(WeatherPreset::from_name(&preset.to_string()), Some(preset));
        }
        assert_eq!(
            WeatherPreset::from_name("Low-Overcast"),
            Some(WeatherPreset::LowOvercast)
        );
    }

    #[test]
    fn layers_are_ordered() {
        for preset in WeatherPreset::ALL {
            let w = preset.state();
            assert!(
                w.cloud_base > 50.0 && w.cloud_top > w.cloud_base + 200.0,
                "{preset}"
            );
            assert!((0.0..=1.0).contains(&w.cloud_cover), "{preset}");
            assert!(w.gradient_wind > w.wind_speed, "{preset}");
        }
    }
}
