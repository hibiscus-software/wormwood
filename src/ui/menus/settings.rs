/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Settings screen: Gameplay / Graphics / Controls tabs, Back, Cancel, Apply.
//!
//! The tab pages are empty containers for now; spawn options into the entity
//! carrying the matching [`SettingsPage`]. Back returns to the pause menu.
//! Cancel and Apply are reported as [`SettingsAction`] messages.

use bevy::{
    prelude::*,
    ui_widgets::{Activate, observe},
};

use super::pause::{PauseScreen, screen_root};
use crate::ui::{
    theme::{UiAssets, color, metric},
    widgets::{
        button::action_button,
        panel::{panel, panel_chrome, panel_tab},
        tabs::{TabSelected, tab, tab_bar},
    },
};

const PANEL_WIDTH: f32 = 720.0;
const PAGE_HEIGHT: f32 = 340.0;

#[derive(Component, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    #[default]
    Gameplay,
    Graphics,
    Controls,
}

impl SettingsTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Gameplay => "Gameplay",
            Self::Graphics => "Graphics",
            Self::Controls => "Controls",
        }
    }
}

/// The tab currently showing.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveSettingsTab(pub SettingsTab);

/// Content container for one tab. Only the active tab's page is displayed.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsPage(pub SettingsTab);

#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    /// Discard pending changes.
    Cancel,
    /// Commit pending changes.
    Apply,
}

pub struct SettingsMenuPlugin;

impl Plugin for SettingsMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveSettingsTab>()
            .add_message::<SettingsAction>()
            .add_systems(OnEnter(PauseScreen::Settings), spawn_settings_menu)
            .add_systems(
                Update,
                show_active_tab.run_if(in_state(PauseScreen::Settings)),
            );
    }
}

fn tab_button(ui: &UiAssets, which: SettingsTab) -> impl Bundle {
    (
        tab(ui, which.label()),
        which,
        observe(
            move |_: On<Activate>, mut active: ResMut<ActiveSettingsTab>| {
                active.0 = which;
            },
        ),
    )
}

fn page(which: SettingsTab) -> impl Bundle {
    (
        SettingsPage(which),
        Node {
            width: percent(100),
            height: px(PAGE_HEIGHT),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(metric::PAD)),
            row_gap: px(metric::GAP),
            ..default()
        },
    )
}

fn spawn_settings_menu(
    mut commands: Commands,
    ui: Res<UiAssets>,
    mut active: ResMut<ActiveSettingsTab>,
) {
    active.0 = SettingsTab::default();
    commands.spawn((
        screen_root(PauseScreen::Settings),
        children![(
            panel(PANEL_WIDTH),
            children![
                panel_chrome(&ui),
                panel_tab(&ui, "Settings"),
                (
                    tab_bar(),
                    children![
                        tab_button(&ui, SettingsTab::Gameplay),
                        tab_button(&ui, SettingsTab::Graphics),
                        tab_button(&ui, SettingsTab::Controls),
                    ],
                ),
                page(SettingsTab::Gameplay),
                page(SettingsTab::Graphics),
                page(SettingsTab::Controls),
                (
                    Node {
                        width: percent(100),
                        height: px(metric::FOOTER_HEIGHT),
                        border: UiRect::top(px(metric::HAIRLINE)),
                        padding: UiRect::horizontal(px(metric::PAD - metric::HAIRLINE)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    },
                    BorderColor::all(color::GUNMETAL_600),
                    children![
                        (
                            action_button(&ui, "Back", false),
                            observe(|_: On<Activate>, mut next: ResMut<NextState<PauseScreen>>| {
                                next.set(PauseScreen::Main);
                            }),
                        ),
                        (
                            Node {
                                column_gap: px(metric::GAP),
                                ..default()
                            },
                            children![
                                (
                                    action_button(&ui, "Cancel", false),
                                    observe(|_: On<Activate>, mut out: MessageWriter<SettingsAction>| {
                                        out.write(SettingsAction::Cancel);
                                    }),
                                ),
                                (
                                    action_button(&ui, "Apply", true),
                                    observe(|_: On<Activate>, mut out: MessageWriter<SettingsAction>| {
                                        out.write(SettingsAction::Apply);
                                    }),
                                ),
                            ],
                        ),
                    ],
                ),
            ],
        )],
    ));
}

/// Marks the active tab and shows only its page.
fn show_active_tab(
    active: Res<ActiveSettingsTab>,
    mut commands: Commands,
    tabs: Query<(Entity, &SettingsTab, Has<TabSelected>)>,
    mut pages: Query<(&SettingsPage, &mut Node)>,
) {
    for (entity, tab, selected) in &tabs {
        match (*tab == active.0, selected) {
            (true, false) => {
                commands.entity(entity).insert(TabSelected);
            }
            (false, true) => {
                commands.entity(entity).remove::<TabSelected>();
            }
            _ => {}
        }
    }
    for (page, mut node) in &mut pages {
        let display = if page.0 == active.0 {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}
