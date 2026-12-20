/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Debug overlays and tools.

mod calibrate;
mod capture;
mod overlay;

use bevy::{diagnostic::FrameTimeDiagnosticsPlugin, prelude::*};

pub struct DebugToolsPlugin;

impl Plugin for DebugToolsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default());
        overlay::build(app);
        capture::build(app);
        calibrate::build(app);
    }
}
