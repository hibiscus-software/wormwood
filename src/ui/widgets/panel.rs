/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Wireframe panel: translucent fill, hairline frame, title tab.

use bevy::prelude::*;

use super::layers::{stretched_layer, tiled_layer};
use crate::ui::theme::{UiAssets, color, metric};

/// The panel shell. Spawn it with `children![panel_chrome(ui), ..content]`;
/// a bundle can only carry one `children!` list, so the chrome is a child too.
pub fn panel(width: f32) -> impl Bundle {
    (
        Node {
            width: px(width),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(px(metric::HAIRLINE)),
            ..default()
        },
        BackgroundColor(color::VOID.with_alpha(0.84)),
        BorderColor::all(color::GUNMETAL_600),
    )
}

/// Texture layers. Must be the first child of a [`panel`].
pub fn panel_chrome(ui: &UiAssets) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: percent(100),
            height: percent(100),
            ..default()
        },
        children![tiled_layer(
            ui.noise_fine.clone(),
            color::HOT.with_alpha(0.03)
        )],
    )
}

/// Filled title strip across the top of a panel.
pub fn panel_tab(ui: &UiAssets, title: &str) -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: px(metric::TAB_HEIGHT - metric::HAIRLINE),
            padding: UiRect::horizontal(px(10.0 - metric::HAIRLINE)),
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(color::GUNMETAL_800),
        children![
            stretched_layer(ui.sheen_v.clone(), color::HOT.with_alpha(0.04)),
            (
                Text::new(title.to_uppercase()),
                ui.semibold(metric::TEXT_TAB),
                TextColor(color::BONE),
            ),
        ],
    )
}

/// Footer hint: a keycap and what it does.
pub fn key_hint(ui: &UiAssets, key: &str, action: &str) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(8),
            ..default()
        },
        children![
            (
                Node {
                    min_width: px(30),
                    height: px(16),
                    border: UiRect::all(px(metric::HAIRLINE)),
                    padding: UiRect::horizontal(px(5)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BorderColor::all(color::GUNMETAL_500),
                children![(
                    Text::new(key.to_uppercase()),
                    ui.semibold(metric::TEXT_KEYCAP),
                    TextColor(color::STEEL),
                )],
            ),
            (
                Text::new(action.to_uppercase()),
                ui.regular(metric::TEXT_HINT),
                TextColor(color::STEEL),
            ),
        ],
    )
}
