/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Reusable building blocks of the menus: the focus that the keys, the
//! pointer and a controller share ([`focus`]), how each control looks in
//! each state ([`look`]) and the controls themselves ([`controls`]).

pub mod controls;
pub mod focus;
pub mod look;

use bevy::prelude::*;

use crate::app::PauseState;

/// The menu's own systems, in order: the keys are read, the focus moves,
/// the screens act on it, the controls are drawn.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuSystems {
    Input,
    Act,
    Draw,
}

pub struct WidgetsPlugin;

impl Plugin for WidgetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<focus::MenuFocus>()
            .init_resource::<focus::MenuLayer>()
            .init_resource::<focus::FocusSettled>()
            .init_resource::<focus::MenuKeysHeld>()
            .init_resource::<focus::MenuInput>()
            .configure_sets(
                Update,
                (MenuSystems::Input, MenuSystems::Act, MenuSystems::Draw)
                    .chain()
                    .run_if(in_state(PauseState::Paused)),
            )
            .add_systems(
                Update,
                (
                    (focus::read_input, focus::navigate)
                        .chain()
                        .in_set(MenuSystems::Input),
                    (look::style, controls::place_thumbs).in_set(MenuSystems::Draw),
                ),
            );
    }
}
