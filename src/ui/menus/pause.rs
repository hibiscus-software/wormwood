/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Pause menu: Continue, Settings, Exit to Desktop.
//!
//! Esc toggles [`PauseState`] (in game only); inside a sub-screen it steps
//! back to the pause menu first. Exit quits the game.

use bevy::{
    prelude::*,
    ui_widgets::{Activate, observe},
};

use crate::{
    app::PauseState,
    ui::{
        theme::{UiAssets, color, metric},
        widgets::{
            button::menu_button,
            layers::{stretched_layer, tiled_layer},
            panel::{key_hint, panel, panel_chrome, panel_tab},
        },
    },
};

const PANEL_WIDTH: f32 = 300.0;

/// Which screen is showing while the game is paused.
#[derive(SubStates, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[source(PauseState = PauseState::Paused)]
pub enum PauseScreen {
    #[default]
    Main,
    Settings,
}

pub struct PauseMenuPlugin;

impl Plugin for PauseMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_sub_state::<PauseScreen>()
            .add_systems(Update, handle_escape.run_if(state_exists::<PauseState>))
            .add_systems(OnEnter(PauseState::Paused), spawn_backdrop)
            .add_systems(OnEnter(PauseScreen::Main), spawn_pause_menu);
    }
}

fn handle_escape(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<PauseState>>,
    screen: Option<Res<State<PauseScreen>>>,
    mut next: ResMut<NextState<PauseState>>,
    mut next_screen: ResMut<NextState<PauseScreen>>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    match (state.get(), screen.as_deref().map(State::get)) {
        (PauseState::Running, _) => next.set(PauseState::Paused),
        (PauseState::Paused, Some(PauseScreen::Settings)) => next_screen.set(PauseScreen::Main),
        (PauseState::Paused, _) => next.set(PauseState::Running),
    }
}

/// Full-screen centring root for one pause screen's panel.
pub fn screen_root(screen: PauseScreen) -> impl Bundle {
    (
        DespawnOnExit(screen),
        GlobalZIndex(101),
        Node {
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
    )
}

/// Dim, vignette and grain over the frozen frame; shared by every pause screen.
fn spawn_backdrop(mut commands: Commands, ui: Res<UiAssets>) {
    commands.spawn((
        DespawnOnExit(PauseState::Paused),
        GlobalZIndex(100),
        Node {
            width: percent(100),
            height: percent(100),
            ..default()
        },
        children![
            stretched_layer(ui.vignette.clone(), Color::WHITE),
            tiled_layer(ui.grain.clone(), Color::WHITE),
        ],
    ));
}

fn spawn_pause_menu(mut commands: Commands, ui: Res<UiAssets>) {
    commands.spawn((
        screen_root(PauseScreen::Main),
        children![(
            panel(PANEL_WIDTH),
            children![
                panel_chrome(&ui),
                panel_tab(&ui, "Paused"),
                (
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(px(metric::PAD - metric::HAIRLINE)),
                        row_gap: px(metric::GAP),
                        ..default()
                    },
                    children![
                        (
                            menu_button(&ui, "Continue", false),
                            observe(|_: On<Activate>, mut next: ResMut<NextState<PauseState>>| {
                                next.set(PauseState::Running);
                            }),
                        ),
                        (
                            menu_button(&ui, "Settings", false),
                            observe(
                                |_: On<Activate>, mut next: ResMut<NextState<PauseScreen>>| {
                                    next.set(PauseScreen::Settings);
                                }
                            ),
                        ),
                        (
                            menu_button(&ui, "Exit to Desktop", true),
                            observe(|_: On<Activate>, mut exit: MessageWriter<AppExit>| {
                                exit.write(AppExit::Success);
                            }),
                        ),
                    ],
                ),
                (
                    Node {
                        height: px(31),
                        border: UiRect::top(px(metric::HAIRLINE)),
                        padding: UiRect::horizontal(px(metric::PAD - metric::HAIRLINE)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(color::GUNMETAL_600),
                    children![key_hint(&ui, "Esc", "Continue")],
                ),
            ],
        )],
    ));
}
