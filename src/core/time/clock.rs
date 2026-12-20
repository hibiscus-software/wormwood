/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The world clock. Everything in the sky is a pure function of it.

use bevy::prelude::*;

use super::calendar::{self, DateTime, J2000};
use crate::core::settings::TimeSettings;

/// Seconds in a day.
pub const SECONDS_PER_DAY: f64 = 86_400.0;

/// Absolute game time plus the observer's place on Earth.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct WorldClock {
    /// Days since J2000.0 (2000-01-01 12:00), in Universal Time.
    pub days_since_j2000: f64,
    /// Observer latitude in degrees, north positive.
    pub latitude_deg: f64,
    /// Observer longitude in degrees, east positive.
    pub longitude_deg: f64,
    /// Offset of local clock time from UT, in hours (display only).
    pub utc_offset_hours: f64,
    /// Game seconds per real second.
    pub time_scale: f64,
    pub paused: bool,
}

impl WorldClock {
    pub const MIN_TIME_SCALE: f64 = 0.25;
    pub const MAX_TIME_SCALE: f64 = 16_384.0;

    pub fn from_settings(settings: &TimeSettings) -> Self {
        let mut clock = Self {
            days_since_j2000: 0.0,
            latitude_deg: settings.latitude_deg,
            longitude_deg: settings.longitude_deg,
            utc_offset_hours: settings.utc_offset_hours,
            time_scale: 24.0 / settings.day_length_hours.max(1e-3),
            paused: false,
        };
        clock.set_local_date(
            settings.start_year,
            settings.start_day_of_year,
            settings.start_hour,
        );
        clock
    }

    /// Julian day (UT).
    pub fn julian_day(&self) -> f64 {
        J2000 + self.days_since_j2000
    }

    /// Local calendar date and clock time.
    pub fn local(&self) -> DateTime {
        calendar::from_julian_day(self.julian_day() + self.utc_offset_hours / 24.0)
    }

    /// Moves to the given local date and clock time.
    pub fn set_local_date(&mut self, year: i32, day_of_year: u32, hours: f64) {
        let local_jd = calendar::julian_day_from_day_of_year(year, day_of_year) + hours / 24.0;
        self.days_since_j2000 = local_jd - self.utc_offset_hours / 24.0 - J2000;
    }

    /// Moves to the given local clock time on the current local date.
    pub fn set_time_of_day(&mut self, hours: f64) {
        let local = self.local();
        self.set_local_date(local.year, local.day_of_year(), hours.rem_euclid(24.0));
    }

    /// Advances game time by `real_seconds` scaled by the time scale.
    pub fn advance(&mut self, real_seconds: f64) {
        if !self.paused {
            self.advance_game_seconds(real_seconds * self.time_scale);
        }
    }

    /// Moves game time by `game_seconds`, ignoring pause and scale.
    pub fn advance_game_seconds(&mut self, game_seconds: f64) {
        self.days_since_j2000 += game_seconds / SECONDS_PER_DAY;
    }

    /// One game day in real time, in hours.
    pub fn real_day_length_hours(&self) -> f64 {
        24.0 / self.time_scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_date_round_trip() {
        let settings = TimeSettings::default();
        let mut clock = WorldClock::from_settings(&settings);
        assert_eq!(clock.local().day_of_year(), settings.start_day_of_year);
        assert!((clock.local().hours - settings.start_hour).abs() < 1e-6);

        clock.set_time_of_day(23.5);
        clock.advance_game_seconds(3600.0);
        assert_eq!(clock.local().day_of_year(), settings.start_day_of_year + 1);
        assert!((clock.local().hours - 0.5).abs() < 1e-6);
    }

    #[test]
    fn default_place_and_date() {
        // docs/art-direction.md: Polesia, about 51° N, 15 October, 09:00.
        let clock = WorldClock::from_settings(&TimeSettings::default());
        let local = clock.local();
        assert_eq!(clock.latitude_deg, 51.0);
        assert_eq!((local.month, local.day), (10, 15));
        assert_eq!((local.hour(), local.minute()), (9, 0));
    }

    #[test]
    fn default_day_length() {
        let clock = WorldClock::from_settings(&TimeSettings::default());
        assert!((clock.real_day_length_hours() - 8.0).abs() < 1e-9);
    }
}
