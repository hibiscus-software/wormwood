/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The climate: monthly normals from `assets/data/climate.ron` (a published
//! station record, cited in the file), read for any date, and the season
//! that goes with it.
//!
//! A month's normals describe its middle; between the middles of two
//! months every value is blended smoothly, so the climate never steps at
//! a month boundary. Everything that depends on the time of year reads it
//! from here: nothing is tied to October.

use bevy::prelude::*;
use serde::Deserialize;

use super::WeatherSystems;
use crate::core::time::{TimeSystems, WorldClock};

/// The climate table, built in so the game always has one.
const CLIMATE_RON: &str = include_str!("../../../assets/data/climate.ron");

/// One month of the published table (see the file for definitions).
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct MonthNormals {
    pub temperature_mean: f32,
    pub temperature_max: f32,
    pub temperature_min: f32,
    pub precipitation_mm: f32,
    pub rain_days: f32,
    pub snow_days: f32,
    pub fog_days: f32,
    pub thunder_days: f32,
    pub humidity: f32,
    pub wind_speed: f32,
    pub cloud_total: f32,
    pub clear_days: f32,
    pub cloudy_days: f32,
    pub overcast_days: f32,
    pub snow_cover_days: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct ClimateTable {
    pub station: String,
    pub source: String,
    /// January to December.
    pub months: Vec<MonthNormals>,
}

impl ClimateTable {
    pub fn builtin() -> Self {
        let table: Self = ron::from_str(CLIMATE_RON).expect("assets/data/climate.ron parses");
        assert_eq!(table.months.len(), 12, "climate.ron lists twelve months");
        table
    }
}

/// The climate table.
#[derive(Resource, Clone, Debug)]
pub struct Climate(pub ClimateTable);

/// What the climate expects on one day, in the units the simulation uses.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ClimateNow {
    /// Mean daily, mean daily maximum and minimum temperature, °C.
    pub temperature_mean: f32,
    pub temperature_max: f32,
    pub temperature_min: f32,
    /// Mean cloud cover, 0 to 1.
    pub cloud_cover: f32,
    /// Shares of days that are clear and overcast.
    pub clear_share: f32,
    pub overcast_share: f32,
    /// Chance that a given day has fog, precipitation or a thunderstorm.
    pub fog_chance: f32,
    pub precipitation_chance: f32,
    pub thunder_chance: f32,
    /// Mean precipitation on a day that has some, mm.
    pub wet_day_mm: f32,
    /// Share of precipitation days with snow.
    pub snow_share: f32,
    /// Mean relative humidity, 0 to 1.
    pub humidity: f32,
    /// Mean wind speed at 10 m, m/s.
    pub wind_speed: f32,
    /// Share of days with snow on the ground.
    pub snow_cover_share: f32,
    pub season: Season,
}

/// Meteorological season (whole months: December to February is winter).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Season {
    Winter,
    Spring,
    Summer,
    #[default]
    Autumn,
}

impl Season {
    pub fn of_month(month: u32) -> Self {
        match month {
            12 | 1 | 2 => Self::Winter,
            3..=5 => Self::Spring,
            6..=8 => Self::Summer,
            _ => Self::Autumn,
        }
    }
}

/// Days in each month of a common year.
const MONTH_DAYS: [f32; 12] = [
    31.0, 28.0, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0, 31.0,
];

impl ClimateTable {
    /// The normals for a date: the two nearest month middles blended with a
    /// smoothstep. `day_of_year` is 1-based and may carry a fraction.
    pub fn at(&self, day_of_year: f32, month: u32) -> ClimateNow {
        // Day of the year at the middle of each month.
        let mut middles = [0.0f32; 12];
        let mut start = 1.0;
        for (i, days) in MONTH_DAYS.iter().enumerate() {
            middles[i] = start + days / 2.0;
            start += days;
        }
        let year = 365.0;
        let day = (day_of_year - 1.0).rem_euclid(year) + 1.0;
        // The month whose middle is at or before `day` (December wraps).
        let before = (0..12).rev().find(|&i| middles[i] <= day).unwrap_or(11);
        let after = (before + 1) % 12;
        let span = (middles[after] - middles[before]).rem_euclid(year);
        let t = ((day - middles[before]).rem_euclid(year) / span).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        let (a, b) = (
            self.convert(before, Season::of_month(month)),
            self.convert(after, Season::of_month(month)),
        );
        a.lerp(&b, t)
    }

