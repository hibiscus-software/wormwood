/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Settings screen: Video / Graphics / Audio / Controls tabs; Back and Defaults on
//! the left of the footer, Cancel and Apply on the right.
//!
//! Edits go to [`PendingSettings`]. Apply copies them into
//! [`Settings`] (the game follows from there) and writes the settings file;
//! Cancel throws them away; Defaults resets the showing tab's options
//! (taking effect on Apply). Back leaves without applying. Only options
//! that ship are here; development tuning stays in `settings.ron`.

mod keys;
mod options;

use bevy::{
    input::InputSystems,
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, observe},
};

use super::pause::{PauseScreen, screen_root};
use crate::{
    core::{AudioSettings, ControlSettings, GraphicsSettings, Settings, VideoSettings},
    ui::{
        theme::{UiAssets, color, metric},
        widgets::{
            button::{Armed, MenuButtonLabel, action_button, value_button},
            panel::{panel, panel_chrome, panel_tab},
            selector::{
                CONTROL_WIDTH, SelectorValue, option_column, option_row, section_caption, selector,
            },
            tabs::{TabSelected, tab, tab_bar},
        },
    },
};
use keys::{BindAction, Rebinding, key_name};
use options::{Choice, Resolutions};

const PANEL_WIDTH: f32 = 720.0;
const PAGE_HEIGHT: f32 = 312.0;
/// Space between the two option columns of a page.
const COLUMN_GAP: f32 = 24.0;

#[derive(Component, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    #[default]
    Video,
    Graphics,
    Audio,
    Controls,
}

impl SettingsTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Video",
            Self::Graphics => "Graphics",
            Self::Audio => "Audio",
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

/// The settings as edited on the screen, not yet applied.
#[derive(Resource, Debug, Clone)]
pub struct PendingSettings(pub Settings);

#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    /// Discard pending changes.
    Cancel,
    /// Commit pending changes.
    Apply,
    /// Reset the showing tab's options (pending until Apply).
    Defaults,
}

/// Footer buttons that only act when something is pending.
#[derive(Component)]
struct NeedsChanges;

pub struct SettingsMenuPlugin;

impl Plugin for SettingsMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveSettingsTab>()
            .init_resource::<Rebinding>()
            .init_resource::<Resolutions>()
            .add_message::<SettingsAction>()
            .add_systems(
                OnEnter(PauseScreen::Settings),
                (open, options::list_resolutions, spawn_settings_menu).chain(),
            )
            .add_systems(OnExit(PauseScreen::Settings), close)
            .add_systems(
                PreUpdate,
                keys::capture_key
                    .after(InputSystems)
                    .run_if(in_state(PauseScreen::Settings)),
            )
            .add_systems(
                Update,
                (
                    handle_actions,
                    show_active_tab,
                    show_values,
                    show_bindings,
                    enable_footer,
                )
                    .chain()
                    .run_if(in_state(PauseScreen::Settings)),
            );
    }
}

fn open(mut commands: Commands, settings: Res<Settings>, mut active: ResMut<ActiveSettingsTab>) {
    active.0 = SettingsTab::default();
    commands.insert_resource(PendingSettings(settings.clone()));
}

fn close(mut commands: Commands, mut rebinding: ResMut<Rebinding>) {
    rebinding.0 = None;
    commands.remove_resource::<PendingSettings>();
}

fn handle_actions(
    mut actions: MessageReader<SettingsAction>,
    active: Res<ActiveSettingsTab>,
    mut settings: ResMut<Settings>,
    mut pending: ResMut<PendingSettings>,
    mut rebinding: ResMut<Rebinding>,
) {
    for action in actions.read() {
        rebinding.0 = None;
        match action {
            SettingsAction::Apply => {
                if *settings != pending.0 {
                    *settings = pending.0.clone();
                    settings.save();
                }
            }
            SettingsAction::Cancel => pending.0 = settings.clone(),
            SettingsAction::Defaults => match active.0 {
                SettingsTab::Video => pending.0.video = VideoSettings::default(),
                SettingsTab::Graphics => pending.0.graphics = GraphicsSettings::default(),
                SettingsTab::Audio => pending.0.audio = AudioSettings::default(),
                SettingsTab::Controls => pending.0.controls = ControlSettings::default(),
            },
        }
    }
}

