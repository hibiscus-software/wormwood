/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Simplified lunar theory after Paul Schlyter, "How to compute planetary
//! positions": mean orbital elements plus the largest perturbations. Good to
//! a few arcminutes, which yields the 29.53 day synodic month, the 5.1°
//! inclination, the 27.55 day anomalistic month and the daily rise/set drift.

use bevy::math::DVec3;

use crate::core::time::calendar::J2000;

/// Equatorial Earth radius in kilometres (the unit of the lunar distance).
pub const EARTH_RADIUS_KM: f64 = 6378.14;
/// Mean lunar radius in kilometres.
pub const MOON_RADIUS_KM: f64 = 1737.4;

/// Schlyter's day 0 is 1999-12-31 0h UT, 1.5 days before J2000.
const SCHLYTER_EPOCH_OFFSET: f64 = 1.5;

/// Geocentric lunar position.
#[derive(Clone, Copy, Debug)]
pub struct LunarPosition {
    /// Geocentric position in the equatorial frame of date, Earth radii.
    pub equatorial: DVec3,
    /// Obliquity of the ecliptic, radians.
    pub obliquity: f64,
}

/// Normalises an angle in degrees to radians.
fn rad(degrees: f64) -> f64 {
    degrees.rem_euclid(360.0).to_radians()
}

pub fn lunar_position(julian_day: f64) -> LunarPosition {
    let d = julian_day - J2000 + SCHLYTER_EPOCH_OFFSET;

    // Lunar orbital elements.
    let node = rad(125.1228 - 0.052_953_808_3 * d);
    let inclination = 5.1454f64.to_radians();
    let perigee = rad(318.0634 + 0.164_357_322_3 * d);
    let semi_major = 60.2666;
    let eccentricity = 0.054_900;
    let mean_anomaly = rad(115.3654 + 13.064_992_950_9 * d);

    // Solar elements, for the perturbations.
    let sun_perigee = rad(282.9404 + 4.709_35e-5 * d);
    let sun_anomaly = rad(356.0470 + 0.985_600_258_5 * d);

    // Kepler's equation.
    let mut eccentric = mean_anomaly
        + eccentricity * mean_anomaly.sin() * (1.0 + eccentricity * mean_anomaly.cos());
    for _ in 0..5 {
        eccentric -= (eccentric - eccentricity * eccentric.sin() - mean_anomaly)
            / (1.0 - eccentricity * eccentric.cos());
    }
    let xv = semi_major * (eccentric.cos() - eccentricity);
    let yv = semi_major * (1.0 - eccentricity * eccentricity).sqrt() * eccentric.sin();
    let true_anomaly = yv.atan2(xv);
    let mut distance = xv.hypot(yv);

    let (sin_n, cos_n) = node.sin_cos();
    let (sin_vw, cos_vw) = (true_anomaly + perigee).sin_cos();
    let xh = distance * (cos_n * cos_vw - sin_n * sin_vw * inclination.cos());
    let yh = distance * (sin_n * cos_vw + cos_n * sin_vw * inclination.cos());
    let zh = distance * sin_vw * inclination.sin();
    let mut longitude = yh.atan2(xh);
    let mut latitude = zh.atan2(xh.hypot(yh));

    // Perturbations.
    let sun_longitude = sun_anomaly + sun_perigee;
    let moon_longitude = mean_anomaly + perigee + node;
    let elongation = moon_longitude - sun_longitude;
    let argument = moon_longitude - node;
    let (mm, ms, dd, ff) = (mean_anomaly, sun_anomaly, elongation, argument);
    let degrees = |x: f64| x.to_radians();
    longitude += degrees(
        -1.274 * (mm - 2.0 * dd).sin() + 0.658 * (2.0 * dd).sin()
            - 0.186 * ms.sin()
            - 0.059 * (2.0 * mm - 2.0 * dd).sin()
            - 0.057 * (mm - 2.0 * dd + ms).sin()
            + 0.053 * (mm + 2.0 * dd).sin()
            + 0.046 * (2.0 * dd - ms).sin()
            + 0.041 * (mm - ms).sin()
            - 0.035 * dd.sin()
            - 0.031 * (mm + ms).sin()
            - 0.015 * (2.0 * ff - 2.0 * dd).sin()
            + 0.011 * (mm - 4.0 * dd).sin(),
    );
    latitude += degrees(
        -0.173 * (ff - 2.0 * dd).sin()
            - 0.055 * (mm - ff - 2.0 * dd).sin()
            - 0.046 * (mm + ff - 2.0 * dd).sin()
            + 0.033 * (ff + 2.0 * dd).sin()
            + 0.017 * (2.0 * mm + ff).sin(),
    );
    distance += -0.58 * (mm - 2.0 * dd).cos() - 0.46 * (2.0 * dd).cos();

    // Ecliptic to equatorial.
    let obliquity = (23.4393 - 3.563e-7 * d).to_radians();
    let ecliptic = DVec3::new(
        latitude.cos() * longitude.cos(),
        latitude.cos() * longitude.sin(),
        latitude.sin(),
    ) * distance;
    let (sin_e, cos_e) = obliquity.sin_cos();
    LunarPosition {
        equatorial: DVec3::new(
            ecliptic.x,
            ecliptic.y * cos_e - ecliptic.z * sin_e,
            ecliptic.y * sin_e + ecliptic.z * cos_e,
        ),
        obliquity,
    }
}

