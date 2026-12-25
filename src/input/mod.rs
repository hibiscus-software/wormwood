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

use crate::core::Settings;

pub use actions::{
    Actions, Driving, KeyBindings, KeysTaken, OpenPanel, PointerFree, VehicleActions,
};
pub use cursor::{CursorGrab, Unattended};

/// Systems that fill [`Actions`]. Readers in `PreUpdate` order after it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InputActionSystems;

/// Debug tools that rewrite [`Actions`] (an unattended capture holds the
/// keys itself), after [`InputActionSystems`]. What must see their work in
/// `PreUpdate` orders after this.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InputOverrideSystems;

pub struct ActionInputPlugin;

impl Plugin for ActionInputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KeyBindings>()
            .init_resource::<Actions>()
            .init_resource::<OpenPanel>()
            .init_resource::<PointerFree>()
            .init_resource::<KeysTaken>()
            .init_resource::<Driving>()
            .init_resource::<CursorGrab>()
            .init_resource::<Unattended>()
            .configure_sets(PreUpdate, InputOverrideSystems.after(InputActionSystems))
            .add_systems(
                PreUpdate,
                (
                    actions::follow_settings.run_if(resource_changed::<Settings>),
                    cursor::update_cursor_grab,
                    actions::collect_actions,
                )
                    .chain()
                    .in_set(InputActionSystems)
                    .after(InputSystems),
            );
    }
}
