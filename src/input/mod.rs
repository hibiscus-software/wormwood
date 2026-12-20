/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Action mapping: raw keyboard and mouse input becomes [`Actions`], which is
//! the only input the rest of the game reads.

mod actions;
mod cursor;

use bevy::{input::InputSystems, prelude::*};

pub use actions::{Actions, KeyBindings};
pub use cursor::CursorGrab;

pub struct ActionInputPlugin;

impl Plugin for ActionInputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KeyBindings>()
            .init_resource::<Actions>()
            .init_resource::<CursorGrab>()
            .add_systems(
                PreUpdate,
                (cursor::update_cursor_grab, actions::collect_actions)
                    .chain()
                    .after(InputSystems),
            );
    }
}
