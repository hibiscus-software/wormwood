/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! [`WeatherState`]: the state of the air, the single source of truth.
//!
//! Every value is continuous: clouds, fog, grass and audio read these
//! numbers and never branch on a named weather. Named regimes
//! ([`presets::WeatherPreset`]) exist only as targets the simulation blends
//! towards.

pub mod presets;

use bevy::prelude::*;

/// The weather now. Written once a frame by `weather::simulation`; read by
/// everything else.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WeatherState {
    /// Fraction of the sky covered by cloud, 0 to 1 (oktas / 8).
    pub cloud_cover: f32,
    /// Cloud type: 0 stratus, 0.5 stratocumulus, 1 cumulus.
    pub cloud_type: f32,
    /// Cloud layer base and top above the ground, metres.
    pub cloud_base: f32,
    pub cloud_top: f32,
    /// Peak extinction inside the cloud, 1/m.
    pub cloud_extinction: f32,
    /// 0 lets the coverage field open holes; 1 closes the deck (its
    /// structure stays as density variation).
    pub cloud_fill: f32,
    /// Fraction of the sky covered by high cloud (cirrus, and altostratus
    /// as it closes), 0 to 1.
    pub high_cloud: f32,

    /// Factor on the time-of-day radiation mist (dawn and dusk).
    pub mist: f32,
    /// Fog that stays at any time of day: extinction at the ground (1/m)
    /// and scale height (m).
    pub fog_density: f32,
    pub fog_height: f32,
    /// Factors on the settings' haze extinction and scale height.
    pub haze: f32,
    pub haze_height: f32,

    /// Where the surface wind comes from, degrees clockwise from north.
    pub wind_from: f32,
    /// Mean wind speed at 2 m above the ground, m/s.
    pub wind_speed: f32,
    /// Wind above the boundary layer (drives the clouds), m/s.
    pub gradient_wind: f32,
    /// 0 steady; 1 doubles the speed in the strongest gusts.
    pub gustiness: f32,

    /// Precipitation rate at the ground, mm/h.
    pub precipitation: f32,
    /// 0 all rain, 1 all snow.
    pub snow_fraction: f32,

    /// Air temperature at 2 m, °C.
    pub temperature: f32,
    /// Relative humidity, 0 to 1.
    pub humidity: f32,
    /// How wet the ground and grass are, 0 dry to 1 soaked.
    pub wetness: f32,
    /// Convective energy, 0 none to 1 a mature thunderstorm.
    pub storm_energy: f32,
}

impl Default for WeatherState {
    fn default() -> Self {
        presets::WeatherPreset::Broken.state()
    }
}

/// Blends two angles in degrees along the shorter arc.
pub fn lerp_degrees(a: f32, b: f32, t: f32) -> f32 {
    let delta = (b - a + 540.0).rem_euclid(360.0) - 180.0;
    (a + delta * t).rem_euclid(360.0)
}

impl WeatherState {
    /// Blends towards `other` by `t` (0 is `self`). Extinctions blend in log
    /// space, so a thin and a thick state meet in the middle the way they
    /// look, not the way their numbers add; the wind direction turns the
    /// short way round.
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let log_mix = |a: f32, b: f32| {
            if a <= 0.0 || b <= 0.0 {
                mix(a, b)
            } else {
                a * (b / a).powf(t)
            }
        };
        Self {
            cloud_cover: mix(self.cloud_cover, other.cloud_cover),
            cloud_type: mix(self.cloud_type, other.cloud_type),
            cloud_base: mix(self.cloud_base, other.cloud_base),
            cloud_top: mix(self.cloud_top, other.cloud_top),
            cloud_extinction: log_mix(self.cloud_extinction, other.cloud_extinction),
            cloud_fill: mix(self.cloud_fill, other.cloud_fill),
            high_cloud: mix(self.high_cloud, other.high_cloud),
            mist: mix(self.mist, other.mist),
            fog_density: mix(self.fog_density, other.fog_density),
            fog_height: mix(self.fog_height, other.fog_height),
            haze: log_mix(self.haze, other.haze),
            haze_height: mix(self.haze_height, other.haze_height),
            wind_from: lerp_degrees(self.wind_from, other.wind_from, t),
            wind_speed: mix(self.wind_speed, other.wind_speed),
            gradient_wind: mix(self.gradient_wind, other.gradient_wind),
            gustiness: mix(self.gustiness, other.gustiness),
            precipitation: mix(self.precipitation, other.precipitation),
            snow_fraction: mix(self.snow_fraction, other.snow_fraction),
            temperature: mix(self.temperature, other.temperature),
            humidity: mix(self.humidity, other.humidity),
            wetness: mix(self.wetness, other.wetness),
            storm_energy: mix(self.storm_energy, other.storm_energy),
        }
    }

    /// Height of the middle of the cloud layer, metres.
    pub fn cloud_mid_height(&self) -> f32 {
        0.5 * (self.cloud_base + self.cloud_top)
    }

    /// Clamps every value to its physical range.
    pub fn sanitized(mut self) -> Self {
        self.cloud_cover = self.cloud_cover.clamp(0.0, 1.0);
        self.cloud_type = self.cloud_type.clamp(0.0, 1.0);
        self.cloud_base = self.cloud_base.max(30.0);
        self.cloud_top = self.cloud_top.max(self.cloud_base + 50.0);
        self.cloud_extinction = self.cloud_extinction.max(0.0);
        self.cloud_fill = self.cloud_fill.clamp(0.0, 1.0);
        self.high_cloud = self.high_cloud.clamp(0.0, 1.0);
        self.mist = self.mist.max(0.0);
        self.fog_density = self.fog_density.max(0.0);
        self.fog_height = self.fog_height.max(1.0);
        self.haze = self.haze.max(0.0);
        self.haze_height = self.haze_height.max(0.1);
        self.wind_from = self.wind_from.rem_euclid(360.0);
        self.wind_speed = self.wind_speed.max(0.0);
        self.gradient_wind = self.gradient_wind.max(0.0);
        self.gustiness = self.gustiness.clamp(0.0, 1.5);
        self.precipitation = self.precipitation.max(0.0);
        self.snow_fraction = self.snow_fraction.clamp(0.0, 1.0);
        self.humidity = self.humidity.clamp(0.0, 1.0);
        self.wetness = self.wetness.clamp(0.0, 1.0);
        self.storm_energy = self.storm_energy.clamp(0.0, 1.0);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presets::WeatherPreset;

    #[test]
    fn angles_blend_the_short_way() {
        assert!((lerp_degrees(350.0, 10.0, 0.5) - 0.0).abs() < 1e-4);
        assert!((lerp_degrees(10.0, 350.0, 0.25) - 5.0).abs() < 1e-4);
        assert!((lerp_degrees(90.0, 270.0, 0.0) - 90.0).abs() < 1e-4);
    }

    #[test]
    fn blend_ends_match() {
        for preset in WeatherPreset::ALL {
            let a = preset.state();
            let b = WeatherPreset::Overcast.state();
            assert_eq!(a.lerp(&b, 0.0), a);
            let end = a.lerp(&b, 1.0);
            assert!((end.cloud_extinction - b.cloud_extinction).abs() < 1e-6);
            assert!((end.cloud_cover - b.cloud_cover).abs() < 1e-6);
            assert_eq!(a.sanitized(), a, "{preset} is in range");
        }
    }
}
