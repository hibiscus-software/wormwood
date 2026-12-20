/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Low-precision solar position (Astronomical Almanac), accurate to about
//! 0.01° between 1950 and 2050.

use crate::core::time::calendar::J2000;

/// Apparent solar position.
#[derive(Clone, Copy, Debug)]
pub struct SolarPosition {
    /// Right ascension, radians.
    pub right_ascension: f64,
    /// Declination, radians.
    pub declination: f64,
    /// Earth–Sun distance in astronomical units.
    pub distance_au: f64,
}

pub fn solar_position(julian_day: f64) -> SolarPosition {
    let n = julian_day - J2000;
    let mean_longitude = (280.460 + 0.985_647_4 * n).to_radians();
    let mean_anomaly = (357.528 + 0.985_600_3 * n).to_radians();
    let ecliptic_longitude = mean_longitude
        + (1.915f64.to_radians()) * mean_anomaly.sin()
        + (0.020f64.to_radians()) * (2.0 * mean_anomaly).sin();
    let obliquity = (23.439 - 0.000_000_4 * n).to_radians();
    let (sin_l, cos_l) = ecliptic_longitude.sin_cos();
    SolarPosition {
        right_ascension: (obliquity.cos() * sin_l).atan2(cos_l),
        declination: (obliquity.sin() * sin_l).asin(),
        distance_au: 1.000_14
            - 0.016_71 * mean_anomaly.cos()
            - 0.000_14 * (2.0 * mean_anomaly).cos(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::time::calendar::julian_day;

    #[test]
    fn solstice_and_equinox_declinations() {
        let june = solar_position(julian_day(2026, 6, 21.5));
        assert!((june.declination.to_degrees() - 23.44).abs() < 0.05);
        let december = solar_position(julian_day(2026, 12, 21.5));
        assert!((december.declination.to_degrees() + 23.44).abs() < 0.05);
        let march = solar_position(julian_day(2026, 3, 20.6));
        assert!(march.declination.to_degrees().abs() < 0.2);
        // Perihelion in early January, aphelion in early July.
        assert!(solar_position(julian_day(2026, 1, 3.5)).distance_au < 0.984);
        assert!(solar_position(julian_day(2026, 7, 6.5)).distance_au > 1.016);
    }
}
