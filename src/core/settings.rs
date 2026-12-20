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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: GraphicsQuality::default(),
            mouse_sensitivity: 0.0025,
            fov_degrees: 75.0,
            vsync: true,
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
