/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What rain of a given intensity is made of.
//!
//! Intensity is the rain rate R in mm/h. The drops follow the
//! Marshall–Palmer distribution (1948): `N(D) = N0 exp(−Λ D)` drops per m³
//! per mm of diameter, with `N0 = 8000` and `Λ = 4.1 R^−0.21` per mm. From
//! it:
//!
//! - the median-volume diameter `D0 = 3.67 / Λ` (half the water falls in
//!   larger drops), the size the streaks are drawn at;
//! - the terminal fall speed of that drop, `9.65 − 10.3 exp(−0.6 D)` m/s
//!   (Atlas, Srivastava and Sekhon, 1973);
//! - the number of drops per m³ large enough to be seen as streaks
//!   (over [`VISIBLE_DIAMETER`]), `N0 / Λ × exp(−Λ D)`;
//! - the streak length: the fall during the eye's integration time.
//!
//! Marshall–Palmer overstates the drop size of drizzle, whose drops stay
//! under half a millimetre, so below 1 mm/h the diameter is pulled towards
//! [`DRIZZLE_DIAMETER`].
//!
//! Everything is a continuous, rising function of the rate; the named
//! classes only label it.

use std::fmt;

/// Marshall–Palmer intercept, drops per m³ per mm.
const N0: f32 = 8_000.0;
/// Drops smaller than this (mm) are mist to the eye, not streaks.
pub const VISIBLE_DIAMETER: f32 = 0.5;
/// Typical drizzle drop, mm.
const DRIZZLE_DIAMETER: f32 = 0.35;
/// How long the eye holds a falling drop as a streak, seconds (the
/// persistence of a bright moving point, longer than a video frame).
pub const STREAK_SECONDS: f32 = 1.0 / 15.0;
/// The rate at which the particle budget is fully used, mm/h (the start of
/// "violent").
pub const FULL_DENSITY_RATE: f32 = 50.0;
/// Rates below this are dry air.
pub const TRACE_RATE: f32 = 0.02;

/// The named classes of rain rate (WMO-style bands).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RainClass {
    None,
    Drizzle,
    Light,
    Moderate,
    Heavy,
    Violent,
}

impl RainClass {
    /// The class of a rain rate, mm/h.
    pub fn of(rate: f32) -> Self {
        match rate {
            r if r < TRACE_RATE => Self::None,
            r if r < 1.0 => Self::Drizzle,
            r if r < 2.5 => Self::Light,
            r if r < 10.0 => Self::Moderate,
            r if r <= 50.0 => Self::Heavy,
            _ => Self::Violent,
        }
    }
}

impl fmt::Display for RainClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "none",
            Self::Drizzle => "drizzle",
            Self::Light => "light",
            Self::Moderate => "moderate",
            Self::Heavy => "heavy",
            Self::Violent => "violent",
        })
    }
}

/// Rain at one intensity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RainModel {
    /// Rain rate, mm/h.
    pub rate: f32,
    /// Median-volume drop diameter, mm.
    pub drop_diameter: f32,
    /// Terminal fall speed of that drop, m/s.
    pub fall_speed: f32,
    /// Drops per m³ large enough to see.
    pub density: f32,
    /// Length of a drop's streak in still air, metres.
    pub streak_length: f32,
    /// Extinction of light by the drops, 1/m: what the rain takes from the
    /// view at a distance.
    pub extinction: f32,
}

