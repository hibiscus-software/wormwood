/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sequence of weather regimes: a Markov chain over fixed time slots,
//! counted from a fixed epoch, so the regime at any moment is a pure
//! function of the seed and the date.
//!
//! In each slot the regime either persists (with a chance set by the
//! regime's typical duration) or moves to another, chosen by how often the
//! month's climate brings it (clear and overcast days, fog, precipitation
//! and thunderstorm frequency), how naturally it follows the current one
//! (clear skies cloud over before it rains; fog lifts into low stratus) and
//! the time of day (fog forms at night, storms in the afternoon).

use super::{diurnal::sunrise_hour, noise};
use crate::{
    core::time::calendar::{self, J2000},
    weather::{WeatherPreset, climate::ClimateTable},
};

/// Length of one slot, hours. Each slot blends from the previous regime to
/// its own over its whole length.
pub const SLOT_HOURS: f64 = 2.0;
/// Slot 0 starts at 2000-01-01 00:00 UT.
pub const EPOCH_JULIAN_DAY: f64 = J2000 - 0.5;
/// Random stream of the chain.
const STREAM: u64 = 0x7e91;

const COUNT: usize = WeatherPreset::ALL.len();

/// Mean time a regime lasts once it has set in, hours.
fn mean_duration(regime: WeatherPreset) -> f64 {
    match regime {
        WeatherPreset::Clear => 40.0,
        WeatherPreset::Scattered => 20.0,
        WeatherPreset::Broken => 28.0,
        WeatherPreset::Overcast => 40.0,
        WeatherPreset::LowOvercast => 28.0,
        WeatherPreset::Fog => 8.0,
        WeatherPreset::Rain => 12.0,
        WeatherPreset::Showers => 8.0,
        WeatherPreset::Thunderstorm => 3.0,
    }
}

/// How naturally regime `to` follows `from` (rows from, columns to; order
/// of [`WeatherPreset::ALL`]).
const FOLLOWS: [[f64; COUNT]; COUNT] = [
    // clear scat  brkn  ovc   low   fog   rain  shwr  storm
    [0.0, 1.0, 0.6, 0.2, 0.1, 0.5, 0.05, 0.2, 0.05], // clear
    [0.8, 0.0, 1.0, 0.4, 0.1, 0.2, 0.2, 0.8, 0.4],   // scattered
    [0.4, 0.8, 0.0, 1.0, 0.4, 0.3, 0.5, 0.5, 0.2],   // broken
    [0.1, 0.3, 0.8, 0.0, 0.8, 0.4, 1.0, 0.3, 0.1],   // overcast
    [0.1, 0.2, 0.6, 0.8, 0.0, 0.8, 0.6, 0.1, 0.02],  // low overcast
    [0.6, 0.5, 0.8, 0.5, 0.8, 0.0, 0.1, 0.05, 0.02], // fog
    [0.05, 0.3, 0.6, 1.0, 0.6, 0.3, 0.0, 0.3, 0.1],  // rain
    [0.3, 1.0, 0.8, 0.4, 0.1, 0.1, 0.4, 0.0, 0.5],   // showers
    [0.1, 0.6, 0.6, 0.5, 0.1, 0.05, 0.8, 1.0, 0.0],  // thunderstorm
];

fn index(regime: WeatherPreset) -> usize {
    WeatherPreset::ALL
        .iter()
        .position(|&r| r == regime)
        .expect("regime is listed")
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the chain is: the observer's place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub utc_offset_hours: f64,
}

