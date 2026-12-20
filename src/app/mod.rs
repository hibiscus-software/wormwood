/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Plugin wiring, app states and window setup.

use bevy::prelude::*;

/// Root plugin: adds Bevy's defaults and every category plugin.
pub struct AppPlugin;

impl Plugin for AppPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "wormwood".into(),
                ..default()
            }),
            ..default()
        }));
    }
}
