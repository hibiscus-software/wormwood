/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Coordinate frames: equatorial (RA/Dec) to world.
//!
//! World axes: +X east, +Y up, −Z north. Equatorial axes: +X towards RA 0h on
//! the celestial equator, +Y towards RA 6h, +Z towards the north celestial
//! pole.

use bevy::math::{DMat3, DVec3};

use crate::core::time::calendar::J2000;

/// Greenwich mean sidereal time in radians (IAU 1982, low precision).
pub fn greenwich_sidereal_time(julian_day: f64) -> f64 {
    let d = julian_day - J2000;
    let hours = 18.697_374_558 + 24.065_709_824_419_08 * d;
    (hours.rem_euclid(24.0) / 24.0) * std::f64::consts::TAU
}

/// Rotation taking equatorial unit vectors to world directions for an
/// observer at `latitude` / `longitude` (radians, north / east positive).
pub fn world_from_equatorial(julian_day: f64, latitude: f64, longitude: f64) -> DMat3 {
    // Local sidereal time: the right ascension currently on the meridian.
    let theta = greenwich_sidereal_time(julian_day) + longitude;
    let (sin_t, cos_t) = theta.sin_cos();
    let (sin_p, cos_p) = latitude.sin_cos();
    // Rows of east, north and up as functions of the equatorial vector.
    let east = DVec3::new(-sin_t, cos_t, 0.0);
    let north = DVec3::new(-sin_p * cos_t, -sin_p * sin_t, cos_p);
    let up = DVec3::new(cos_p * cos_t, cos_p * sin_t, sin_p);
    // World = (east, up, -north); build from rows by transposing columns.
    DMat3::from_cols(east, up, -north).transpose()
}

/// Unit vector for right ascension / declination (radians).
pub fn equatorial_direction(right_ascension: f64, declination: f64) -> DVec3 {
    let (sin_d, cos_d) = declination.sin_cos();
    let (sin_a, cos_a) = right_ascension.sin_cos();
    DVec3::new(cos_d * cos_a, cos_d * sin_a, sin_d)
}

/// Altitude (radians) of a world direction above the horizon.
pub fn altitude(direction: DVec3) -> f64 {
    direction.y.clamp(-1.0, 1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::time::calendar::julian_day;

    #[test]
    fn celestial_pole_sits_at_latitude_due_north() {
        let latitude = 50.45f64.to_radians();
        for hours in [0.0, 6.0, 13.0, 21.5] {
            let jd = julian_day(2026, 6, 21.0) + hours / 24.0;
            let m = world_from_equatorial(jd, latitude, 30.52f64.to_radians());
            let pole = m * DVec3::Z;
            assert!((altitude(pole) - latitude).abs() < 1e-9);
            assert!(
                pole.x.abs() < 1e-9 && pole.z < 0.0,
                "pole not due north: {pole}"
            );
        }
    }

    #[test]
    fn rotation_is_orthonormal() {
        let m = world_from_equatorial(J2000 + 1234.567, 0.88, 0.53);
        assert!((m * m.transpose() - DMat3::IDENTITY).abs_diff_eq(DMat3::ZERO, 1e-12));
        assert!((m.determinant() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn stars_rise_in_the_east() {
        // A star on the celestial equator with hour angle -6h is rising due east.
        let (latitude, longitude) = (0.88, 0.53);
        let jd = J2000 + 100.25;
        let lst = greenwich_sidereal_time(jd) + longitude;
        let star = equatorial_direction(lst + std::f64::consts::FRAC_PI_2, 0.0);
        let world = world_from_equatorial(jd, latitude, longitude) * star;
        assert!((world - DVec3::X).length() < 1e-9, "{world}");
    }
}
