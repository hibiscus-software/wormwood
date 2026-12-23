/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! At the aim point: the interaction prompt (an outlined keycap and a
//! short verb, a little right of and below the centre, so the object
//! stays in view) and the optional crosshair dot.
//!
//! The game writes [`HudPrompt`] while a valid target is in reach and
//! clears it the moment it is not; the prompt goes at once. `feed` writes
//! it from what the player's interact key would do.

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    selector::HudSelector,
    visibility::{HudGroup, Ink, hud_text},
};
use crate::ui::{
    menus::settings::key_name,
    theme::{UiAssets, color, metric},
};

/// The prompt starts this far right of and below the aim point.
const PROMPT_OFFSET: Vec2 = Vec2::new(17.0, 14.0);
const KEYCAP: f32 = 22.0;
const DOT: f32 = 2.0;

/// What can be done to the thing aimed at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// The key the action is bound to now.
    pub key: KeyCode,
    /// What it does, short and in sentence case: "Pick up", "Open".
    pub verb: String,
    /// What it is done to, after the verb and quieter. May be empty.
    pub name: String,
    /// The verb is a refusal ("No space"), and is drawn as one.
    pub refused: bool,
}

/// The prompt to show, if a valid target is in reach.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct HudPrompt(pub Option<Prompt>);

/// The prompt's row. It gives way to the selector while that shows.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct PromptRow;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum PromptText {
    Key,
    Verb,
    Name,
}

pub struct AimPlugin;

impl Plugin for AimPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudPrompt>().add_systems(
            Update,
            (
                spawn_aim.run_if(rebuild).in_set(HudSystems::Build),
                update_prompt.in_set(HudSystems::Fill),
            ),
        );
    }
}

/// A node whose top-left corner is `offset` from the centre of the view.
fn from_centre(offset: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: percent(50),
        top: percent(50),
        margin: UiRect::left(px(offset.x)).with_top(px(offset.y)),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn spawn_aim(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let group = HudGroup::Prompt;
    commands.spawn((
        HudRoot(group),
        PromptRow,
        GlobalZIndex(HUD_Z),
        Node {
            column_gap: layout.px(8.0),
            ..from_centre(PROMPT_OFFSET)
        },
        children![
            (
                Node {
                    min_width: layout.px(KEYCAP),
                    height: layout.px(KEYCAP),
                    border: UiRect::all(px(metric::HAIRLINE)),
                    padding: UiRect::horizontal(layout.px(5.0)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Ink::panel(group, layout.fill(), color::HOT.with_alpha(0.85)),
                children![(
                    PromptText::Key,
                    hud_text(group, "", ui.semibold(layout.len(12.0)), color::HOT),
                )],
            ),
            (
                PromptText::Verb,
                hud_text(
                    group,
                    "",
                    ui.semibold(layout.len(metric::TEXT_ACTION)),
                    color::HOT
                ),
            ),
            (
                PromptText::Name,
                hud_text(
                    group,
                    "",
                    ui.regular(layout.len(metric::TEXT_ACTION)),
                    color::BONE
                ),
            ),
        ],
    ));

    let group = HudGroup::Crosshair;
    let dot = layout.len(DOT);
    commands.spawn((
        HudRoot(group),
        GlobalZIndex(HUD_Z),
        Node {
            width: px(dot + 2.0),
            height: px(dot + 2.0),
            border: UiRect::all(px(1)),
            ..from_centre(Vec2::splat(-(dot + 2.0) / 2.0))
        },
        // A light dot inside a dark edge, to hold over sky and ground.
        Ink::panel(
            group,
            color::HOT.with_alpha(0.9),
            color::VOID.with_alpha(0.55),
        ),
    ));
}

fn update_prompt(
    prompt: Res<HudPrompt>,
    selector: Res<HudSelector>,
    mut row: Query<&mut Node, With<PromptRow>>,
    mut texts: Query<(&PromptText, &mut Text, &mut Ink)>,
) {
    let display = if selector.0.is_some() {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut row {
        if node.display != display {
            node.display = display;
        }
    }
    // With no target the prompt is not shown, and keeps what it said.
    let Some(prompt) = &prompt.0 else {
        return;
    };
    for (kind, mut text, mut ink) in &mut texts {
        let value = match kind {
            PromptText::Key => key_name(prompt.key),
            PromptText::Verb => prompt.verb.clone(),
            PromptText::Name => prompt.name.clone(),
        };
        if text.0 != value {
            text.0 = value;
        }
        if *kind == PromptText::Verb {
            let colour = if prompt.refused {
                color::EMPTY
            } else {
                color::HOT
            };
            if ink.color != colour {
                ink.color = colour;
            }
        }
    }
}
