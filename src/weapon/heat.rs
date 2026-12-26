/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How hot a weapon is (handoff W6). Three bodies: the barrel, the
//! handguard round it, and what is on the muzzle (a suppressor, or else
//! a muzzle device). A shot puts heat into the barrel and the muzzle's
//! body; the handguard is warmed by the barrel and lags it; all three
//! cool toward the air, faster in wind and rain and with the bolt open.
//!
//! No ECS here. A shot is a jump and the cooling between shots is
//! worked out in closed form, so nothing depends on how long a step is.
//! What heat does is read off the barrel's temperature by the thresholds
//! of the data (`assets/data/weapon_wear.ron`): [`HeatTuning::group`],
//! [`HeatTuning::wear`], [`HeatTuning::cook_chance`],
//! [`HeatTuning::glow`], [`HeatTuning::smoke`], [`HeatTuning::ruined`].

use serde::Deserialize;

/// A temperature in degrees C and what there is at it.
pub type Point = (f32, f32);

/// What a line from `from` to `to` has at `x`: nothing below `from`,
/// and no more than `to` has above it.
pub fn ramp(from: Point, to: Point, x: f32) -> Option<f32> {
    if x < from.0 {
        return None;
    }
    let share = ((x - from.0) / (to.0 - from.0).max(1e-6)).clamp(0.0, 1.0);
    Some(from.1 + (to.1 - from.1) * share)
}

/// The heat part of `weapon_wear.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatTuning {
    /// Joules that warm a kilogram of steel by a degree.
    pub specific_heat: f32,
    /// What a shot leaves in the barrel, joules; a load may say its own.
    pub shot_heat_j: f32,
    /// What a shot leaves in a suppressor, and in a muzzle device with
    /// no suppressor over it.
    pub suppressor_heat_j: f32,
    pub device_heat_j: f32,
    /// Seconds in which the barrel's difference from still air halves,
    /// and the muzzle body's.
    pub barrel_half_s: f32,
    pub device_half_s: f32,
    /// The share of the barrel's difference from the air the handguard
    /// comes to, and the seconds it lags by.
    pub handguard_share: f32,
    pub handguard_lag_s: f32,
    /// How much faster it all cools for each metre a second of wind and
    /// each millimetre an hour of rain (up to `rain_most` in all), and
    /// with the bolt locked back.
    pub wind_per_ms: f32,
    pub rain_per_mm_h: f32,
    pub rain_most: f32,
    pub bolt_open: f32,
    /// Smoke rises off a body from the first, and is at its thickest at
    /// the second.
    pub smoke_c: (f32, f32),
    /// What the group is multiplied by: from, to.
    pub group: (Point, Point),
    /// What the wear of a shot is multiplied by.
    pub wear: (Point, Point),
    /// A chambered round in a closed bolt may fire by itself.
    pub cook_off: bool,
    /// The chance of it in a second.
    pub cook_per_s: (Point, Point),
    /// A body begins to glow at the first and glows fully at the second.
    pub glow_c: (f32, f32),
    /// The barrel is ruined.
    pub ruin_c: f32,
}

impl HeatTuning {
    /// What a barrel this hot multiplies the group by.
    pub fn group(&self, barrel: f32) -> f32 {
        ramp(self.group.0, self.group.1, barrel).unwrap_or(1.0)
    }

    /// What a barrel this hot multiplies the wear of a shot by.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the wear of a shot comes with the next step")
    )]
    pub fn wear(&self, barrel: f32) -> f32 {
        ramp(self.wear.0, self.wear.1, barrel).unwrap_or(1.0)
    }

    /// The chance that a round chambered in a barrel this hot fires by
    /// itself within `seconds`.
    pub fn cook_chance(&self, barrel: f32, seconds: f32) -> f32 {
        if !self.cook_off {
            return 0.0;
        }
        let a_second = ramp(self.cook_per_s.0, self.cook_per_s.1, barrel)
            .unwrap_or(0.0)
            .clamp(0.0, 0.999_999);
        // The same over a second whatever it is cut into.
        1.0 - (1.0 - a_second).powf(seconds.max(0.0))
    }

    /// How much a body this hot glows, 0 to 1.
    pub fn glow(&self, body: f32) -> f32 {
        ramp((self.glow_c.0, 0.0), (self.glow_c.1, 1.0), body).unwrap_or(0.0)
    }

    /// How much smoke rises off a body this hot, 0 to 1.
    pub fn smoke(&self, body: f32) -> f32 {
        ramp((self.smoke_c.0, 0.0), (self.smoke_c.1, 1.0), body).unwrap_or(0.0)
    }

    pub fn ruined(&self, barrel: f32) -> bool {
        barrel >= self.ruin_c
    }

    /// Whether the figures can be worked with at all.
    pub fn sound(&self) -> bool {
        self.specific_heat > 0.0
            && self.barrel_half_s > 0.0
            && self.device_half_s > 0.0
            && self.handguard_lag_s > 0.0
            && (0.0..=1.0).contains(&self.handguard_share)
    }
}

