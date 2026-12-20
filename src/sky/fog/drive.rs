/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Fog density over the day, as a pure function of the sky state.
//!
//! Radiation mist forms as the ground cools after sunset, is densest around
//! sunrise and burns off in the first hours of sunshine; a light haze stays
//! all day. The cycle is keyed to the local sunrise and sunset (from the
//! sun's hour angle and declination), so it follows the season and the
//! latitude, and it is continuous: smoothstep between keys, and the dawn
//! peak and midday clearing fade out as the night or the day gets too short
//! for them (polar day and night).

use bevy::prelude::*;

use super::{FogLayer, FogState};
use crate::{core::FogSettings, sky::SkyState};

/// Visibility for a 5% contrast threshold: extinction = 3.0 / visibility
/// (the meteorological definition, −ln 0.05).
pub(super) const CONTRAST_LN: f32 = 2.995_732;

/// Hours after sunrise the dawn mist stays at its peak...
const PEAK_HOURS: f32 = 1.0;
/// ...and by when it has burnt off.
const BURN_OFF_HOURS: f32 = 3.5;
/// Hours before sunset the evening mist starts to form...
const EVENING_START_HOURS: f32 = 2.5;
/// ...and after sunset it reaches its dusk density.
const DUSK_HOURS: f32 = 0.5;
/// Hours before sunrise the night mist reaches its peak.
const NIGHT_PEAK_HOURS: f32 = 1.0;
/// Day (or night) length below which the midday clearing (or the night
/// mist) fades out, hours.
const FULL_CYCLE_HOURS: f32 = 6.0;

/// Extinction coefficient (1/m) for a meteorological visibility.
pub fn extinction_for_visibility(visibility_m: f32) -> f32 {
    CONTRAST_LN / visibility_m.max(1.0)
}

/// Sun hour angle (radians, positive west of the meridian) and declination
/// (radians) from its direction and the observer's latitude. World axes:
/// +X east, +Y up, −Z north.
fn hour_angle_and_declination(sun: Vec3, latitude: f32) -> (f32, f32) {
    let (sin_lat, cos_lat) = latitude.sin_cos();
    let pole = Vec3::new(0.0, sin_lat, -cos_lat);
    // Where the celestial equator crosses the meridian, south of the zenith.
    let meridian = Vec3::new(0.0, cos_lat, sin_lat);
    let declination = sun.dot(pole).clamp(-1.0, 1.0).asin();
    let hour_angle = (-sun.x).atan2(sun.dot(meridian));
    (hour_angle, declination)
}