impl Default for RainModel {
    fn default() -> Self {
        Self::for_rate(0.0)
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Marshall–Palmer slope, 1/mm.
fn slope(rate: f32) -> f32 {
    4.1 * rate.max(TRACE_RATE).powf(-0.21)
}

/// Terminal fall speed (m/s) of a drop of a diameter in mm.
pub fn fall_speed(diameter: f32) -> f32 {
    (9.65 - 10.3 * (-0.6 * diameter).exp()).max(0.0)
}

impl RainModel {
    pub fn for_rate(rate: f32) -> Self {
        let rate = rate.max(0.0);
        let lambda = slope(rate);
        let palmer = 3.67 / lambda;
        let drop_diameter =
            DRIZZLE_DIAMETER + (palmer - DRIZZLE_DIAMETER) * smoothstep(0.1, 1.5, rate);
        let speed = fall_speed(drop_diameter);
        // Fades in from nothing, so the first drops do not pop.
        let present = smoothstep(0.0, 4.0 * TRACE_RATE, rate);
        Self {
            rate,
            drop_diameter,
            fall_speed: speed,
            density: present * N0 / lambda * (-lambda * VISIBLE_DIAMETER).exp(),
            streak_length: speed * STREAK_SECONDS,
            // Drops are far larger than the wavelength, so each removes
            // twice its cross-section: 2 ∫ N(D) π D²/4 dD = π N0 / Λ³,
            // in mm²/m³. That is 0.37 R^0.63 per km: 8 km of visibility
            // in 1 mm/h, 2 km in 10, under 1 km in a downpour.
            extinction: present * std::f32::consts::PI * N0 / lambda.powi(3) * 1.0e-6,
        }
    }

    pub fn class(&self) -> RainClass {
        RainClass::of(self.rate)
    }

    /// The share of the streak budget this rain uses, 0 to 1: the visible
    /// density against that of a [`FULL_DENSITY_RATE`] downpour.
    pub fn density_fraction(&self) -> f32 {
        (self.density / Self::for_rate(FULL_DENSITY_RATE).density).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_follow_the_bands() {
        assert_eq!(RainClass::of(0.0), RainClass::None);
        assert_eq!(RainClass::of(0.4), RainClass::Drizzle);
        assert_eq!(RainClass::of(1.0), RainClass::Light);
        assert_eq!(RainClass::of(2.5), RainClass::Moderate);
        assert_eq!(RainClass::of(10.0), RainClass::Heavy);
        assert_eq!(RainClass::of(50.0), RainClass::Heavy);
        assert_eq!(RainClass::of(51.0), RainClass::Violent);
        assert_eq!(RainModel::for_rate(5.0).class().to_string(), "moderate");
    }

    #[test]
    fn plausible_drops() {
        // Drizzle: small slow drops. Moderate rain: about 1.3 mm at 5 m/s.
        // A downpour: over 2 mm at 6 to 7 m/s.
        let drizzle = RainModel::for_rate(0.3);
        assert!(drizzle.drop_diameter < 0.6 && drizzle.fall_speed < 2.5);
        let moderate = RainModel::for_rate(5.0);
        assert!((moderate.drop_diameter - 1.26).abs() < 0.05, "{moderate:?}");
        assert!((moderate.fall_speed - 4.8).abs() < 0.2, "{moderate:?}");
        let downpour = RainModel::for_rate(60.0);
        assert!(downpour.drop_diameter > 2.0 && downpour.drop_diameter < 2.5);
        assert!(downpour.fall_speed > 6.0 && downpour.fall_speed < 7.5);
        assert!(downpour.streak_length > 2.0 * drizzle.streak_length);
        assert_eq!(RainModel::for_rate(0.0).density, 0.0);
        assert_eq!(RainModel::for_rate(0.0).extinction, 0.0);
        // Visibility (3 / extinction): 8 km in light rain, 2 km in heavy.
        let visibility = |rate: f32| 2.996 / RainModel::for_rate(rate).extinction;
        assert!(
            (visibility(1.0) - 8_200.0).abs() < 300.0,
            "{}",
            visibility(1.0)
        );
        assert!(
            (visibility(10.0) - 1_900.0).abs() < 150.0,
            "{}",
            visibility(10.0)
        );
        assert!(visibility(60.0) < 800.0);
        assert_eq!(RainModel::for_rate(80.0).density_fraction(), 1.0);
    }

    /// Size, speed, density and streak length all rise with the rate and
    /// never jump.
    #[test]
    fn rising_and_continuous() {
        let mut previous = RainModel::for_rate(0.0);
        for step in 1..=4000 {
            let rate = step as f32 * 0.025;
            let now = RainModel::for_rate(rate);
            assert!(now.drop_diameter >= previous.drop_diameter, "{rate}");
            assert!(now.fall_speed >= previous.fall_speed, "{rate}");
            assert!(now.density >= previous.density, "{rate}");
            assert!(now.streak_length >= previous.streak_length, "{rate}");
            assert!(now.extinction >= previous.extinction, "{rate}");
            assert!(now.drop_diameter - previous.drop_diameter < 0.02, "{rate}");
            assert!(now.fall_speed - previous.fall_speed < 0.1, "{rate}");
            assert!(
                now.density_fraction() - previous.density_fraction() < 0.02,
                "{rate}"
            );
            previous = now;
        }
    }
}
