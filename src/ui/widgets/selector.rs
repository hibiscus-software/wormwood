/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Option rows for settings pages: a label on the left and a control on
//! the right. The selector control steps through values with two arrow
//! buttons around the current value.

use bevy::prelude::*;

use super::button::icon_button;
use crate::ui::theme::{UiAssets, color, metric};

/// Width of every control in an option row.
pub const CONTROL_WIDTH: f32 = 200.0;

/// The value text of a selector.
#[derive(Component)]
pub struct SelectorValue;

/// A section of options: a small caption above its rows.
pub fn option_column() -> impl Bundle {
    Node {
        flex_grow: 1.0,
        flex_basis: px(0),
        flex_direction: FlexDirection::Column,
        row_gap: px(metric::GAP),
        ..default()
    }
}

pub fn section_caption(ui: &UiAssets, text: &str) -> impl Bundle {
    (
        Node {
            margin: UiRect::bottom(px(metric::GAP - metric::HAIRLINE)),
            ..default()
        },
        Text::new(text.to_uppercase()),
        ui.regular(metric::TEXT_HINT),
        TextColor(color::STEEL),
    )
}

/// A row: `label` on the left, `control` (spawn it as the row's last
/// child) on the right.
pub fn option_row(ui: &UiAssets, label: &str) -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: px(metric::BUTTON_HEIGHT),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        children![(
            Text::new(label.to_uppercase()),
            ui.semibold(metric::TEXT_ACTION),
            TextColor(color::BONE),
        )],
    )
}

/// `‹ value ›`: `previous` and `next` are extra components for the arrow
/// buttons (their observers), `value` for the value text.
pub fn selector(
    ui: &UiAssets,
    previous: impl Bundle,
    value: impl Bundle,
    next: impl Bundle,
) -> impl Bundle {
    (
        Node {
            width: px(CONTROL_WIDTH),
            height: px(metric::BUTTON_HEIGHT),
            column_gap: px(metric::GAP),
            ..default()
        },
        children![
            (icon_button(ui, ui.chevron_right.clone(), true), previous),
            (
                Node {
                    flex_grow: 1.0,
                    height: percent(100),
                    border: UiRect::all(px(metric::HAIRLINE)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(color::GUNMETAL_900.with_alpha(0.86)),
                BorderColor::all(color::GUNMETAL_600),
                children![(
                    SelectorValue,
                    Text::new(""),
                    ui.semibold(metric::TEXT_ACTION),
                    TextColor(color::BONE),
                    value,
                )],
            ),
            (icon_button(ui, ui.chevron_right.clone(), false), next),
        ],
    )
}