fn tab_button(ui: &UiAssets, which: SettingsTab) -> impl Bundle {
    (
        tab(ui, which.label()),
        which,
        observe(
            move |_: On<Activate>,
                  mut active: ResMut<ActiveSettingsTab>,
                  mut rebinding: ResMut<Rebinding>| {
                active.0 = which;
                rebinding.0 = None;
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
            padding: UiRect::all(px(metric::PAD)),
            column_gap: px(COLUMN_GAP),
            ..default()
        },
    )
}

fn step_observer(choice: Choice, delta: i32) -> impl Bundle {
    observe(
        move |_: On<Activate>,
              mut pending: ResMut<PendingSettings>,
              resolutions: Res<Resolutions>| {
            choice.step(&mut pending.0, delta, &resolutions.0);
        },
    )
}

/// One selector row; its value text and arrows carry the [`Choice`].
fn choice_row(commands: &mut ChildSpawnerCommands, ui: &UiAssets, choice: Choice) {
    commands
        .spawn(option_row(ui, choice.label()))
        .with_child(selector(
            ui,
            (choice, step_observer(choice, -1)),
            choice,
            (choice, step_observer(choice, 1)),
        ));
}

fn binding_row(commands: &mut ChildSpawnerCommands, ui: &UiAssets, action: BindAction) {
    commands.spawn(option_row(ui, action.label())).with_child((
        value_button(ui, "", CONTROL_WIDTH),
        action,
        observe(move |_: On<Activate>, mut rebinding: ResMut<Rebinding>| {
            rebinding.0 = Some(action);
        }),
    ));
}

fn column(
    commands: &mut ChildSpawnerCommands,
    ui: &UiAssets,
    caption: &str,
    rows: impl FnOnce(&mut ChildSpawnerCommands),
) {
    commands.spawn(option_column()).with_children(|column| {
        column.spawn(section_caption(ui, caption));
        rows(column);
    });
}

fn choice_column(
    commands: &mut ChildSpawnerCommands,
    ui: &UiAssets,
    caption: &str,
    choices: &[Choice],
) {
    column(commands, ui, caption, |column| {
        for &choice in choices {
            choice_row(column, ui, choice);
        }
    });
}

fn fill_page(page: &mut ChildSpawnerCommands, ui: &UiAssets, which: SettingsTab) {
    match which {
        SettingsTab::Video => {
            choice_column(
                page,
                ui,
                "Display",
                &[Choice::DisplayMode, Choice::Resolution, Choice::Vsync],
            );
            choice_column(page, ui, "View", &[Choice::Fov]);
        }
        SettingsTab::Graphics => {
            choice_column(
                page,
                ui,
                "Quality",
                &[
                    Choice::Preset,
                    Choice::Textures,
                    Choice::Shadows,
                    Choice::Grass,
                    Choice::Fog,
                    Choice::Clouds,
                    Choice::Weather,
                ],
            );
            choice_column(
                page,
                ui,
                "Image",
                &[
                    Choice::Taa,
                    Choice::Bloom,
                    Choice::FilmGrain,
                    Choice::Vignette,
                    Choice::LightningFlashes,
                    Choice::RenderScale,
                    Choice::Brightness,
                ],
            );
        }
        SettingsTab::Audio => {
            choice_column(
                page,
                ui,
                "Volume",
                &[
                    Choice::MasterVolume,
                    Choice::AmbienceVolume,
                    Choice::WeatherVolume,
                    Choice::EffectsVolume,
                ],
            );
        }
        SettingsTab::Controls => {
            column(page, ui, "Keys", |column| {
                for action in BindAction::ALL {
                    binding_row(column, ui, action);
                }
            });
            choice_column(page, ui, "Mouse", &[Choice::Sensitivity, Choice::InvertY]);
        }
    }
}

fn footer_action(ui: &UiAssets, label: &str, primary: bool, action: SettingsAction) -> impl Bundle {
    (
        action_button(ui, label, primary),
        observe(
            move |_: On<Activate>, mut out: MessageWriter<SettingsAction>| {
                out.write(action);
            },
        ),
    )
}

fn spawn_settings_menu(mut commands: Commands, ui: Res<UiAssets>) {
    let ui = &*ui;
    commands
        .spawn(screen_root(PauseScreen::Settings))
        .with_children(|root| {
            root.spawn(panel(PANEL_WIDTH)).with_children(|panel| {
                panel.spawn(panel_chrome(ui));
                panel.spawn(panel_tab(ui, "Settings"));
                panel.spawn((
                    tab_bar(),
                    children![
                        tab_button(ui, SettingsTab::Video),
                        tab_button(ui, SettingsTab::Graphics),
                        tab_button(ui, SettingsTab::Audio),
                        tab_button(ui, SettingsTab::Controls),
                    ],
                ));
                for which in [
                    SettingsTab::Video,
                    SettingsTab::Graphics,
                    SettingsTab::Audio,
                    SettingsTab::Controls,
                ] {
                    panel
                        .spawn(page(which))
                        .with_children(|page| fill_page(page, ui, which));
                }
                panel.spawn((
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
                            Node {
                                column_gap: px(metric::GAP),
                                ..default()
                            },
                            children![
                                (
                                    action_button(ui, "Back", false),
                                    observe(
                                        |_: On<Activate>,
                                         mut next: ResMut<NextState<PauseScreen>>| {
                                            next.set(PauseScreen::Main);
                                        }
                                    ),
                                ),
                                footer_action(ui, "Defaults", false, SettingsAction::Defaults),
                            ],
                        ),
                        (
                            Node {
                                column_gap: px(metric::GAP),
                                ..default()
                            },
                            children![
                                (
                                    footer_action(ui, "Cancel", false, SettingsAction::Cancel),
                                    NeedsChanges,
                                ),
                                (
                                    footer_action(ui, "Apply", true, SettingsAction::Apply),
                                    NeedsChanges,
                                ),
                            ],
                        ),
                    ],
                ));
            });
        });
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

