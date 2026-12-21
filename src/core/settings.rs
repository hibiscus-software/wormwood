/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! User settings, loaded once at startup from `assets/settings.ron`.

use std::{fs, path::PathBuf};

use bevy::{asset::io::file::FileAssetReader, prelude::*};
use serde::{Deserialize, Serialize};

use super::quality::GraphicsQuality;

/// Settings file, relative to the asset root.
const SETTINGS_FILE: &str = "settings.ron";

/// User-facing settings. Every field is optional in the file.
#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub quality: GraphicsQuality,
    /// Radians of view rotation per pixel of mouse motion.
    pub mouse_sensitivity: f32,
    /// Vertical field of view in degrees.
    pub fov_degrees: f32,
    pub vsync: bool,
    pub time: TimeSettings,
    pub sky: SkySettings,
    pub fog: FogSettings,
    pub grading: GradingSettings,
    pub wind: WindSettings,
}

/// 15 October in a common year (2026).
const DAY_OF_YEAR_15_OCTOBER: u32 = 288;

/// Where and when the world is, and how fast time runs.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeSettings {
    /// Real hours per game day.
    pub day_length_hours: f64,
    /// Observer latitude in degrees, north positive.
    pub latitude_deg: f64,
    /// Observer longitude in degrees, east positive.
    pub longitude_deg: f64,
    /// Local clock offset from UT, in hours.
    pub utc_offset_hours: f64,
    pub start_year: i32,
    /// 1-based day of the year.
    pub start_day_of_year: u32,
    /// Local clock time at start, in hours.
    pub start_hour: f64,
}

impl Default for TimeSettings {
    fn default() -> Self {
        // Polesia lowlands, northern Ukraine (docs/art-direction.md), on
        // 15 October, still on summer time (UTC+3 until late October).
        Self {
            day_length_hours: 8.0,
            latitude_deg: 51.0,
            longitude_deg: 30.1,
            utc_offset_hours: 3.0,
            start_year: 2026,
            start_day_of_year: DAY_OF_YEAR_15_OCTOBER,
            start_hour: 9.0,
        }
    }
}

/// Artistic controls for the sky. Physical defaults are 1.0.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SkySettings {
    /// Multiplier on the moon's direct light.
    pub moonlight_multiplier: f32,
    /// Multiplier on star brightness.
    pub star_brightness: f32,
    /// Drawn size of the sun disc relative to its true 0.53°. The real disc
    /// is only a few pixels at game field-of-view, while the eye sees it
    /// larger through glare. Total light is unchanged (the disc dims as it
    /// grows); lighting and shadow softness always use the true size.
    pub sun_disc_scale: f32,
    /// Drawn size of the moon disc relative to its true 0.5°. Surface
    /// brightness is kept, so the moon shows more detail as it grows.
    pub moon_disc_scale: f32,
}

impl Default for SkySettings {
    fn default() -> Self {
        Self {
            moonlight_multiplier: 1.0,
            star_brightness: 1.0,
            sun_disc_scale: 3.0,
            moon_disc_scale: 3.0,
        }
    }
}

/// Ground mist and haze (see `sky::fog`). Visibilities are meteorological
/// (5% contrast) at the ground; the time of day blends between them.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FogSettings {
    pub enabled: bool,
    /// Visibility in the densest mist, around sunrise, metres.
    pub dawn_visibility_m: f32,
    /// Visibility in the evening mist, half an hour after sunset, metres.
    pub dusk_visibility_m: f32,
    /// Scale height of the mist layer: density falls by e every this many
    /// metres of altitude.
    pub mist_height_m: f32,
    /// Visibility in the haze that stays all day, metres.
    pub haze_visibility_m: f32,
    /// Scale height of the haze layer, metres.
    pub haze_height_m: f32,
}

impl Default for FogSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            dawn_visibility_m: 300.0,
            dusk_visibility_m: 800.0,
            mist_height_m: 30.0,
            haze_visibility_m: 15_000.0,
            haze_height_m: 100.0,
        }
    }
}

/// Colour grading and lens effects (see `render::grading`). The look is
/// set in `docs/art-direction.md`: if an effect is noticeable as an
/// effect, it is too strong.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GradingSettings {
    /// Saturation before the tone curve (1 is unchanged).
    pub saturation: f32,
    /// White balance: shift of the CIE x chromaticity, negative is cooler
    /// (0 is D65).
    pub temperature: f32,
    /// Contrast before the tone curve (1 is unchanged). Bevy pivots it at
    /// 0.5 in scene light, so below 1 it also lifts black.
    pub contrast: f32,
    pub film_grain: bool,
    /// Standard deviation of the grain in display-encoded mid-grey (0.0 to
    /// 0.1).
    pub grain_strength: f32,
    pub vignette: bool,
    /// Darkening in the corners (0 none, 1 black).
    pub vignette_strength: f32,
}

impl Default for GradingSettings {
    fn default() -> Self {
        Self {
            saturation: 0.9,
            temperature: -0.005,
            contrast: 1.0,
            film_grain: true,
            grain_strength: 0.006,
            vignette: true,
            vignette_strength: 0.15,
        }
    }
}

/// The wind at the start (see `world::wind`); stage 04 weather takes over.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WindSettings {
    /// Where the wind comes from, degrees clockwise from north (270 is a
    /// westerly).
    pub from_degrees: f32,
    /// Mean wind speed at 2 m above the ground, m/s.
    pub speed: f32,
    /// Gust strength: 0 is steady, 1 doubles the speed in the strongest
    /// gusts.
    pub gustiness: f32,
}

impl Default for WindSettings {
    fn default() -> Self {
        // A fresh west-north-westerly, typical of an October afternoon on
        // the Polesian plain (about 4 to 5 m/s at 10 m).
        Self {
            from_degrees: 290.0,
            speed: 3.0,
            gustiness: 0.5,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: GraphicsQuality::default(),
            mouse_sensitivity: 0.0025,
            fov_degrees: 75.0,
            vsync: true,
            time: TimeSettings::default(),
            sky: SkySettings::default(),
            fog: FogSettings::default(),
            grading: GradingSettings::default(),
            wind: WindSettings::default(),
        }
    }
}

impl Settings {
    /// Path of the settings file inside Bevy's asset folder.
    pub fn path() -> PathBuf {
        FileAssetReader::get_base_path()
            .join("assets")
            .join(SETTINGS_FILE)
    }

    /// Loads the settings file if present. A missing file gives defaults; a
    /// malformed one logs a warning and also gives defaults.
    ///
    /// This runs synchronously before the app starts because the window and
    /// several plugins need the values at build time.
    pub fn load() -> Self {
        let path = Self::path();
        match fs::read_to_string(&path) {
            Ok(text) => match ron::from_str(&text) {
                Ok(settings) => settings,
                Err(err) => {
                    warn!("ignoring {}: {err}", path.display());
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_keeps_defaults() {
        let settings: Settings = ron::from_str("(quality: Ultra)").unwrap();
        assert_eq!(settings.quality, GraphicsQuality::Ultra);
        assert_eq!(settings.fov_degrees, Settings::default().fov_degrees);
    }

    #[test]
    fn example_file_parses() {
        let text = include_str!("../../assets/settings.example.ron");
        let settings: Settings = ron::from_str(text).unwrap();
        assert_eq!(settings.quality, GraphicsQuality::High);
    }
}