/// North pole of the ecliptic in the equatorial frame. The Moon's spin axis
/// stays within 1.5° of it, which is how the lunar disc is oriented.
pub fn ecliptic_pole(obliquity: f64) -> DVec3 {
    DVec3::new(0.0, -obliquity.sin(), obliquity.cos())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::time::calendar::julian_day,
        sky::{celestial::frames::equatorial_direction, sun::solar::solar_position},
    };

    /// Angle in degrees between the geocentric Moon and Sun.
    fn elongation(jd: f64) -> f64 {
        let sun = solar_position(jd);
        let sun = equatorial_direction(sun.right_ascension, sun.declination);
        let moon = lunar_position(jd).equatorial.normalize();
        moon.angle_between(sun).to_degrees()
    }

    #[test]
    fn eclipses_of_2026() {
        // Total lunar eclipse, greatest 2026-03-03 11:33 UT: Moon opposite
        // the Sun within the Earth's umbra (well under 1°).
        let lunar = elongation(julian_day(2026, 3, 3.0 + 11.55 / 24.0));
        assert!(lunar > 179.3, "lunar eclipse elongation {lunar}");
        // Total solar eclipse, greatest 2026-08-12 17:46 UT. Its gamma is
        // 0.898: the shadow axis misses the Earth's centre by 0.9 Earth radii,
        // so the geocentric separation is about 0.9 × 0.95° (lunar parallax).
        let solar = elongation(julian_day(2026, 8, 12.0 + 17.77 / 24.0));
        assert!(
            (0.75..1.0).contains(&solar),
            "solar eclipse elongation {solar}"
        );
    }

    #[test]
    fn synodic_month() {
        // New moons over ten years: single lunations range from 29.27 to
        // 29.83 days, so a long span is needed to pin down the mean.
        let start = julian_day(2026, 1, 1.0);
        let step = 1.0 / 24.0;
        let mut minima = Vec::new();
        let (mut previous, mut current) = (elongation(start - step), elongation(start));
        let mut jd = start;
        while jd < start + 3650.0 {
            let next = elongation(jd + step);
            if current < previous && current <= next && current < 10.0 {
                minima.push(jd);
            }
            (previous, current) = (current, next);
            jd += step;
        }
        let mean = (minima[minima.len() - 1] - minima[0]) / (minima.len() - 1) as f64;
        assert!((mean - 29.530_59).abs() < 0.01, "mean synodic month {mean}");
    }

    #[test]
    fn distance_range() {
        let start = julian_day(2026, 1, 1.0);
        let (mut near, mut far) = (f64::MAX, 0.0f64);
        for hour in 0..(24 * 400) {
            let km = lunar_position(start + hour as f64 / 24.0)
                .equatorial
                .length()
                * EARTH_RADIUS_KM;
            near = near.min(km);
            far = far.max(km);
        }
        // Perigee 356 400 - 370 400 km, apogee 404 000 - 406 700 km.
        assert!((355_000.0..371_000.0).contains(&near), "perigee {near}");
        assert!((403_500.0..407_500.0).contains(&far), "apogee {far}");
    }
}
