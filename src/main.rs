/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

mod app;
mod audio;
mod character;
mod core;
mod debug;
mod effects;
mod input;
mod inventory;
mod physics;
mod player;
mod render;
mod sky;
mod ui;
mod vehicle;
mod weapon;
mod weather;
mod world;

use bevy::prelude::*;

fn main() -> AppExit {
    core::profile::start();
    app::locate_assets();
    App::new().add_plugins(app::AppPlugin).run()
}