/// Share of time the month's climate gives each regime, then divided by
/// the regime's duration: the odds of entering it.
fn entry_weights(table: &ClimateTable, julian_day: f64, place: &Place) -> [f64; COUNT] {
    let local = calendar::from_julian_day(julian_day + place.utc_offset_hours / 24.0);
    let day = local.day_of_year() as f32 + (local.hours / 24.0) as f32;
    let c = table.at(day, local.month);
    let (clear, overcast) = (f64::from(c.clear_share), f64::from(c.overcast_share));
    let cloudy = (1.0 - clear - overcast).max(0.0);
    let wet = f64::from(c.precipitation_chance);
    let thunder = f64::from(c.thunder_chance);
    // Share of the wet days that are convective (showers and storms).
    let convective = (thunder / wet.max(0.01) * 1.5).clamp(0.0, 0.85);
    let humid = (f64::from(c.humidity) / 0.8).powi(2);
    let share = [
        clear,
        cloudy * 0.45,
        cloudy * 0.55 + overcast * 0.15,
        overcast * 0.45,
        overcast * 0.25 * humid,
        f64::from(c.fog_chance) * 0.6,
        wet * 0.3 * (1.0 - convective),
        wet * (0.3 * convective + 0.05),
        thunder * 0.4,
    ];
    // Time of day: fog forms in the cool night and at dawn; cumulus,
    // showers and storms grow with the afternoon's heating.
    let solar =
        (local.hours + place.longitude_deg / 15.0 - place.utc_offset_hours).rem_euclid(24.0);
    let sunrise = f64::from(sunrise_hour(place.latitude_deg as f32, day));
    let night = 1.0
        - smoothstep(sunrise + 1.0, sunrise + 3.0, solar) * (1.0 - smoothstep(18.0, 21.0, solar));
    let afternoon = smoothstep(10.0, 13.0, solar) * (1.0 - smoothstep(18.0, 21.0, solar));
    let mut weights = [0.0; COUNT];
    for (i, regime) in WeatherPreset::ALL.into_iter().enumerate() {
        let time_of_day = match regime {
            WeatherPreset::Fog => 0.1 + 1.7 * night,
            WeatherPreset::Scattered => 0.5 + 1.0 * afternoon,
            WeatherPreset::Showers => 0.4 + 1.2 * afternoon,
            WeatherPreset::Thunderstorm => 0.2 + 2.3 * afternoon,
            _ => 1.0,
        };
        weights[i] = share[i] * time_of_day / mean_duration(regime);
    }
    weights
}

/// Chance a regime holds for one more slot; fog burns off by day.
fn persistence(regime: WeatherPreset, julian_day: f64, place: &Place) -> f64 {
    let stay = (1.0 - SLOT_HOURS / mean_duration(regime)).max(0.0);
    if regime != WeatherPreset::Fog {
        return stay;
    }
    let solar = ((julian_day.fract() + 0.5) * 24.0 + place.longitude_deg / 15.0).rem_euclid(24.0);
    let midday = smoothstep(9.0, 11.0, solar) * (1.0 - smoothstep(15.0, 17.0, solar));
    stay * (1.0 - 0.8 * midday)
}

/// The regime chain for one seed and place, extended lazily and cached.
#[derive(Clone, Debug)]
pub struct RegimeChain {
    seed: u64,
    place: Place,
    regimes: Vec<WeatherPreset>,
}