/// The air a weapon is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    /// Degrees C.
    pub temperature: f32,
    pub wind_ms: f32,
    pub rain_mm_h: f32,
}

impl Air {
    /// Still, dry air.
    pub fn still(temperature: f32) -> Self {
        Self {
            temperature,
            wind_ms: 0.0,
            rain_mm_h: 0.0,
        }
    }
}

impl Default for Air {
    /// A mid-October day in Polesia.
    fn default() -> Self {
        Self::still(9.0)
    }
}

/// What is on a muzzle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Device {
    pub kg: f32,
    pub suppressor: bool,
}

/// What of a weapon takes heat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Masses {
    pub barrel_kg: f32,
    pub device: Option<Device>,
}

/// The temperatures of one weapon, degrees C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heat {
    pub barrel: f32,
    pub handguard: f32,
    /// The suppressor, or the muzzle device; nothing on a bare muzzle.
    pub device: Option<f32>,
}

impl Heat {
    /// A weapon that has lain in this air.
    pub fn at(air: f32) -> Self {
        Self {
            barrel: air,
            handguard: air,
            device: None,
        }
    }

    /// What is on the muzzle now: something newly fitted is as warm as
    /// the air, and what was taken off takes its heat with it.
    pub fn fit(&mut self, device: bool, air: f32) {
        self.device = match (device, self.device) {
            (true, None) => Some(air),
            (true, kept) => kept,
            (false, _) => None,
        };
    }

    /// A shot that leaves `heat_j` in the barrel.
    pub fn shot(&mut self, tuning: &HeatTuning, heat_j: f32, masses: &Masses, air: f32) {
        self.barrel += heat_j / (masses.barrel_kg.max(0.05) * tuning.specific_heat);
        self.fit(masses.device.is_some(), air);
        if let (Some(device), Some(now)) = (masses.device, self.device.as_mut()) {
            let joules = if device.suppressor {
                tuning.suppressor_heat_j
            } else {
                tuning.device_heat_j
            };
            *now += joules / (device.kg.max(0.02) * tuning.specific_heat);
        }
    }

    /// `seconds` in this air with no shot: exact, however they are cut.
    pub fn cool(&mut self, tuning: &HeatTuning, air: &Air, bolt_open: bool, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        let faster = (1.0
            + tuning.wind_per_ms * air.wind_ms.max(0.0)
            + (tuning.rain_per_mm_h * air.rain_mm_h.max(0.0)).min(tuning.rain_most))
            * if bolt_open { tuning.bolt_open } else { 1.0 };
        let to = air.temperature;
        let halves = |half_s: f32| std::f32::consts::LN_2 / half_s * faster;
        // The barrel falls toward the air; the handguard follows a share
        // of the barrel's difference with its own lag. Both at once:
        // h' = m (to + share * B e^(-k t) - h).
        let k = halves(tuning.barrel_half_s);
        let mut m = 1.0 / tuning.handguard_lag_s;
        if (m - k).abs() < 1e-6 * m {
            m *= 1.0 + 1e-4;
        }
        let over = self.barrel - to;
        let forced = tuning.handguard_share * over * m / (m - k);
        // Each is moved by what it loses, not set to what is left: a
        // short step loses very little, and a long row of them must
        // lose as much as one long step does.
        let falls = (-k * seconds).exp_m1();
        self.handguard += (self.handguard - to - forced) * (-m * seconds).exp_m1() + forced * falls;
        self.barrel += over * falls;
        if let Some(device) = self.device.as_mut() {
            *device += (*device - to) * (-halves(tuning.device_half_s) * seconds).exp_m1();
        }
    }

    /// The hottest of it.
    pub fn most(&self) -> f32 {
        self.barrel
            .max(self.handguard)
            .max(self.device.unwrap_or(f32::MIN))
    }

