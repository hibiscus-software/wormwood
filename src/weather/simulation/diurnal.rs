/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The daily cycle, as functions of local solar time.
//!
//! Temperature bottoms out at sunrise and peaks in mid-afternoon; relative
//! humidity does the opposite (dawn mist forms in the coolest, dampest
//! hours). The surface wind follows the daytime mixing of the boundary
//! layer: light at dawn, strongest in the early afternoon, falling away in
//! the evening calm. Cloud damps all of it.

use std::f32::consts::PI;

/// Solar hour of the afternoon temperature peak.
const WARMEST_HOUR: f32 = 14.5;
/// Surface wind relative to the daily mean: calm night, afternoon peak.
const NIGHT_WIND: f32 = 0.65;
const AFTERNOON_WIND: f32 = 1.3;
/// Swing of relative humidity over the day (fraction), under a clear sky.
const HUMIDITY_SWING: f32 = 0.14;
/// How much a full cloud cover damps the daily swings.
const CLOUD_DAMPING: f32 = 0.6;

/// Sunrise in local solar hours at a latitude and day of the year
/// (declination from Cooper's formula; polar day and night clamp).
pub fn sunrise_hour(latitude_deg: f32, day_of_year: f32) -> f32 {
    let declination = (23.44f32).to_radians() * (2.0 * PI * (284.0 + day_of_year) / 365.0).sin();
    let cos_h = (-latitude_deg.to_radians().tan() * declination.tan()).clamp(-1.0, 1.0);
    let half_day = cos_h.acos() * 12.0 / PI;
    // Keep a sensible shape in polar day and night.
    (12.0 - half_day).clamp(3.0, 10.0)
}

/// Temperature shape over the day: -1 at sunrise, 1 at the afternoon peak,
/// half-cosines in between (continuous through midnight).
pub fn temperature_shape(solar_hour: f32, sunrise: f32) -> f32 {
    let h = solar_hour.rem_euclid(24.0);
    let rise = WARMEST_HOUR - sunrise;
    let fall = 24.0 - rise;
    let since_sunrise = (h - sunrise).rem_euclid(24.0);
    if since_sunrise <= rise {
        -(PI * since_sunrise / rise).cos()
    } else {
        (PI * (since_sunrise - rise) / fall).cos()
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Factor on the daily mean surface wind: the boundary layer mixes the
/// faster wind above down to the ground from mid-morning to late
/// afternoon, and decouples into the evening calm.
pub fn wind_factor(solar_hour: f32, sunrise: f32, cloud_cover: f32) -> f32 {
    let h = solar_hour.rem_euclid(24.0);
    let day = smoothstep(sunrise + 1.0, 12.0, h) * (1.0 - smoothstep(16.0, 20.0, h));
    let swing = 1.0 - CLOUD_DAMPING * cloud_cover.clamp(0.0, 1.0);
    let factor = NIGHT_WIND + (AFTERNOON_WIND - NIGHT_WIND) * day;
    1.0 + (factor - 1.0) * swing
}

/// Half the daily temperature range under this cloud cover, from the
/// climate's mean range.
pub fn temperature_amplitude(climate_range: f32, cloud_cover: f32) -> f32 {
    0.5 * climate_range.max(0.0) * (1.0 - CLOUD_DAMPING * cloud_cover.clamp(0.0, 1.0))
}

/// Offset of relative humidity from its daily mean.
pub fn humidity_offset(solar_hour: f32, sunrise: f32, cloud_cover: f32) -> f32 {
    -HUMIDITY_SWING
        * temperature_shape(solar_hour, sunrise)
        * (1.0 - CLOUD_DAMPING * cloud_cover.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coldest_at_sunrise_warmest_mid_afternoon() {
        let sunrise = sunrise_hour(51.0, 288.0);
        assert!((sunrise - 6.6).abs() < 0.3, "{sunrise}");
        assert!((temperature_shape(sunrise, sunrise) + 1.0).abs() < 1e-5);
        assert!((temperature_shape(WARMEST_HOUR, sunrise) - 1.0).abs() < 1e-5);
        // Continuous through midnight.
        let a = temperature_shape(23.999, sunrise);
        let b = temperature_shape(0.0, sunrise);
        assert!((a - b).abs() < 1e-3);
    }

    #[test]
    fn afternoon_wind_and_evening_calm() {
        let sunrise = 6.5;
        let afternoon = wind_factor(14.0, sunrise, 0.0);
        let evening = wind_factor(21.0, sunrise, 0.0);
        let dawn = wind_factor(6.0, sunrise, 0.0);
        assert!(afternoon > 1.2 && evening < 0.7 && dawn < 0.7);
        // Overcast flattens it.
        assert!(wind_factor(14.0, sunrise, 1.0) < afternoon);
        let mut previous = wind_factor(0.0, sunrise, 0.3);
        for step in 1..2400 {
            let now = wind_factor(step as f32 / 100.0, sunrise, 0.3);
            assert!((now - previous).abs() < 0.01);
            previous = now;
        }
    }
}
