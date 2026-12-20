/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Primary window configuration.

use bevy::{prelude::*, window::PresentMode};

use crate::core::Settings;

pub fn window_plugin(settings: &Settings) -> WindowPlugin {
    WindowPlugin {
        primary_window: Some(Window {
            title: "wormwood".into(),
            resolution: (1600, 900).into(),
            present_mode: if settings.vsync {
                PresentMode::AutoVsync
            } else {
                PresentMode::AutoNoVsync
            },
            ..default()
        }),
        ..default()
    }
}