    /// Nothing of it is warmer than the air by more than `by`.
    pub fn cold(&self, air: f32, by: f32) -> bool {
        self.most() - air < by
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::weapon::wear::WearTuning;

    const RATE: f32 = 700.0;
    const AIR: f32 = 9.0;

    fn tuning() -> HeatTuning {
        WearTuning::from_repository().heat
    }

    /// The default build's barrel, bare and under its suppressor.
    pub fn masses(suppressed: bool) -> Masses {
        Masses {
            barrel_kg: 0.75,
            device: Some(if suppressed {
                Device {
                    kg: 0.39,
                    suppressor: true,
                }
            } else {
                Device {
                    kg: 0.10,
                    suppressor: false,
                }
            }),
        }
    }

    /// `shots` at 700 a minute, stepped `hertz` times a second, with
    /// `after` seconds of cooling behind them.
    fn string(
        tuning: &HeatTuning,
        masses: &Masses,
        shots: u32,
        hertz: f32,
        heat_j: f32,
        after: f32,
    ) -> Heat {
        let air = Air::still(AIR);
        let mut heat = Heat::at(AIR);
        let step = 1.0 / hertz;
        let every = 60.0 / RATE;
        let (mut fired, mut time) = (0, 0.0_f32);
        let until = (shots - 1) as f32 * every + after;
        while time < until + step {
            while fired < shots && fired as f32 * every <= time {
                heat.shot(tuning, heat_j, masses, AIR);
                fired += 1;
            }
            heat.cool(tuning, &air, false, step);
            time += step;
        }
        assert_eq!(fired, shots);
        heat
    }

    /// One shot warms the 0.75 kg barrel by about five degrees, and
    /// M193 by a little less; a suppressor takes its own.
    #[test]
    fn one_shot_is_about_five_degrees() {
        let tuning = tuning();
        let mut heat = Heat::at(AIR);
        heat.shot(&tuning, tuning.shot_heat_j, &masses(true), AIR);
        let rise = heat.barrel - AIR;
        println!(
            "one shot: the barrel {rise:.2} degrees, the suppressor {:.2}",
            { heat.device.unwrap() - AIR }
        );
        assert!((rise - 5.17).abs() < 0.01, "{rise}");
        assert!((heat.device.unwrap() - AIR - 4.71).abs() < 0.01);
        assert_eq!(heat.handguard, AIR, "the handguard has not heard of it yet");
        let mut light = Heat::at(AIR);
        light.shot(&tuning, 1750.0, &masses(false), AIR);
        assert!((light.barrel - AIR - 4.76).abs() < 0.01);
        // A bare muzzle has no third body.
        let bare = Masses {
            barrel_kg: 0.75,
            device: None,
        };
        let mut heat = Heat::at(AIR);
        heat.shot(&tuning, tuning.shot_heat_j, &bare, AIR);
        assert_eq!(heat.device, None);
    }

    /// A magazine and four magazines at 700 a minute, in the handoff's
    /// bands, and the same at any step.
    #[test]
    fn strings_of_fire_are_in_their_bands_at_any_step() {
        let tuning = tuning();
        let masses = masses(true);
        let mut at = Vec::new();
        for hertz in [30.0_f32, 64.0, 144.0, 1000.0] {
            let thirty = string(&tuning, &masses, 30, hertz, tuning.shot_heat_j, 0.0);
            let many = string(&tuning, &masses, 120, hertz, tuning.shot_heat_j, 0.0);
            at.push((thirty, many));
        }
        let (thirty, many) = at[1];
        println!(
            "from {AIR} degrees, at 700 a minute: 30 shots, the barrel {:.0}, the handguard {:.0}, \
             the suppressor {:.0}; 120 shots, the barrel {:.0}, the handguard {:.0}, the suppressor {:.0}",
            thirty.barrel,
            thirty.handguard,
            thirty.device.unwrap(),
            many.barrel,
            many.handguard,
            many.device.unwrap(),
        );
        assert!(
            (155.0..=170.0).contains(&thirty.barrel),
            "{}",
            thirty.barrel
        );
        assert!((600.0..=635.0).contains(&many.barrel), "{}", many.barrel);
        // Four magazines in a row and the barrel glows; it is not yet
        // ruined, and a fifth ruins it.
        assert!(tuning.glow(many.barrel) > 0.0 && !tuning.ruined(many.barrel));
        let fifth = string(&tuning, &masses, 150, 64.0, tuning.shot_heat_j, 0.0);
        assert!(tuning.ruined(fifth.barrel));
        // The handguard is behind the barrel and well under it.
        assert!(many.handguard > AIR + 5.0 && many.handguard < many.barrel * 0.5);
        for (other_thirty, other_many) in &at {
            for (a, b) in [(thirty, *other_thirty), (many, *other_many)] {
                assert!((a.barrel - b.barrel).abs() < 0.1, "{a:?} {b:?}");
                assert!((a.handguard - b.handguard).abs() < 0.1, "{a:?} {b:?}");
                assert!((a.device.unwrap() - b.device.unwrap()).abs() < 0.1);
            }
        }
    }

    /// The barrel's difference from still air halves every seven
    /// minutes however the time is cut; wind, rain and an open bolt
    /// each make it faster; the handguard rises behind a hot barrel and
    /// then falls with it.
    #[test]
    fn the_cooling_curve() {
        let tuning = tuning();
        assert_eq!(tuning.barrel_half_s, 420.0);
        let hot = Heat {
            barrel: AIR + 400.0,
            handguard: AIR,
            device: Some(AIR + 300.0),
        };
        let still = Air::still(AIR);
        let after = |air: &Air, open: bool, seconds: f32, steps: u32| {
            let mut heat = hot;
            for _ in 0..steps {
                heat.cool(&tuning, air, open, seconds / steps as f32);
            }
            heat
        };
        let once = after(&still, false, 420.0, 1);
        assert!((once.barrel - AIR - 200.0).abs() < 0.01, "{}", once.barrel);
        assert!((after(&still, false, 840.0, 1).barrel - AIR - 100.0).abs() < 0.01);
        for steps in [7, 420 * 30, 420 * 144] {
            let cut = after(&still, false, 420.0, steps);
            assert!((cut.barrel - once.barrel).abs() < 0.05, "{steps}");
            assert!((cut.handguard - once.handguard).abs() < 0.05, "{steps}");
            assert!((cut.device.unwrap() - once.device.unwrap()).abs() < 0.05);
        }
        // The handguard: up behind the barrel, never past its share.
        let soon = after(&still, false, 60.0, 1);
        let later = after(&still, false, 240.0, 1);
        assert!(soon.handguard > AIR + 30.0 && later.handguard > soon.handguard);
        assert!(later.handguard - AIR < tuning.handguard_share * 400.0);
        assert!(after(&still, false, 3600.0, 1).handguard < later.handguard);
        // Wind, rain, an open bolt.
        let windy = Air {
            wind_ms: 8.0,
            ..still
        };
        let wet = Air {
            rain_mm_h: 4.0,
            ..still
        };
        let base = once.barrel;
        assert!(after(&windy, false, 420.0, 1).barrel < base - 20.0);
        assert!(after(&wet, false, 420.0, 1).barrel < base - 10.0);
        assert!(after(&still, true, 420.0, 1).barrel < base - 10.0);
        // A long time: all of it is the air's again.
        let cold = after(&still, false, 4.0 * 3600.0, 1);
        assert!(cold.cold(AIR, 0.5) && !once.cold(AIR, 0.5));
    }

    /// What heat does, at the handoff's temperatures.
    #[test]
    fn the_thresholds() {
        let tuning = tuning();
        assert_eq!(tuning.smoke(199.0), 0.0);
        assert!(tuning.smoke(260.0) > 0.0 && tuning.smoke(460.0) == 1.0);
        assert_eq!(
            (
                tuning.group(199.0),
                tuning.group(200.0),
                tuning.group(450.0)
            ),
            (1.0, 1.0, 1.6)
        );
        assert!((tuning.group(325.0) - 1.3).abs() < 1e-5);
        assert_eq!(tuning.group(900.0), 1.6);
        assert_eq!(
            (
                tuning.wear(299.0),
                tuning.wear(300.0),
                tuning.wear(400.0),
                tuning.wear(500.0),
                tuning.wear(650.0)
            ),
            (1.0, 2.0, 3.0, 4.0, 4.0)
        );
        assert!(tuning.cook_off, "cook-off is on until Cody turns it off");
        assert_eq!(tuning.cook_chance(349.0, 1.0), 0.0);
        let low = tuning.cook_chance(350.0, 1.0);
        let high = tuning.cook_chance(500.0, 1.0);
        assert!(low > 0.0 && high > low && high < 1.0);
        // The same over a second in one step and in sixty-four.
        let cut = 1.0 - (1.0 - tuning.cook_chance(420.0, 1.0 / 64.0)).powi(64);
        assert!((cut - tuning.cook_chance(420.0, 1.0)).abs() < 1e-4);
        let off = HeatTuning {
            cook_off: false,
            ..tuning
        };
        assert_eq!(off.cook_chance(600.0, 1.0), 0.0);
        assert_eq!((tuning.glow(549.0), tuning.glow(700.0)), (0.0, 1.0));
        assert!(tuning.glow(600.0) > 0.0 && tuning.glow(600.0) < 1.0);
        assert!(!tuning.ruined(699.0) && tuning.ruined(700.0));
    }
}
