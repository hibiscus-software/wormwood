/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

pub mod pause;
pub mod settings;

use bevy::prelude::*;

pub struct MenusPlugin;

impl Plugin for MenusPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((pause::PauseMenuPlugin, settings::SettingsMenuPlugin));
    }
}