/// Mist strength over the day: 1 in the densest dawn mist, `dusk` half an
/// hour after sunset, 0 in the clear middle of the day.
///
/// `hours_since_sunrise` is in `[0, 24)`; `day_hours` is the time from
/// sunrise to sunset.
pub fn mist_factor(hours_since_sunrise: f32, day_hours: f32, dusk: f32) -> f32 {
    let day = day_hours.clamp(0.0, 24.0);
    let night = 24.0 - day;
    // The dawn peak needs a night to form, the midday clearing needs a day.
    let night_weight = smoothstep((night / FULL_CYCLE_HOURS).min(1.0));
    let day_weight = smoothstep((day / FULL_CYCLE_HOURS).min(1.0));
    // The evening dip and the midday clearing both come from the day's
    // warmth: with no day to speak of, they fade back to the night's peak.
    let peak = night_weight;
    let dusk = peak + (dusk * night_weight - peak) * day_weight;
    let clear = peak * (1.0 - day_weight);
    let keys = [
        (0.0, peak),
        (PEAK_HOURS.min(0.15 * day), peak),
        (BURN_OFF_HOURS.min(0.4 * day), clear),
        (day - EVENING_START_HOURS.min(0.3 * day), clear),
        (day + DUSK_HOURS.min(0.1 * night), dusk),
        (24.0 - NIGHT_PEAK_HOURS.min(0.15 * night), peak),
        (24.0, peak),
    ];
    let t = hours_since_sunrise.rem_euclid(24.0);
    for pair in keys.windows(2) {
        let ((t0, v0), (t1, v1)) = (pair[0], pair[1]);
        if t <= t1 {
            if t1 - t0 <= f32::EPSILON {
                return v1;
            }
            return v0 + (v1 - v0) * smoothstep((t - t0) / (t1 - t0));
        }
    }
    peak
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Hours since the (geometric) sunrise and the day length, from the sky.
pub fn solar_day(state: &SkyState, latitude_deg: f64) -> (f32, f32) {
    let latitude = (latitude_deg as f32).to_radians();
    let (hour_angle, declination) = hour_angle_and_declination(state.sun_direction, latitude);
    // Sunrise hour angle: cos H0 = −tan φ tan δ (0 in polar night, π in
    // polar day).
    let cos_h0 = (-latitude.tan() * declination.tan()).clamp(-1.0, 1.0);
    let h0 = cos_h0.acos();
    let to_hours = 12.0 / std::f32::consts::PI;
    let day_hours = 2.0 * h0 * to_hours;
    let since_sunrise = ((hour_angle + h0) * to_hours).rem_euclid(24.0);
    (since_sunrise, day_hours)
}

/// The fog for the current sky, from the settings' visibilities.
pub fn fog_for(state: &SkyState, latitude_deg: f64, settings: &FogSettings) -> FogState {
    let (since_sunrise, day_hours) = solar_day(state, latitude_deg);
    let dawn = extinction_for_visibility(settings.dawn_visibility_m);
    let dusk = extinction_for_visibility(settings.dusk_visibility_m);
    let mist = mist_factor(since_sunrise, day_hours, (dusk / dawn).min(1.0));
    FogState {
        enabled: settings.enabled,
        mist: FogLayer {
            extinction: dawn * mist,
            scale_height: settings.mist_height_m.max(1.0),
        },
        haze: FogLayer {
            extinction: extinction_for_visibility(settings.haze_visibility_m),
            scale_height: settings.haze_height_m.max(1.0),
        },
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Settings, time::WorldClock};

    fn fog_at(clock: &WorldClock) -> FogState {
        fog_for(
            &SkyState::at(clock),
            clock.latitude_deg,
            &FogSettings::default(),
        )
    }

    fn visibility(fog: &FogState) -> f32 {
        fog.visibility_at(fog.base_height)
    }

    #[test]
    fn hour_angle_matches_the_clock() {
        // Mid-October at 51° N: day about 10.6 h, apparent noon about 12:45
        // local (UTC+3, 30.1° E, equation of time +14 min).
        let mut clock = WorldClock::from_settings(&Settings::default().time);
        clock.set_time_of_day(12.75);
        let (since_sunrise, day) = solar_day(&SkyState::at(&clock), clock.latitude_deg);
        assert!((day - 10.6).abs() < 0.15, "day length {day}");
        assert!((since_sunrise - day / 2.0).abs() < 0.1, "{since_sunrise}");
    }

    #[test]
    fn dense_at_dawn_clear_at_noon_back_at_dusk() {
        let mut clock = WorldClock::from_settings(&Settings::default().time);
        let mut at = |hours: f64| {
            clock.set_time_of_day(hours);
            visibility(&fog_at(&clock))
        };
        let (dawn, noon, dusk, night) = (at(7.0), at(13.0), at(17.5), at(23.0));
        assert!(dawn < 400.0, "07:00 visibility {dawn} m");
        assert!(noon > 3_500.0, "13:00 visibility {noon} m");
        assert!(dusk < 2_000.0 && dusk > dawn, "17:30 visibility {dusk} m");
        assert!(night < dusk, "23:00 visibility {night} m");
    }

    /// No pops: the mist never jumps within a game minute, at any season or
    /// latitude, including polar day and night.
    #[test]
    fn continuous_over_days() {
        for (latitude, day) in [
            (51.0, 288),
            (51.0, 172),
            (51.0, 355),
            (70.0, 172),
            (70.0, 355),
        ] {
            let mut settings = Settings::default();
            settings.time.latitude_deg = latitude;
            settings.time.start_day_of_year = day;
            settings.time.start_hour = 0.0;
            let mut clock = WorldClock::from_settings(&settings.time);
            let mut previous = fog_at(&clock).mist.extinction;
            for _ in 0..3 * 24 * 60 {
                clock.advance_game_seconds(60.0);
                let next = fog_at(&clock).mist.extinction;
                let peak = extinction_for_visibility(300.0);
                assert!(
                    (next - previous).abs() < 0.03 * peak,
                    "mist jumps at {latitude}° day {day}, {:?}",
                    clock.local()
                );
                previous = next;
            }
        }
    }
}
