/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Gregorian calendar conversions on Julian days (Meeus, Astronomical
//! Algorithms, ch. 7).

/// Julian day of the J2000.0 epoch (2000-01-01 12:00 UT).
pub const J2000: f64 = 2_451_545.0;

/// A calendar date and time of day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// Hours since midnight, `0.0..24.0`.
    pub hours: f64,
}

impl DateTime {
    /// Clock time rounded to the nearest second, in seconds since midnight.
    fn second_of_day(&self) -> u32 {
        ((self.hours * 3600.0).round() as u32).min(86_399)
    }

    pub fn hour(&self) -> u32 {
        self.second_of_day() / 3600
    }

    pub fn minute(&self) -> u32 {
        self.second_of_day() % 3600 / 60
    }

    /// Day of the year, 1-based.
    pub fn day_of_year(&self) -> u32 {
        let jd_start = julian_day(self.year, 1, 1.0);
        let jd = julian_day(self.year, self.month, self.day as f64);
        (jd - jd_start) as u32 + 1
    }
}

/// Julian day at 00:00 of the given Gregorian date plus `day` fraction.
/// `day` is 1-based and may carry a fraction (e.g. 1.5 = noon of the 1st).
pub fn julian_day(year: i32, month: u32, day: f64) -> f64 {
    let (mut y, mut m) = (year as f64, month as f64);
    if m <= 2.0 {
        y -= 1.0;
        m += 12.0;
    }
    let a = (y / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (y + 4716.0)).floor() + (30.6001 * (m + 1.0)).floor() + day + b - 1524.5
}

/// Julian day of 00:00 UT on the given day of the year (1-based).
pub fn julian_day_from_day_of_year(year: i32, day_of_year: u32) -> f64 {
    julian_day(year, 1, 1.0) + (day_of_year as f64 - 1.0)
}

/// Gregorian date and time for a Julian day.
pub fn from_julian_day(jd: f64) -> DateTime {
    let z = (jd + 0.5).floor();
    let f = jd + 0.5 - z;
    let alpha = ((z - 1_867_216.25) / 36_524.25).floor();
    let a = z + 1.0 + alpha - (alpha / 4.0).floor();
    let b = a + 1524.0;
    let c = ((b - 122.1) / 365.25).floor();
    let d = (365.25 * c).floor();
    let e = ((b - d) / 30.6001).floor();
    let day = b - d - (30.6001 * e).floor();
    let month = if e < 14.0 { e - 1.0 } else { e - 13.0 };
    let year = if month > 2.0 { c - 4716.0 } else { c - 4715.0 };
    DateTime {
        year: year as i32,
        month: month as u32,
        day: day as u32,
        hours: f * 24.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn j2000_epoch() {
        assert_eq!(julian_day(2000, 1, 1.5), J2000);
        let date = from_julian_day(J2000);
        assert_eq!((date.year, date.month, date.day), (2000, 1, 1));
        assert!((date.hours - 12.0).abs() < 1e-9);
    }

    #[test]
    fn round_trip_and_day_of_year() {
        let jd = julian_day_from_day_of_year(2026, 172) + 9.25 / 24.0;
        let date = from_julian_day(jd);
        assert_eq!((date.year, date.month, date.day), (2026, 6, 21));
        assert_eq!(date.day_of_year(), 172);
        assert_eq!((date.hour(), date.minute()), (9, 15));
    }
}
