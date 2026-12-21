/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Reusable building blocks. Every widget is a flat fill, a hairline border
//! and optional texture layers; nothing here bakes a frame into an image.

pub mod button;
pub mod layers;
pub mod panel;
pub mod selector;
pub mod tabs;

use bevy::prelude::*;

pub struct WidgetsPlugin;

impl Plugin for WidgetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (button::style_menu_buttons, tabs::style_tabs));
    }
}
