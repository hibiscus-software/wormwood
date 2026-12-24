/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Plugin wiring, app states and window setup.

mod asset_root;
mod icon;
mod presence;
mod screenshot;
mod states;
mod window;

pub use asset_root::locate as locate_assets;
pub use states::{AppState, PauseState, Play, not_paused, play_begun};

use bevy::prelude::*;

use crate::{
    audio::AudioPlugin,
    character::CharacterPlugin,
    core::{CorePlugin, Settings},
    debug::DebugToolsPlugin,
    input::ActionInputPlugin,
    inventory::InventoryPlugin,
    physics::PhysicsSetupPlugin,
    player::PlayerPlugin,
    render::RenderSetupPlugin,
    sky::SkyPlugin,
    ui::GameUiPlugin,
    vehicle::VehiclePlugin,
    weapon::WeaponPlugin,
    weather::WeatherPlugin,
    world::WorldPlugin,
};

/// Root plugin: adds Bevy's defaults and every category plugin.
pub struct AppPlugin;

impl Plugin for AppPlugin {
    fn build(&self, app: &mut App) {
        let settings = Settings::load();

        // Before the asset plugin: the load profile reads through its own
        // reader.
        crate::debug::watch_assets(app);
        app.add_plugins(
            DefaultPlugins
                .set(window::window_plugin(&settings))
                .set(crate::world::vegetation::gltf_plugin()),
        )
        .add_plugins((
            CorePlugin { settings },
            ActionInputPlugin,
            PhysicsSetupPlugin,
            WorldPlugin,
            WeatherPlugin,
            AudioPlugin,
            CharacterPlugin,
            InventoryPlugin,
            VehiclePlugin,
            WeaponPlugin,
            PlayerPlugin,
            SkyPlugin,
            RenderSetupPlugin,
            DebugToolsPlugin,
            GameUiPlugin,
        ));
        states::build(app);
        screenshot::build(app);
        window::build(app);
        icon::build(app);
        presence::build(app);
    }
}