/// Writes each selector's value and disables the arrows of options that do
/// not apply (resolution in borderless).
fn show_values(
    pending: Res<PendingSettings>,
    mut commands: Commands,
    mut values: Query<(&Choice, &mut Text, &mut TextColor), With<SelectorValue>>,
    arrows: Query<(Entity, &Choice, Has<InteractionDisabled>), Without<SelectorValue>>,
) {
    for (choice, mut text, mut colour) in &mut values {
        let value = choice.value(&pending.0).to_uppercase();
        if text.0 != value {
            text.0 = value;
        }
        let tint = if choice.enabled(&pending.0) {
            color::BONE
        } else {
            color::GUNMETAL_500
        };
        colour.set_if_neq(TextColor(tint));
    }
    for (entity, choice, disabled) in &arrows {
        match (choice.enabled(&pending.0), disabled) {
            (true, true) => {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
            (false, false) => {
                commands.entity(entity).insert(InteractionDisabled);
            }
            _ => {}
        }
    }
}

/// Writes each binding's key, or the prompt while it waits for one.
fn show_bindings(
    pending: Res<PendingSettings>,
    rebinding: Res<Rebinding>,
    mut commands: Commands,
    buttons: Query<(Entity, &BindAction, &Children, Has<Armed>)>,
    mut labels: Query<&mut Text, With<MenuButtonLabel>>,
) {
    for (entity, action, children, armed) in &buttons {
        let waiting = rebinding.0 == Some(*action);
        let label = if waiting {
            "PRESS A KEY".to_string()
        } else {
            key_name(action.key(&pending.0.controls.keys))
        };
        for child in children.iter() {
            if let Ok(mut text) = labels.get_mut(child)
                && text.0 != label
            {
                text.0.clone_from(&label);
            }
        }
        match (waiting, armed) {
            (true, false) => {
                commands.entity(entity).insert(Armed);
            }
            (false, true) => {
                commands.entity(entity).remove::<Armed>();
            }
            _ => {}
        }
    }
}

/// Apply and Cancel only act when something differs from the applied
/// settings.
fn enable_footer(
    settings: Res<Settings>,
    pending: Res<PendingSettings>,
    mut commands: Commands,
    buttons: Query<(Entity, Has<InteractionDisabled>), With<NeedsChanges>>,
) {
    let changed = *settings != pending.0;
    for (entity, disabled) in &buttons {
        match (changed, disabled) {
            (true, true) => {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
            (false, false) => {
                commands.entity(entity).insert(InteractionDisabled);
            }
            _ => {}
        }
    }
}
