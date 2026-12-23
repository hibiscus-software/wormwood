/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The menus shown while the game is paused: the pause list, the settings
//! and the confirmations over them.
//!
//! Esc (a controller's east button, and Start to pause and resume) goes
//! to the topmost thing and only to it: a key binding waiting for its key
//! takes it first (in `settings::keys`, before this), then an open
//! confirmation, then an open list, then the settings (back to the pause
//! list), then the pause list (back to the game).

pub mod dialog;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the pause list that uses the rest follows")
)]
pub mod layout;
pub mod loader;
pub mod loading;
pub mod pause;
pub mod place;
pub mod settings;

use bevy::prelude::*;

use crate::{app::PauseState, ui::widgets::MenuSystems};
use dialog::{DialogAnswer, ListOpen, OpenDialog};
use pause::PauseScreen;
use settings::SettingsAction;

/// The systems that take keys ahead of the menus (a binding waiting for
/// its key), in `PreUpdate` after the input is read.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MenuKeys;

pub struct MenusPlugin;

impl Plugin for MenusPlugin {
    fn build(&self, app: &mut App) {
        dialog::build(app);
        app.add_plugins((
            loading::LoadingScreenPlugin,
            pause::PauseMenuPlugin,
            settings::SettingsMenuPlugin,
        ))
        .add_systems(Update, place::fit.after(crate::ui::fit_ui_scale))
        .add_systems(
            Update,
            handle_escape
                .before(MenuSystems::Input)
                .run_if(state_exists::<PauseState>),
        );
    }
}

pub fn handle_escape(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    (state, screen): (Res<State<PauseState>>, Option<Res<State<PauseScreen>>>),
    (mut open, mut list): (ResMut<OpenDialog>, ResMut<ListOpen>),
    (mut answers, mut settings): (MessageWriter<DialogAnswer>, MessageWriter<SettingsAction>),
    mut next: ResMut<NextState<PauseState>>,
) {
    let pad = |button: GamepadButton| pads.iter().any(|pad| pad.just_pressed(button));
    let start = pad(GamepadButton::Start);
    let back = keys.just_pressed(KeyCode::Escape);
    // Nothing to pause, or to go back from, behind the loading screen.
    if *state.get() == PauseState::Entering {
        return;
    }
    let paused = *state.get() == PauseState::Paused;
    if !(back || start || (paused && pad(GamepadButton::East))) {
        return;
    }
    if !paused {
        next.set(PauseState::Paused);
    } else if open.0.is_some() {
        dialog::answer(&mut open, &mut answers, false);
    } else if list.0 {
        list.0 = false;
    } else if screen.is_some_and(|screen| *screen.get() == PauseScreen::Settings) {
        settings.write(SettingsAction::Back);
    } else {
        next.set(PauseState::Running);
    }
}
