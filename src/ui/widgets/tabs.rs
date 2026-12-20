/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tab bar: fixed-width text tabs; the selected one gets an amber underline.

use bevy::{picking::hover::Hovered, prelude::*, ui_widgets::Button};

use crate::ui::theme::{UiAssets, color, metric};

const INDICATOR: f32 = 2.0;

/// A tab button. Insert or remove [`TabSelected`] to change which one is active.
#[derive(Component)]
pub struct Tab;

#[derive(Component)]
pub struct TabSelected;

#[derive(Component)]
pub struct TabLabel;

/// The strip that holds the tabs; add [`tab`]s as children.
pub fn tab_bar() -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: px(metric::TAB_BAR_HEIGHT),
            border: UiRect::bottom(px(metric::HAIRLINE)),
            ..default()
        },
        BackgroundColor(color::GUNMETAL_900.with_alpha(0.6)),
        BorderColor::all(color::GUNMETAL_600),
    )
}

pub fn tab(ui: &UiAssets, label: &str) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        Tab,
        Node {
            width: px(metric::TAB_WIDTH),
            height: percent(100),
            border: UiRect::bottom(px(INDICATOR)),
            padding: UiRect::top(px(INDICATOR)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        children![(
            TabLabel,
            Text::new(label.to_uppercase()),
            ui.semibold(metric::TEXT_TAB),
            TextColor(color::STEEL),
        )],
    )
}

/// A tab and the state its look depends on.
type TabState = (
    &'static Hovered,
    Has<TabSelected>,
    &'static mut BackgroundColor,
    &'static mut BorderColor,
    &'static Children,
);

pub fn style_tabs(
    mut tabs: Query<TabState, With<Tab>>,
    mut labels: Query<&mut TextColor, With<TabLabel>>,
) {
    for (hovered, selected, mut fill, mut border, children) in &mut tabs {
        let (bg, line, text) = if selected {
            (color::GUNMETAL_700, color::AMBER, color::HOT)
        } else if hovered.get() {
            (color::GUNMETAL_900, Color::NONE, color::BONE)
        } else {
            (Color::NONE, Color::NONE, color::STEEL)
        };
        fill.set_if_neq(BackgroundColor(bg));
        let line = BorderColor::all(line);
        if *border != line {
            *border = line;
        }
        for child in children.iter() {
            if let Ok(mut label) = labels.get_mut(child) {
                label.set_if_neq(TextColor(text));
            }
        }
    }
}
