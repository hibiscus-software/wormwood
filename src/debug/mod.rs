/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Debug overlays and tools.

mod calibrate;
mod capture;
mod character;
mod film;
pub mod gear;
mod hud;
mod items;
mod keys;
mod loading;
mod overlay;
pub mod panel;
mod profile;
mod route;
mod shelter;

use bevy::{diagnostic::FrameTimeDiagnosticsPlugin, prelude::*};

use crate::sky::CloudDebugView;

/// Selects the cloud march's debug view for any run (off by default).
const CLOUD_VIEW_ENV_VAR: &str = "WORMWOOD_CLOUD_VIEW";

pub use profile::register_reader as watch_assets;

pub struct DebugToolsPlugin;

impl Plugin for DebugToolsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default());
        if let Ok(name) = std::env::var(CLOUD_VIEW_ENV_VAR) {
            let view = CloudDebugView::from_name(&name).unwrap_or_else(|| {
                let names: Vec<_> = CloudDebugView::ALL.iter().map(|v| v.name()).collect();
                panic!(
                    "{CLOUD_VIEW_ENV_VAR} must be one of {}, got {name:?}",
                    names.join(", ")
                )
            });
            info!("cloud debug view: {}", view.name());
            app.insert_resource(view);
        }
        overlay::build(app);
        panel::build(app);
        capture::build(app);
        profile::build(app);
        calibrate::build(app);
        shelter::build(app);
        character::build(app);
        hud::build(app);
        items::build(app);
        gear::build(app);
        keys::build(app);
        loading::build(app);
    }
}
