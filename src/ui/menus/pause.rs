/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Pause: a list at the left edge over the frozen view. Resume, Settings,
//! Exit to desktop (asked first). No window around it: a dark gradient
//! from the left keeps the type readable and leaves the rest of the view
//! to be seen (`docs/ui/WORMWOOD_UI_V3.md`, "Pause").
//!
//! "Main menu" has nowhere to go yet, so it is not listed.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button, observe},
};

use super::dialog::{Dialog, DialogAnswer, OpenDialog};
use crate::{
    app::PauseState,
    ui::{
        theme::{UiAssets, color, metric},
        widgets::{
            focus::{FocusFirst, FocusSettled, Focusable, MenuFocus, layer},
            look::{Danger, Look, Part},
        },
    },
};

/// Where the list's text starts, as a share of the screen's width.
const LEFT_PERCENT: f32 = 8.0;
const ROW_WIDTH: f32 = 300.0;
/// A row is this high and the next starts this much lower.
const ROW_HEIGHT: f32 = 37.0;
const ROW_PITCH: f32 = 43.0;
/// The amber stroke of the current row, and how far the text is from it.
const STROKE: f32 = 3.0;
const TEXT_INSET: f32 = 17.0;
/// Extra room before the exit.
const EXIT_GAP: f32 = 18.0;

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

/// One line of the list, `before` below the one above it.
fn row(ui: &UiAssets, label: &str, order: i32, before: f32) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        Look::PauseRow,
        Focusable {
            layer: layer::PAGE,
            order,
        },
        Node {
            width: px(ROW_WIDTH),
            height: px(ROW_HEIGHT),
            margin: UiRect::bottom(px(ROW_PITCH - ROW_HEIGHT)).with_top(px(before)),
            padding: UiRect::left(px(TEXT_INSET)),
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        children![
            (
                Part::Mark,
                cover(),
                BackgroundGradient::from(LinearGradient::to_right(vec![
                    ColorStop::percent(color::HOT.with_alpha(0.11), 0.0),
                    ColorStop::percent(color::HOT.with_alpha(0.0), 100.0),
                ])),
                Visibility::Hidden,
            ),
            (
                Part::Mark,
                Node {
                    width: px(STROKE),
                    ..cover()
                },
                BackgroundColor(color::AMBER),
                Visibility::Hidden,
            ),
            (
                Part::Label,
                Text::new(label.to_uppercase()),
                ui.semibold(metric::TEXT_HEADING - 1.0),
                TextColor(color::BONE),
            ),
        ],
    )
}

fn spawn_pause_menu(mut commands: Commands, ui: Res<UiAssets>) {
    commands.spawn((
        DespawnOnExit(PauseScreen::Main),
        GlobalZIndex(100),
        cover(),
        // Strongest at the left, under the type; light over the rest.
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::percent(color::VOID.with_alpha(0.96), 0.0),
            ColorStop::percent(color::VOID.with_alpha(0.80), 16.0),
            ColorStop::percent(color::VOID.with_alpha(0.46), 34.0),
            ColorStop::percent(color::VOID.with_alpha(0.26), 52.0),
            ColorStop::percent(color::VOID.with_alpha(0.18), 100.0),
        ])),
        children![(
            Node {
                position_type: PositionType::Absolute,
                left: percent(LEFT_PERCENT),
                top: px(0),
                height: percent(100),
                // The stroke stands left of the text's edge.
                margin: UiRect::left(px(-TEXT_INSET)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![
                (
                    Node {
                        margin: UiRect::left(px(TEXT_INSET)).with_bottom(px(48)),
                        ..default()
                    },
                    Text::new("WORMWOOD"),
                    ui.semibold(metric::TEXT_WORDMARK),
                    TextColor(color::HOT),
                ),
                (
                    row(&ui, "Resume", 0, 0.0),
                    FocusFirst,
                    observe(|_: On<Activate>, mut next: ResMut<NextState<PauseState>>| {
                        next.set(PauseState::Running);
                    }),
                ),
                (
                    row(&ui, "Settings", 1, 0.0),
                    observe(
                        |_: On<Activate>, mut next: ResMut<NextState<PauseScreen>>| {
                            next.set(PauseScreen::Settings);
                        }
                    ),
                ),
                (
                    row(&ui, "Exit to desktop", 2, EXIT_GAP),
                    Danger,
                    observe(|_: On<Activate>, mut open: ResMut<OpenDialog>| {
                        open.0 = Some(Dialog::Exit);
                    }),
                ),
            ],
        )],
    ));
}