    fn convert(&self, index: usize, season: Season) -> ClimateNow {
        let m = &self.months[index];
        let days = MONTH_DAYS[index];
        let share = |n: f32| (n / days).clamp(0.0, 1.0);
        // Days with rain and with snow overlap (a day with both counts in
        // each); taken as independent, the share of days with either is:
        let (rain, snow) = (share(m.rain_days), share(m.snow_days));
        let wet = 1.0 - (1.0 - rain) * (1.0 - snow);
        ClimateNow {
            temperature_mean: m.temperature_mean,
            temperature_max: m.temperature_max,
            temperature_min: m.temperature_min,
            cloud_cover: (m.cloud_total / 10.0).clamp(0.0, 1.0),
            clear_share: share(m.clear_days),
            overcast_share: share(m.overcast_days),
            fog_chance: share(m.fog_days),
            precipitation_chance: wet,
            thunder_chance: share(m.thunder_days),
            wet_day_mm: m.precipitation_mm / (wet * days).max(1.0),
            snow_share: if rain + snow > 0.0 {
                snow / (rain + snow)
            } else {
                0.0
            },
            humidity: (m.humidity / 100.0).clamp(0.0, 1.0),
            wind_speed: m.wind_speed,
            snow_cover_share: share(m.snow_cover_days),
            season,
        }
    }
}

impl ClimateNow {
    fn lerp(&self, other: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            temperature_mean: mix(self.temperature_mean, other.temperature_mean),
            temperature_max: mix(self.temperature_max, other.temperature_max),
            temperature_min: mix(self.temperature_min, other.temperature_min),
            cloud_cover: mix(self.cloud_cover, other.cloud_cover),
            clear_share: mix(self.clear_share, other.clear_share),
            overcast_share: mix(self.overcast_share, other.overcast_share),
            fog_chance: mix(self.fog_chance, other.fog_chance),
            precipitation_chance: mix(self.precipitation_chance, other.precipitation_chance),
            thunder_chance: mix(self.thunder_chance, other.thunder_chance),
            wet_day_mm: mix(self.wet_day_mm, other.wet_day_mm),
            snow_share: mix(self.snow_share, other.snow_share),
            humidity: mix(self.humidity, other.humidity),
            wind_speed: mix(self.wind_speed, other.wind_speed),
            snow_cover_share: mix(self.snow_cover_share, other.snow_cover_share),
            season: self.season,
        }
    }
}

/// The climate for the clock's local date (and time of day, so the blend
/// moves on continuously).
pub fn climate_for(table: &ClimateTable, clock: &WorldClock) -> ClimateNow {
    let local = clock.local();
    let day = local.day_of_year() as f32 + (local.hours / 24.0) as f32;
    table.at(day, local.month)
}

pub(super) fn build(app: &mut App) {
    let table = ClimateTable::builtin();
    let clock = app.world().resource::<WorldClock>().clone();
    let now = climate_for(&table, &clock);
    info!(
        "climate: {} ({}), {} {:.1} °C",
        table.station,
        table.source,
        calendar_name(clock.local().month),
        now.temperature_mean
    );
    app.insert_resource(now)
        .insert_resource(Climate(table))
        .add_systems(
            Update,
            follow_clock
                .before(WeatherSystems::Simulate)
                .after(TimeSystems::Advance),
        );
}

fn calendar_name(month: u32) -> &'static str {
    const NAMES: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    NAMES[(month.clamp(1, 12) - 1) as usize]
}

fn follow_clock(climate: Res<Climate>, clock: Res<WorldClock>, mut now: ResMut<ClimateNow>) {
    now.set_if_neq(climate_for(&climate.0, &clock));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::time::calendar;

    /// Day of the year (1-based) of a calendar date in a common year.
    fn day_of_year(month: u32, day: u32) -> u32 {
        calendar::DateTime {
            year: 2026,
            month,
            day,
            hours: 0.0,
        }
        .day_of_year()
    }

    #[test]
    fn table_parses_and_is_plausible() {
        let table = ClimateTable::builtin();
        for m in &table.months {
            assert!(
                m.temperature_min < m.temperature_mean && m.temperature_mean < m.temperature_max
            );
            assert!((0.0..=10.0).contains(&m.cloud_total));
            let days = m.clear_days + m.cloudy_days + m.overcast_days;
            assert!((27.0..=32.0).contains(&days), "{days}");
        }
    }

    #[test]
    fn middle_of_month_matches_the_table() {
        let table = ClimateTable::builtin();
        let october = table.at(day_of_year(10, 16) as f32, 10);
        assert!((october.temperature_mean - 8.6).abs() < 0.05);
        assert_eq!(october.season, Season::Autumn);
        let january = table.at(day_of_year(1, 16) as f32, 1);
        assert!((january.temperature_mean + 3.2).abs() < 0.05);
        assert_eq!(january.season, Season::Winter);
        assert!(january.snow_share > 0.5 && october.snow_share < 0.2);
    }

    /// No steps: a day never moves any value by more than a small amount,
    /// across month boundaries and the turn of the year.
    #[test]
    fn continuous_through_the_year() {
        let table = ClimateTable::builtin();
        let mut previous = table.at(1.0, 1);
        for step in 1..=(365 * 4) {
            let day = 1.0 + step as f32 / 4.0;
            let now = table.at(day, 1);
            assert!(
                (now.temperature_mean - previous.temperature_mean).abs() < 0.2,
                "day {day}"
            );
            assert!((now.cloud_cover - previous.cloud_cover).abs() < 0.01);
            previous = now;
        }
    }
}
