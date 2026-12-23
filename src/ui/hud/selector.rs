/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The interaction selector: when the interact key could do more than
//! one thing to what is aimed at, a small panel below and to the right
//! of the aim point lists them, one line an action. The highlighted line
//! is the one the key does: it is `HOT` and carries the keycap, the
//! others are `BONE` at 45 % as the positions of the fire selector are
//! (`HUD_STYLE.md`). The scroll wheel moves the highlight; with more
//! than five actions the list scrolls under it.
//!
//! The panel is opaque, so that it reads over anything, and set further
//! back from the aim point than the one-line prompt, so that the thing
//! aimed at stays in view. The game writes [`HudSelector`] (`feed`); it
//! knows nothing of what the lines do.

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, Ink, hud_text},
};
use crate::ui::{
    menus::settings::key_name,
    theme::{UiAssets, color, metric},
};

/// The panel's corner, right of and below the aim point.
const OFFSET: Vec2 = Vec2::new(30.0, 24.0);
/// The most lines shown at once.
pub const LINES: usize = 5;
const LINE_HEIGHT: f32 = 26.0;
const KEYCAP: f32 = 22.0;
const PAD: Vec2 = Vec2::new(8.0, 5.0);
const MIN_WIDTH: f32 = 132.0;

/// The actions offered and which the key would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    /// The key the interaction is bound to now.
    pub key: KeyCode,
    /// One verb an action, short and in sentence case.
    pub lines: Vec<String>,
    /// The highlighted line.
    pub highlight: usize,
}

/// The selector to show, when there is more than one thing to do.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct HudSelector(pub Option<Selector>);

/// The first line shown, of `lines` with `highlight` kept in view: the
/// highlight sits in the middle of the window until an end of the list
/// is reached.
pub fn window(highlight: usize, lines: usize) -> usize {
    highlight
        .saturating_sub(LINES / 2)
        .min(lines.saturating_sub(LINES))
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct Panel;

/// A part of one of the panel's lines.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Row(usize),
    Keycap(usize),
    Key(usize),
    Verb(usize),
}

pub struct SelectorPlugin;

impl Plugin for SelectorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudSelector>().add_systems(
            Update,
            (
                spawn.run_if(rebuild).in_set(HudSystems::Build),
                update.in_set(HudSystems::Fill),
            ),
        );
    }
}

fn spawn(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let group = HudGroup::Prompt;
    let panel = commands
        .spawn((
            HudRoot(group),
            Panel,
            GlobalZIndex(HUD_Z),
            Node {
                position_type: PositionType::Absolute,
                left: percent(50),
                top: percent(50),
                margin: UiRect::left(layout.px(OFFSET.x)).with_top(layout.px(OFFSET.y)),
                min_width: layout.px(MIN_WIDTH),
                padding: UiRect::axes(layout.px(PAD.x), layout.px(PAD.y)),
                border: UiRect::all(px(metric::HAIRLINE)),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
            // Opaque, unlike the HUD's other panels.
            Ink::panel(
                group,
                color::VOID,
                color::STEEL.with_alpha(metric::HUD_LINE_ALPHA),
            ),
        ))
        .id();
    for line in 0..LINES {
        commands.spawn((
            Part::Row(line),
            ChildOf(panel),
            Node {
                height: layout.px(LINE_HEIGHT),
                column_gap: layout.px(8.0),
                align_items: AlignItems::Center,
                ..default()
            },
            children![
                (
                    Part::Keycap(line),
                    Node {
                        min_width: layout.px(KEYCAP),
                        height: layout.px(KEYCAP),
                        border: UiRect::all(px(metric::HAIRLINE)),
                        padding: UiRect::horizontal(layout.px(5.0)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    Ink::panel(group, Color::NONE, Color::NONE),
                    children![(
                        Part::Key(line),
                        hud_text(
                            group,
                            "",
                            ui.semibold(layout.len(metric::TEXT_KEYCAP)),
                            color::HOT
                        ),
                    )],
                ),
                (
                    Part::Verb(line),
                    hud_text(
                        group,
                        "",
                        ui.semibold(layout.len(metric::TEXT_ACTION)),
                        color::HOT
                    ),
                ),
            ],
        ));
    }
}

fn update(
    selector: Res<HudSelector>,
    mut panel: Query<&mut Node, (With<Panel>, Without<Part>)>,
    mut parts: Query<(&Part, &mut Node, Option<&mut Text>, Option<&mut Ink>)>,
) {
    let show = |node: &mut Mut<Node>, shown: bool| {
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    };
    for mut node in &mut panel {
        show(&mut node, selector.0.is_some());
    }
    let Some(selector) = &selector.0 else {
        return;
    };
    let first = window(selector.highlight, selector.lines.len());
    let key = key_name(selector.key);
    for (part, mut node, text, ink) in &mut parts {
        let (Part::Row(slot) | Part::Keycap(slot) | Part::Key(slot) | Part::Verb(slot)) = *part;
        let line = first + slot;
        let lit = line == selector.highlight;
        let (value, colour, edge) = match part {
            Part::Row(_) => {
                show(&mut node, line < selector.lines.len());
                continue;
            }
            Part::Keycap(_) => (
                None,
                Color::NONE,
                if lit {
                    color::HOT.with_alpha(0.85)
                } else {
                    Color::NONE
                },
            ),
            Part::Key(_) => (
                Some(if lit { key.clone() } else { String::new() }),
                color::HOT,
                Color::NONE,
            ),
            Part::Verb(_) => (
                Some(selector.lines.get(line).cloned().unwrap_or_default()),
                if lit {
                    color::HOT
                } else {
                    color::BONE.with_alpha(metric::HUD_DIM_ALPHA)
                },
                Color::NONE,
            ),
        };
        if let (Some(mut text), Some(value)) = (text, value)
            && text.0 != value
        {
            text.0 = value;
        }
        if let Some(mut ink) = ink
            && (ink.color != colour || ink.edge != edge)
        {
            ink.color = colour;
            ink.edge = edge;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Up to five lines show whole; past that the list scrolls with the
    /// highlight and stops at its ends.
    #[test]
    fn the_list_scrolls_under_the_highlight() {
        for highlight in 0..5 {
            assert_eq!(window(highlight, 5), 0);
            assert_eq!(window(highlight.min(1), 2), 0);
        }
        let first: Vec<usize> = (0..8).map(|highlight| window(highlight, 8)).collect();
        assert_eq!(first, [0, 0, 0, 1, 2, 3, 3, 3]);
        for (highlight, first) in first.into_iter().enumerate() {
            assert!((first..first + LINES).contains(&highlight));
        }
    }
}
