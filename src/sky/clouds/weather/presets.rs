/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The five weather presets and how they blend.
//!
//! Values follow `docs/art-direction.md`: low stratus and stratocumulus are
//! the normal state, fair-weather cumulus the exception. Cover is the sky
//! fraction an observer would report (oktas / 8). Extinction comes from
//! liquid water content and droplet size, σ = 3 LWC / (2 ρ r): about
//! 0.035 /m for stratus, 0.045 /m for stratocumulus, 0.05 /m for small
//! cumulus (10 µm droplets).

use std::fmt;

/// A weather preset, selected with the keys `1` to `5`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeatherPreset {
    Clear,
    Scattered,
    Broken,
    Overcast,
    LowOvercast,
}

impl WeatherPreset {
    pub const ALL: [Self; 5] = [
        Self::Clear,
        Self::Scattered,
        Self::Broken,
        Self::Overcast,
        Self::LowOvercast,
    ];

    /// Parses a preset name as written in capture variables.
    pub fn from_name(name: &str) -> Option<Self> {
        match name
            .trim()
            .to_ascii_lowercase()
            .replace(['-', '_', ' '], "")
            .as_str()
        {
            "clear" => Some(Self::Clear),
            "scattered" => Some(Self::Scattered),
            "broken" => Some(Self::Broken),
            "overcast" => Some(Self::Overcast),
            "lowovercast" => Some(Self::LowOvercast),
            _ => None,
        }
    }

    pub fn weather(self) -> Weather {
        match self {
            // One okta of small fair-weather cumulus; cleaner air.
            Self::Clear => Weather {
                cover: 0.06,
                kind: 0.9,
                base: 1_400.0,
                top: 2_300.0,
                extinction: 0.05,
                fill: 0.0,
                mist: 1.0,
                haze: 0.7,
                haze_height: 1.0,
                standing_mist: 0.0,
            },
            // Three oktas of cumulus and stratocumulus.
            Self::Scattered => Weather {
                cover: 0.38,
                kind: 0.75,
                base: 1_100.0,
                top: 2_200.0,
                extinction: 0.05,
                fill: 0.0,
                mist: 0.85,
                haze: 0.85,
                haze_height: 1.0,
                standing_mist: 0.0,
            },
            // Six oktas of stratocumulus with breaks: the default sky.
            Self::Broken => Weather {
                cover: 0.75,
                kind: 0.45,
                base: 800.0,
                top: 1_600.0,
                extinction: 0.045,
                fill: 0.1,
                mist: 0.6,
                haze: 1.0,
                haze_height: 1.0,
                standing_mist: 0.0,
            },
            // A closed stratocumulus deck with visible cells; no radiation
            // mist under it (clouds stop the night-time cooling).
            Self::Overcast => Weather {
                cover: 0.98,
                kind: 0.25,
                base: 600.0,
                top: 1_400.0,
                extinction: 0.04,
                fill: 0.55,
                mist: 0.3,
                haze: 1.6,
                haze_height: 1.5,
                standing_mist: 0.0,
            },
            // Low stratus with a standing mist under it.
            Self::LowOvercast => Weather {
                cover: 1.0,
                kind: 0.0,
                base: 180.0,
                top: 650.0,
                extinction: 0.035,
                fill: 0.8,
                mist: 0.15,
                haze: 3.0,
                haze_height: 2.5,
                // About 2.5 km visibility in the mist.
                standing_mist: 1.2e-3,
            },
        }
    }
}

impl fmt::Display for WeatherPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Clear => "clear",
            Self::Scattered => "scattered",
            Self::Broken => "broken",
            Self::Overcast => "overcast",
            Self::LowOvercast => "low overcast",
        })
    }
}

/// The state of the sky's weather: one preset or a blend of two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    /// Fraction of the sky covered, 0 to 1.
    pub cover: f32,
    /// Cloud type: 0 stratus, 0.5 stratocumulus, 1 cumulus.
    pub kind: f32,
    /// Cloud layer base and top above the ground, metres.
    pub base: f32,
    pub top: f32,
    /// Peak extinction inside the cloud, 1/m.
    pub extinction: f32,
    /// 0 lets the coverage field open holes; 1 closes the deck completely
    /// (its structure stays as density variation).
    pub fill: f32,
    /// Factor on the time-of-day radiation mist.
    pub mist: f32,
    /// Factors on the settings' haze extinction and scale height.
    pub haze: f32,
    pub haze_height: f32,
    /// Extinction of a mist that stays at any time of day, 1/m.
    pub standing_mist: f32,
}

impl Weather {
    /// Blends towards `other` by `t` (0 is `self`). Extinctions blend in log
    /// space, so a thin and a thick state meet in the middle the way they
    /// look, not the way their numbers add.
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let log_mix = |a: f32, b: f32| {
            if a <= 0.0 || b <= 0.0 {
                mix(a, b)
            } else {
                a * (b / a).powf(t)
            }
        };
        Self {
            cover: mix(self.cover, other.cover),
            kind: mix(self.kind, other.kind),
            base: mix(self.base, other.base),
            top: mix(self.top, other.top),
            extinction: log_mix(self.extinction, other.extinction),
            fill: mix(self.fill, other.fill),
            mist: mix(self.mist, other.mist),
            haze: log_mix(self.haze, other.haze),
            haze_height: mix(self.haze_height, other.haze_height),
            standing_mist: mix(self.standing_mist, other.standing_mist),
        }
    }

    /// Height of the middle of the layer, metres.
    pub fn mid_height(&self) -> f32 {
        0.5 * (self.base + self.top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_blend_ends() {
        for preset in WeatherPreset::ALL {
            assert_eq!(WeatherPreset::from_name(&preset.to_string()), Some(preset));
            let a = preset.weather();
            let b = WeatherPreset::Overcast.weather();
            assert_eq!(a.lerp(&b, 0.0), a);
            let end = a.lerp(&b, 1.0);
            assert!((end.extinction - b.extinction).abs() < 1e-6);
            assert!((end.cover - b.cover).abs() < 1e-6);
        }
        assert_eq!(
            WeatherPreset::from_name("Low-Overcast"),
            Some(WeatherPreset::LowOvercast)
        );
    }

    #[test]
    fn layers_are_ordered() {
        for preset in WeatherPreset::ALL {
            let w = preset.weather();
            assert!(w.base > 50.0 && w.top > w.base + 200.0, "{preset}");
            assert!((0.0..=1.0).contains(&w.cover), "{preset}");
        }
    }
}
