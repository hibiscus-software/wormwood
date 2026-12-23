/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Confirmations: a small panel over the screen that asks before
//! something is lost, with the focus on the answer that loses nothing.
//!
//! One is open at a time ([`OpenDialog`]). While it is, it is the top
//! layer: the screen behind takes no keys and no pointer, and Esc answers
//! it (the safe way) before anything behind it sees the key. The answer
//! goes out as a [`DialogAnswer`] for whoever asked.

use bevy::{
    prelude::*,
    ui_widgets::{Activate, observe},
};

use crate::{
    app::PauseState,
    ui::{
        theme::{UiAssets, color, metric},
        widgets::{
            MenuSystems,
            controls::button,
            focus::{FocusFirst, MenuLayer, layer},
            look::{Danger, Primary},
        },
    },
};

const WIDTH: f32 = 440.0;
const BUTTON_WIDTH: f32 = 132.0;
/// How long a new display mode is shown before it is taken back, seconds.
pub const VIDEO_TRIAL_S: f64 = 15.0;

/// What is being asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dialog {
    /// Leave the game.
    Exit,
    /// Leave the settings with changes not applied.
    Discard,
    /// Keep the display mode just applied; asked until `until` (real
    /// seconds since the start), then taken as no.
    KeepVideo { until: f64 },
}

impl Dialog {
    fn title(self) -> &'static str {
        match self {
            Self::Exit => "Exit to desktop?",
            Self::Discard => "Discard changes?",
            Self::KeepVideo { .. } => "Keep this display mode?",
        }
    }

    fn body(self, now: f64) -> String {
        match self {
            Self::Exit => "The game will close. Nothing from this session is saved.".into(),
            Self::Discard => "The settings you changed have not been applied.".into(),
            Self::KeepVideo { until } => {
                let left = (until - now).ceil().max(0.0) as u32;
                format!(
                    "The previous mode comes back in {left} second{}.",
                    if left == 1 { "" } else { "s" }
                )
            }
        }
    }

    /// The safe answer (it has the focus and is what Esc gives), then the
    /// other.
    fn answers(self) -> (&'static str, &'static str) {
        match self {
            Self::Exit => ("Cancel", "Exit"),
            Self::Discard => ("Keep editing", "Discard"),
            Self::KeepVideo { .. } => ("Revert", "Keep"),
        }
    }

    /// The other answer destroys something.
    fn destructive(self) -> bool {
        !matches!(self, Self::KeepVideo { .. })
    }
}

/// The confirmation that is open.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct OpenDialog(pub Option<Dialog>);

/// A list is open over the page (the settings' resolution list): the
/// layer between the page and a confirmation.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListOpen(pub bool);

/// A confirmation was answered: `confirmed` is the answer that is not the
/// safe one.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct DialogAnswer {
    pub dialog: Dialog,
    pub confirmed: bool,
}

#[derive(Component)]
struct DialogRoot;

#[derive(Component)]
struct DialogBody;

pub(super) fn build(app: &mut App) {
    app.init_resource::<OpenDialog>()
        .init_resource::<ListOpen>()
        .add_message::<DialogAnswer>()
        .add_systems(OnExit(PauseState::Paused), close)
        .add_systems(
            Update,
            (
                (count_down, top_layer).before(MenuSystems::Input),
                show.in_set(MenuSystems::Draw),
            )
                .run_if(in_state(PauseState::Paused)),
        );
}

fn close(mut open: ResMut<OpenDialog>, mut list: ResMut<ListOpen>, mut layer: ResMut<MenuLayer>) {
    open.0 = None;
    list.0 = false;
    layer.0 = layer::PAGE;
}

/// Answers the open confirmation and closes it.
pub fn answer(open: &mut OpenDialog, answers: &mut MessageWriter<DialogAnswer>, confirmed: bool) {
    if let Some(dialog) = open.0.take() {
        answers.write(DialogAnswer { dialog, confirmed });
    }
}

fn top_layer(open: Res<OpenDialog>, list: Res<ListOpen>, mut top: ResMut<MenuLayer>) {
    let wanted = if open.0.is_some() {
        layer::DIALOG
    } else if list.0 {
        layer::LIST
    } else {
        layer::PAGE
    };
    top.set_if_neq(MenuLayer(wanted));
}

/// A display mode on trial is taken back when its time is up.
fn count_down(
    time: Res<Time<Real>>,
    mut open: ResMut<OpenDialog>,
    mut answers: MessageWriter<DialogAnswer>,
    mut body: Query<&mut Text, With<DialogBody>>,
) {
    let Some(dialog @ Dialog::KeepVideo { until }) = open.0 else {
        return;
    };
    let now = time.elapsed_secs_f64();
    if now >= until {
        answer(&mut open, &mut answers, false);
        return;
    }
    let text = dialog.body(now);
    for mut body in &mut body {
        if body.0 != text {
            body.0.clone_from(&text);
        }
    }
}

fn answer_button(ui: &UiAssets, label: &str, order: i32, confirmed: bool) -> impl Bundle + use<> {
    (
        button(ui, label, BUTTON_WIDTH, layer::DIALOG, order),
        observe(
            move |_: On<Activate>,
                  mut open: ResMut<OpenDialog>,
                  mut answers: MessageWriter<DialogAnswer>| {
                answer(&mut open, &mut answers, confirmed);
            },
        ),
    )
}

/// Puts up the open confirmation, and takes down the one that closed.
fn show(
    open: Res<OpenDialog>,
    ui: Res<UiAssets>,
    time: Res<Time<Real>>,
    roots: Query<Entity, With<DialogRoot>>,
    mut commands: Commands,
    mut shown: Local<Option<Dialog>>,
) {
    if *shown == open.0 {
        return;
    }
    *shown = open.0;
    for root in &roots {
        commands.entity(root).despawn();
    }
    let Some(dialog) = open.0 else {
        return;
    };
    let (safe, other) = dialog.answers();
    let mut confirm = commands.spawn(answer_button(&ui, other, 1, true));
    if dialog.destructive() {
        confirm.insert(Danger);
    } else {
        confirm.insert(Primary);
    }
    let confirm = confirm.id();
    let cancel = commands
        .spawn((answer_button(&ui, safe, 0, false), FocusFirst))
        .id();
    let buttons = commands
        .spawn(Node {
            width: percent(100),
            justify_content: JustifyContent::FlexEnd,
            column_gap: px(12),
            ..default()
        })
        .add_children(&[cancel, confirm])
        .id();
    let panel = commands
        .spawn((
            Node {
                width: px(WIDTH),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(px(metric::HAIRLINE)),
                padding: UiRect::all(px(24.0 - metric::HAIRLINE)),
                ..default()
            },
            // Opaque: the screen behind must not read through the question.
            BackgroundColor(color::GUNMETAL_900),
            BorderColor::all(color::GUNMETAL_600),
            children![
                (
                    Text::new(dialog.title().to_uppercase()),
                    ui.semibold(metric::TEXT_HEADING),
                    TextColor(color::HOT),
                ),
                (
                    DialogBody,
                    Node {
                        margin: UiRect::vertical(px(14)).with_bottom(px(26)),
                        ..default()
                    },
                    Text::new(dialog.body(time.elapsed_secs_f64())),
                    ui.regular(metric::TEXT_OPTION),
                    TextColor(color::BONE),
                ),
            ],
        ))
        .add_child(buttons)
        .id();
    commands
        .spawn((
            DialogRoot,
            DespawnOnExit(PauseState::Paused),
            GlobalZIndex(140),
            Node {
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(color::VOID.with_alpha(0.55)),
        ))
        .add_child(panel);
}
