/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Shared resources: user settings, graphics quality tiers and world time.

pub mod loading;
pub mod profile;
mod quality;
mod settings;
pub mod tiered_textures;
pub mod time;

use bevy::prelude::*;

pub use quality::{
    CloudQuality, FogQuality, GraphicsQuality, GrassQuality, QualityLevels, ShadowQuality,
    TextureQuality, WaterQuality, WeatherQuality,
};
pub use settings::{
    AmmoReadout, AudioSettings, Bind, ControlSettings, Crosshair, DisplayMode, FlashLevel,
    FogSettings, GradingSettings, GraphicsSettings, HudVisibility, InteractionPlacement,
    InterfaceSettings, KeySettings, Settings, VehicleCondition, VehicleKeys, VideoSettings,
    WeaponKeys, WindSettings,
};

/// Inserts [`Settings`] and the quality tier of each feature it selects;
/// keeps the tiers in step when the settings change.
///
/// Settings are passed in because the app reads them before plugins are
/// built (window options depend on them).
pub struct CorePlugin {
    pub settings: Settings,
}

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        let quality = self.settings.graphics.quality;
        info!(
            "graphics quality {quality} (settings file {})",
            Settings::path().display(),
        );
        quality::insert_feature_quality(app, quality);
        app.insert_resource(self.settings.clone()).add_systems(
            PreUpdate,
            quality::follow_settings.run_if(resource_changed::<Settings>),
        );
        time::build(app);
        loading::build(app);
    }
}
