/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Scripted, physically based exposure (see docs/decisions/0005-sky.md).
//!
//! The camera is metered like an incident-light meter on the ground: the
//! horizontal illuminance follows from the sun and moon altitudes through a
//! measured clear-sky table, plus an airglow/starlight floor. It is a pure
//! function of the clock (no lag when scrubbing, reproducible screenshots).
//! Below twilight levels a night compensation keeps night dark instead of
//! metering it to mid-grey, and a mesopic shift drains colour as the eye does.

use bevy::{camera::Exposure, prelude::*, render::view::ColorGrading};

use super::celestial::{SkyState, SkySystems};
use crate::render::MainCamera;

/// Horizontal illuminance on the ground under a clear sky (direct + sky),
/// log10 lux, by sun altitude in degrees. After the U.S. Naval Observatory /
/// Bond & Henderson tables; the twilight end includes no airglow.
const CLEAR_SKY: [(f32, f32); 19] = [
    (-18.0, -3.2),
    (-15.0, -2.6),
    (-12.0, -2.05),
    (-9.0, -0.9),
    (-6.0, 0.55),
    (-4.0, 1.3),
    (-2.0, 2.0),
    (-1.0, 2.4),
    (0.0, 2.85),
    (2.0, 3.3),
    (5.0, 3.75),
    (10.0, 4.15),
    (15.0, 4.4),
    (20.0, 4.55),
    (30.0, 4.75),
    (45.0, 4.92),
    (60.0, 5.0),
    (75.0, 5.03),
    (90.0, 5.05),
];

/// Solar illuminance above the atmosphere the table is relative to, lux.
const TABLE_SOLAR_CONSTANT: f32 = 128_000.0;

/// Airglow plus integrated starlight on a moonless night, lux.
pub const NIGHT_FLOOR_LUX: f32 = 1.0e-3;

/// Incident-light meter calibration constant (flat sensor).
const METER_CALIBRATION: f32 = 250.0;

/// Night compensation: below this illuminance the exposure no longer meters
/// the scene to mid-grey...
const COMPENSATION_START_LUX: f32 = 100.0;
/// ...but only follows this fraction of each further stop of darkening.
const COMPENSATION_STRENGTH: f32 = 0.45;
/// Never expose brighter than this.
const MIN_EV100: f32 = -4.5;

/// Mesopic range (log10 lux): photopic above, fully mesopic below.
const MESOPIC_RANGE: (f32, f32) = (1.0, -1.5);
const MESOPIC_SATURATION: f32 = 0.45;
/// Colour temperature shift at full mesopic (negative is bluer).
const MESOPIC_TEMPERATURE: f32 = -0.15;

pub(super) fn build(app: &mut App) {
    app.add_systems(Update, apply_exposure.in_set(SkySystems::Apply));
}

/// Ground illuminance from a body at `altitude` (radians) relative to its
/// brightness above the atmosphere, from the clear-sky table.
pub(super) fn clear_sky_fraction(altitude: f32) -> f32 {
    let degrees = altitude.to_degrees();
    let (first, last) = (CLEAR_SKY[0], CLEAR_SKY[CLEAR_SKY.len() - 1]);
    let log_lux = if degrees <= first.0 {
        first.1
    } else if degrees >= last.0 {
        last.1
    } else {
        let i = CLEAR_SKY.partition_point(|&(a, _)| a <= degrees);
        let ((a0, l0), (a1, l1)) = (CLEAR_SKY[i - 1], CLEAR_SKY[i]);
        l0 + (l1 - l0) * (degrees - a0) / (a1 - a0)
    };
    10f32.powf(log_lux) / TABLE_SOLAR_CONSTANT
}

/// Estimated horizontal illuminance on the ground, lux.
pub fn ground_illuminance(state: &SkyState) -> f32 {
    state.sun_illuminance * clear_sky_fraction(state.sun_altitude)
        + state.moon_illuminance * clear_sky_fraction(state.moon_altitude)
        + NIGHT_FLOOR_LUX
}

/// Camera exposure for a ground illuminance, with night compensation.
pub fn ev100(illuminance: f32) -> f32 {
    let metered = (illuminance * 100.0 / METER_CALIBRATION).log2();
    let darker = (COMPENSATION_START_LUX / illuminance).log2().max(0.0);
    (metered + COMPENSATION_STRENGTH * darker).max(MIN_EV100)
}

/// 0 in daylight, 1 at full mesopic vision.
pub fn mesopic(illuminance: f32) -> f32 {
    let (start, end) = MESOPIC_RANGE;
    let t = ((start - illuminance.log10()) / (start - end)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn apply_exposure(
    state: Res<SkyState>,
    mut cameras: Query<(&mut Exposure, &mut ColorGrading), With<MainCamera>>,
) {
    let illuminance = ground_illuminance(&state);
    let night = mesopic(illuminance);
    for (mut exposure, mut grading) in &mut cameras {
        exposure.ev100 = ev100(illuminance);
        grading.global.post_saturation = 1.0 + (MESOPIC_SATURATION - 1.0) * night;
        grading.global.temperature = MESOPIC_TEMPERATURE * night;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(sun_deg: f32, moon_deg: f32, moon_lux: f32) -> SkyState {
        SkyState {
            sun_altitude: sun_deg.to_radians(),
            sun_illuminance: TABLE_SOLAR_CONSTANT,
            moon_altitude: moon_deg.to_radians(),
            moon_illuminance: moon_lux,
            ..default()
        }
    }

    #[test]
    fn day_and_night_levels() {
        let noon = ev100(ground_illuminance(&state(60.0, -30.0, 0.3)));
        assert!((14.5..16.0).contains(&noon), "noon EV {noon}");
        let full_moon = ev100(ground_illuminance(&state(-30.0, 50.0, 0.3)));
        assert!((-1.5..2.0).contains(&full_moon), "full moon EV {full_moon}");
        let moonless = ev100(ground_illuminance(&state(-30.0, -30.0, 0.3)));
        assert!((-4.6..-2.0).contains(&moonless), "moonless EV {moonless}");
        assert!(full_moon > moonless + 2.0);
    }

    #[test]
    fn exposure_is_continuous_through_the_day() {
        let mut previous = ev100(ground_illuminance(&state(-40.0, -40.0, 0.0)));
        let mut degrees = -40.0;
        while degrees <= 90.0 {
            let ev = ev100(ground_illuminance(&state(degrees, -40.0, 0.0)));
            assert!(ev >= previous - 1e-4, "exposure dropped at {degrees}°");
            assert!(
                ev - previous < 0.2,
                "jump of {} EV at {degrees}°",
                ev - previous
            );
            previous = ev;
            degrees += 0.05;
        }
    }

    #[test]
    fn mesopic_only_at_night() {
        assert_eq!(mesopic(100_000.0), 0.0);
        assert_eq!(mesopic(30.0), 0.0);
        assert_eq!(mesopic(1.0e-3), 1.0);
    }
}
