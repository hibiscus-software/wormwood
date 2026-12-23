/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Pause: the title logo over a list at the left edge of the frozen view.
//! Resume, Settings, Exit to desktop (asked first). No window around it:
//! a shade from the left keeps the type readable and leaves the rest of
//! the view to be seen (`docs/ui/menus/WORMWOOD_MENUS.md`, "Pause", which
//! replaces the text heading of `docs/ui/WORMWOOD_UI_V3.md`).
//!
//! The guide's "Main menu" row is left out: the main menu is kept
//! (`layout::Menu::Title`) but not shown yet, so there is nowhere to go.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button, observe},
};

use super::{
    dialog::{Dialog, DialogAnswer, OpenDialog},
    layout::{Action, FOCUS, Menu, PAUSE_SHADE, TITLE},
    place::{Fitted, FittedText, fitted_node},
};
use crate::{
    app::PauseState,
    ui::{
        theme::{UiAssets, color},
        widgets::{
            focus::{FocusFirst, FocusSettled, Focusable, MenuFocus, layer},
            look::{Look, Part},
        },
    },
};

/// The list as it is until there is a main menu to go back to.
const MENU: Menu = Menu::Pause { main_menu: false };

/// Which screen is showing while the game is paused.
#[derive(SubStates, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[source(PauseState = PauseState::Paused)]
pub enum PauseScreen {
    #[default]
    Main,
    Settings,
}

/// The pictures of the pause list: the title logo, the shade over the
/// view and the fade behind the row that has the focus. Loaded as the
/// plugin is built, so they are there by the first pause.
#[derive(Resource)]
struct PauseArt {
    title: Handle<Image>,
    shade: Handle<Image>,
    focus: Handle<Image>,
}

impl FromWorld for PauseArt {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            title: assets.load(TITLE),
            shade: assets.load(PAUSE_SHADE),
            focus: assets.load(FOCUS),
        }
    }
}

pub struct PauseMenuPlugin;

impl Plugin for PauseMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_sub_state::<PauseScreen>()
            .init_resource::<PauseArt>()
            .add_systems(OnEnter(PauseScreen::Main), (refocus, spawn_pause_menu))
            .add_systems(Update, exit_when_confirmed);
    }
}

/// A screen that opens starts on its first control.
pub fn refocus(mut focus: ResMut<MenuFocus>, mut settled: ResMut<FocusSettled>) {
    focus.0 = None;
    settled.0 = None;
}

fn exit_when_confirmed(mut answers: MessageReader<DialogAnswer>, mut exit: MessageWriter<AppExit>) {
    for answer in answers.read() {
        if answer.dialog == Dialog::Exit && answer.confirmed {
            exit.write(AppExit::Success);
        }
    }
}

fn cover() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(0),
        top: px(0),
        width: percent(100),
        height: percent(100),
        ..default()
    }
}

/// A picture stretched over its node.
fn stretched(image: &Handle<Image>) -> ImageNode {
    ImageNode {
        image: image.clone(),
        image_mode: NodeImageMode::Stretch,
        ..default()
    }
}

/// What a row of the list does.
#[derive(Component, Clone, Copy)]
struct Does(Action);

/// A row was chosen.
fn act(
    chosen: On<Activate>,
    rows: Query<&Does>,
    mut pause: ResMut<NextState<PauseState>>,
    mut screen: ResMut<NextState<PauseScreen>>,
    mut open: ResMut<OpenDialog>,
) {
    let Ok(Does(action)) = rows.get(chosen.entity) else {
        return;
    };
    match action {
        Action::Resume => pause.set(PauseState::Running),
        Action::Settings => screen.set(PauseScreen::Settings),
        Action::Exit => open.0 = Some(Dialog::Exit),
        // Not rows of this list: the main menu's, and the way to it.
        Action::Continue | Action::NewGame | Action::MainMenu => {}
    }
}

/// One line of the list, at its place on the drawing. The label starts at
/// the row's left edge; the stroke and the fade of the row that has the
/// focus begin left of it and stay clear of the row's top and bottom.
fn row(ui: &UiAssets, art: &PauseArt, index: usize, action: Action) -> impl Bundle + use<> {
    let (before, stroke, inset) = MENU.stroke();
    let mark = move |width: Val| Node {
        position_type: PositionType::Absolute,
        left: px(-before),
        top: px(inset),
        bottom: px(inset),
        width,
        ..default()
    };
    (
        Button,
        Hovered::default(),
        Look::PauseRow,
        Focusable {
            layer: layer::PAGE,
            order: index as i32,
        },
        Fitted(MENU.row(index).expect("a row of the pause list")),
        Node {
            align_items: AlignItems::Center,
            ..fitted_node()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        children![
            (
                Part::Mark,
                Node {
                    right: px(0),
                    ..mark(auto())
                },
                stretched(&art.focus),
                Visibility::Hidden,
            ),
            (
                Part::Mark,
                mark(px(stroke)),
                // The exit is neutral until it has the focus.
                BackgroundColor(if action == Action::Exit {
                    color::RED
                } else {
                    color::GOLD
                }),
                Visibility::Hidden,
            ),
            (
                Part::Label,
                Text::new(action.label()),
                ui.semibold(MENU.text_size()),
                FittedText(MENU.text_size()),
                TextColor(color::BONE),
            ),
        ],
    )
}

fn spawn_pause_menu(mut commands: Commands, ui: Res<UiAssets>, art: Res<PauseArt>) {
    commands
        .spawn((
            DespawnOnExit(PauseScreen::Main),
            GlobalZIndex(100),
            cover(),
            children![
                // Strongest at the left, under the type; light over the rest.
                (cover(), stretched(&art.shade)),
                (Fitted(MENU.logo()), fitted_node(), stretched(&art.title),),
            ],
        ))
        .with_children(|list| {
            for (index, action) in MENU.rows().iter().copied().enumerate() {
                let mut line =
                    list.spawn((row(&ui, &art, index, action), Does(action), observe(act)));
                if index == 0 {
                    line.insert(FocusFirst);
                }
            }
        });
}
