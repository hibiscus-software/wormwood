/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Menu buttons (full-width rows with a chevron) and action buttons (small,
//! fixed-width, centred label). Both share one component and one style system.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::{InteractionDisabled, Pressed},
    ui_widgets::Button,
};

use super::layers::stretched_layer;
use crate::ui::theme::{UiAssets, color, metric};

#[derive(Component, Default, Clone, Copy)]
pub struct MenuButton {
    /// Destructive actions keep the same shape and only change text colour.
    pub destructive: bool,
    /// The screen's main action; gets a brighter idle border.
    pub primary: bool,
}

#[derive(Component)]
pub struct MenuButtonLabel;

#[derive(Component)]
pub struct MenuButtonChevron;

#[derive(Component)]
pub struct MenuButtonSheen;

/// An always-visible icon tinted like the label (selector arrows).
#[derive(Component)]
pub struct MenuButtonIcon;

/// Holds a button in the pressed look while it waits for input (a key
/// binding listening for a key).
#[derive(Component)]
pub struct Armed;

pub fn menu_button(ui: &UiAssets, label: &str, destructive: bool) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        MenuButton {
            destructive,
            primary: false,
        },
        Node {
            width: percent(100),
            height: px(metric::BUTTON_HEIGHT),
            border: UiRect::all(px(metric::HAIRLINE)),
            padding: UiRect::horizontal(px(metric::PAD - metric::HAIRLINE)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        BackgroundColor(color::GUNMETAL_900.with_alpha(0.86)),
        BorderColor::all(color::GUNMETAL_600),
        children![
            (
                MenuButtonSheen,
                stretched_layer(ui.sheen_v.clone(), color::HOT.with_alpha(0.03)),
            ),
            (
                MenuButtonLabel,
                Text::new(label.to_uppercase()),
                ui.semibold(metric::TEXT_BUTTON),
                TextColor(color::BONE),
            ),
            (
                MenuButtonChevron,
                Node {
                    width: px(16),
                    height: px(16),
                    ..default()
                },
                ImageNode::new(ui.chevron_right.clone()),
                Visibility::Hidden,
            ),
        ],
    )
}

/// Small footer button: Back, Cancel, Apply.
pub fn action_button(ui: &UiAssets, label: &str, primary: bool) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        MenuButton {
            destructive: false,
            primary,
        },
        Node {
            width: px(metric::ACTION_WIDTH),
            height: px(metric::ACTION_HEIGHT),
            border: UiRect::all(px(metric::HAIRLINE)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(color::GUNMETAL_900.with_alpha(0.86)),
        BorderColor::all(color::GUNMETAL_600),
        children![
            (
                MenuButtonSheen,
                stretched_layer(ui.sheen_v.clone(), color::HOT.with_alpha(0.03)),
            ),
            (
                MenuButtonLabel,
                Text::new(label.to_uppercase()),
                ui.semibold(metric::TEXT_ACTION),
                TextColor(color::BONE),
            ),
        ],
    )
}

/// Square icon button, the height of a control row (selector arrows).
pub fn icon_button(ui: &UiAssets, icon: Handle<Image>, flip_x: bool) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        MenuButton::default(),
        Node {
            width: px(metric::BUTTON_HEIGHT),
            height: px(metric::BUTTON_HEIGHT),
            border: UiRect::all(px(metric::HAIRLINE)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(color::GUNMETAL_900.with_alpha(0.86)),
        BorderColor::all(color::GUNMETAL_600),
        children![
            (
                MenuButtonSheen,
                stretched_layer(ui.sheen_v.clone(), color::HOT.with_alpha(0.03)),
            ),
            (
                MenuButtonIcon,
                Node {
                    width: px(16),
                    height: px(16),
                    ..default()
                },
                ImageNode {
                    image: icon,
                    flip_x,
                    color: color::BONE,
                    ..default()
                },
            ),
        ],
    )
}