impl RegimeChain {
    pub fn new(seed: u64, place: Place) -> Self {
        Self {
            seed,
            place,
            regimes: Vec::new(),
        }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn place(&self) -> Place {
        self.place
    }

    /// Slot index (may be negative before the epoch) and the fraction of it
    /// elapsed, for a Julian day.
    pub fn slot_of(julian_day: f64) -> (i64, f64) {
        let slots = (julian_day - EPOCH_JULIAN_DAY) * 24.0 / SLOT_HOURS;
        let index = slots.floor();
        (index as i64, slots - index)
    }

    /// Julian day at which a slot starts.
    pub fn slot_start(slot: i64) -> f64 {
        EPOCH_JULIAN_DAY + slot as f64 * SLOT_HOURS / 24.0
    }

    /// The regime of a slot. Slots before the epoch take the first regime.
    pub fn regime(&mut self, slot: i64, table: &ClimateTable) -> WeatherPreset {
        let slot = slot.max(0) as usize;
        while self.regimes.len() <= slot {
            let next = self.step(self.regimes.len(), table);
            self.regimes.push(next);
        }
        self.regimes[slot]
    }

    fn step(&self, slot: usize, table: &ClimateTable) -> WeatherPreset {
        let julian_day = Self::slot_start(slot as i64);
        let weights = entry_weights(table, julian_day, &self.place);
        let Some(&current) = self.regimes.last() else {
            // The first slot: the climate's most common sky.
            let best = (0..COUNT)
                .max_by(|&a, &b| {
                    let share = |i: usize| weights[i] * mean_duration(WeatherPreset::ALL[i]);
                    share(a).total_cmp(&share(b))
                })
                .unwrap_or(2);
            return WeatherPreset::ALL[best];
        };
        let roll = noise::unit(self.seed, STREAM, slot as i64);
        let stay = persistence(current, julian_day, &self.place);
        if roll < stay {
            return current;
        }
        // Rescale the rest of the roll to pick the next regime.
        let pick = (roll - stay) / (1.0 - stay).max(1e-9);
        let from = index(current);
        let odds: Vec<f64> = (0..COUNT)
            .map(|to| weights[to] * FOLLOWS[from][to])
            .collect();
        let total: f64 = odds.iter().sum();
        if total <= 0.0 {
            return current;
        }
        let mut acc = 0.0;
        for (to, odd) in odds.iter().enumerate() {
            acc += odd / total;
            if pick < acc {
                return WeatherPreset::ALL[to];
            }
        }
        WeatherPreset::ALL[COUNT - 1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place {
            latitude_deg: 51.0,
            longitude_deg: 30.1,
            utc_offset_hours: 3.0,
        }
    }

    #[test]
    fn same_seed_same_chain() {
        let table = ClimateTable::builtin();
        let (slot, _) = RegimeChain::slot_of(calendar::julian_day(2026, 10, 15.0));
        let mut a = RegimeChain::new(42, place());
        let mut b = RegimeChain::new(42, place());
        let mut c = RegimeChain::new(43, place());
        let run = |chain: &mut RegimeChain| -> Vec<WeatherPreset> {
            (slot..slot + 200)
                .map(|s| chain.regime(s, &table))
                .collect()
        };
        let (ra, rb, rc) = (run(&mut a), run(&mut b), run(&mut c));
        assert_eq!(ra, rb);
        assert_ne!(ra, rc);
    }

    /// Over years, the regimes roughly follow the climate: more thunder in
    /// July than in October, more fog in November than in July, more clear
    /// sky in August than in December.
    #[test]
    fn follows_the_climate() {
        let table = ClimateTable::builtin();
        let mut chain = RegimeChain::new(7, place());
        let mut counts = [[0usize; COUNT]; 13];
        for year in 2001..2026 {
            let start = RegimeChain::slot_of(calendar::julian_day(year, 1, 1.0)).0;
            let end = RegimeChain::slot_of(calendar::julian_day(year + 1, 1, 1.0)).0;
            for slot in start..end {
                let jd = RegimeChain::slot_start(slot);
                let month = calendar::from_julian_day(jd).month as usize;
                counts[month][index(chain.regime(slot, &table))] += 1;
            }
        }
        let share = |month: usize, regime: WeatherPreset| {
            counts[month][index(regime)] as f64 / counts[month].iter().sum::<usize>() as f64
        };
        assert!(
            share(7, WeatherPreset::Thunderstorm) > 3.0 * share(10, WeatherPreset::Thunderstorm)
        );
        assert!(share(11, WeatherPreset::Fog) > share(7, WeatherPreset::Fog));
        assert!(share(8, WeatherPreset::Clear) > share(12, WeatherPreset::Clear));
        // October is mostly cloudy (art direction: broken to overcast).
        let october_cloudy = share(10, WeatherPreset::Broken)
            + share(10, WeatherPreset::Overcast)
            + share(10, WeatherPreset::LowOvercast)
            + share(10, WeatherPreset::Rain);
        assert!(october_cloudy > 0.5, "{october_cloudy}");
    }
}