/// A fixed-width button with a centred label, the height of a control row
/// (key bindings).
pub fn value_button(ui: &UiAssets, label: &str, width: f32) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        MenuButton::default(),
        Node {
            width: px(width),
            height: px(metric::BUTTON_HEIGHT),
            border: UiRect::all(px(metric::HAIRLINE)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(color::GUNMETAL_900.with_alpha(0.86)),
        BorderColor::all(color::GUNMETAL_600),
        children![
            (
                MenuButtonSheen,
                stretched_layer(ui.sheen_v.clone(), color::HOT.with_alpha(0.03)),
            ),
            (
                MenuButtonLabel,
                Text::new(label.to_uppercase()),
                ui.semibold(metric::TEXT_ACTION),
                TextColor(color::BONE),
            ),
        ],
    )
}

/// A styled button and the state its look depends on.
type ButtonState = (
    &'static MenuButton,
    &'static Hovered,
    Has<Pressed>,
    Has<Armed>,
    Has<InteractionDisabled>,
    &'static mut BackgroundColor,
    &'static mut BorderColor,
    &'static Children,
);

/// A button's chevron (the sheen is an `ImageNode` too, so keep them apart).
type ChevronQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut ImageNode, &'static mut Visibility),
    (
        With<MenuButtonChevron>,
        Without<MenuButtonSheen>,
        Without<MenuButtonIcon>,
    ),
>;

/// A button's sheen layer.
type SheenQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut ImageNode,
    (
        With<MenuButtonSheen>,
        Without<MenuButtonChevron>,
        Without<MenuButtonIcon>,
    ),
>;

/// A button's icon.
type IconQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut ImageNode,
    (
        With<MenuButtonIcon>,
        Without<MenuButtonChevron>,
        Without<MenuButtonSheen>,
    ),
>;

/// One place decides how every state looks; see the state table in the style guide.
pub fn style_menu_buttons(
    mut buttons: Query<ButtonState, With<Button>>,
    mut labels: Query<&mut TextColor, With<MenuButtonLabel>>,
    mut chevrons: ChevronQuery,
    mut sheens: SheenQuery,
    mut icons: IconQuery,
) {
    for (button, hovered, pressed, armed, disabled, mut fill, mut border, children) in &mut buttons
    {
        let hovered = hovered.get() && !disabled;
        let pressed = pressed || armed;
        let (bg, line, mut text, sheen) = if disabled {
            (
                color::GUNMETAL_900.with_alpha(0.5),
                color::GUNMETAL_700,
                color::GUNMETAL_500,
                0.0,
            )
        } else if pressed {
            (
                color::GUNMETAL_800.with_alpha(0.95),
                color::AMBER,
                color::AMBER,
                0.03,
            )
        } else if hovered {
            (
                color::GUNMETAL_700.with_alpha(0.92),
                color::BONE,
                color::HOT,
                0.07,
            )
        } else {
            (
                color::GUNMETAL_900.with_alpha(0.86),
                color::GUNMETAL_600,
                color::BONE,
                0.03,
            )
        };
        let mut line = line;
        if button.primary && !disabled && !pressed && !hovered {
            line = color::STEEL;
        }
        if button.destructive && !disabled && !pressed {
            text = color::RED;
            if hovered {
                line = color::RED;
            }
        }

        fill.set_if_neq(BackgroundColor(bg));
        let line = BorderColor::all(line);
        if *border != line {
            *border = line;
        }
        for child in children.iter() {
            if let Ok(mut label) = labels.get_mut(child) {
                label.set_if_neq(TextColor(text));
            } else if let Ok((mut image, mut visibility)) = chevrons.get_mut(child) {
                let show = if hovered || (pressed && !disabled) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                visibility.set_if_neq(show);
                if image.color != text {
                    image.color = text;
                }
            } else if let Ok(mut image) = icons.get_mut(child) {
                if image.color != text {
                    image.color = text;
                }
            } else if let Ok(mut image) = sheens.get_mut(child) {
                let tint = color::HOT.with_alpha(sheen);
                if image.color != tint {
                    image.color = tint;
                }
            }
        }
    }
}
