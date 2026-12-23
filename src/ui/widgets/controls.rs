/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The controls of a menu: rows with a label and a control at a single
//! right edge, steppers for short lists, checkboxes for yes or no, sliders
//! for ranges, fields for lists and key bindings, outlined buttons and
//! keycaps. Lines and states are drawn in code; the only images are the
//! two small arrows.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Button, Slider, SliderRange, SliderThumb, SliderValue, TrackClick},
};

use super::{
    focus::Focusable,
    look::{Look, Part},
};
use crate::ui::theme::{UiAssets, color, metric};

/// Height of a row of options.
pub const ROW_HEIGHT: f32 = 41.0;
/// Width of every control, so their values share an edge.
pub const CONTROL_WIDTH: f32 = 192.0;
/// Height of a stepper, a field or a footer button's smaller kin.
pub const CONTROL_HEIGHT: f32 = 28.0;
/// A row's label and control stand this far inside its ends.
const ROW_INSET: f32 = 6.0;
const CHECK: f32 = 18.0;
const SLIDER_WIDTH: f32 = 137.0;
const SLIDER_HEIGHT: f32 = 20.0;
const THUMB: Vec2 = Vec2::new(4.0, 12.0);

/// The filled part of a slider's rail.
#[derive(Component, Debug, Clone, Copy)]
pub struct SliderFill;

/// A section's caption with a rule running to the end of its column.
pub fn caption(ui: &UiAssets, text: &str) -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: px(20),
            margin: UiRect::bottom(px(6)),
            align_items: AlignItems::Center,
            column_gap: px(10),
            ..default()
        },
        children![
            (
                Text::new(text.to_uppercase()),
                ui.semibold(metric::TEXT_CAPTION),
                TextColor(color::STEEL),
            ),
            (
                Node {
                    flex_grow: 1.0,
                    height: px(metric::HAIRLINE),
                    ..default()
                },
                BackgroundColor(color::GUNMETAL_600),
            ),
        ],
    )
}

/// A row: its label on the left; spawn its control as its last child.
pub fn option_row(ui: &UiAssets, label: &str, order: i32) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        Look::OptionRow,
        Focusable {
            layer: super::focus::layer::PAGE,
            order,
        },
        Node {
            width: percent(100),
            height: px(ROW_HEIGHT),
            padding: UiRect::horizontal(px(ROW_INSET)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        children![(
            Part::Label,
            Text::new(label.to_uppercase()),
            ui.semibold(metric::TEXT_OPTION),
            TextColor(color::BONE),
        )],
    )
}

fn arrow(ui: &UiAssets, back: bool) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        Look::Button,
        Node {
            width: px(CONTROL_HEIGHT),
            height: px(CONTROL_HEIGHT),
            border: UiRect::all(px(metric::HAIRLINE)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(color::GUNMETAL_900),
        BorderColor::all(color::GUNMETAL_600),
        children![(
            Part::Icon,
            Node {
                width: px(16),
                height: px(16),
                ..default()
            },
            ImageNode {
                image: ui.chevron_right.clone(),
                flip_x: back,
                color: color::BONE,
                ..default()
            },
        )],
    )
}

/// `‹ value ›` for a short list: `previous` and `next` go on the arrows,
/// `value` on the text between them.
pub fn stepper(
    ui: &UiAssets,
    previous: impl Bundle,
    value: impl Bundle,
    next: impl Bundle,
) -> impl Bundle {
    (
        Node {
            width: px(CONTROL_WIDTH),
            height: px(CONTROL_HEIGHT),
            align_items: AlignItems::Center,
            ..default()
        },
        children![
            (arrow(ui, true), previous),
            (
                Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                children![(
                    Text::new(""),
                    ui.regular(metric::TEXT_OPTION),
                    TextColor(color::BONE),
                    value,
                )],
            ),
            (arrow(ui, false), next),
        ],
    )
}

/// One stroke of the tick, by its centre, length and turn.
fn tick_stroke(centre: Vec2, length: f32, degrees: f32) -> impl Bundle {
    let thickness = 1.6;
    (
        Node {
            position_type: PositionType::Absolute,
            left: px(centre.x - length / 2.0),
            top: px(centre.y - thickness / 2.0),
            width: px(length),
            height: px(thickness),
            ..default()
        },
        UiTransform {
            rotation: Rot2::degrees(degrees),
            ..UiTransform::IDENTITY
        },
        BackgroundColor(color::HOT),
    )
}

/// A square box; `mark` goes on the tick inside, which the owner shows
/// and hides.
pub fn checkbox(mark: impl Bundle) -> impl Bundle {
    (
        Node {
            width: px(CHECK),
            height: px(CHECK),
            border: UiRect::all(px(metric::HAIRLINE)),
            ..default()
        },
        BackgroundColor(color::GUNMETAL_900.with_alpha(0.6)),
        BorderColor::all(color::BONE.with_alpha(0.85)),
        children![(
            Node {
                position_type: PositionType::Absolute,
                left: px(-metric::HAIRLINE),
                top: px(-metric::HAIRLINE),
                width: px(CHECK),
                height: px(CHECK),
                ..default()
            },
            Visibility::Hidden,
            mark,
            children![
                tick_stroke(Vec2::new(6.1, 10.9), 5.4, 45.0),
                tick_stroke(Vec2::new(10.9, 8.9), 10.4, -52.0),
            ],
        )],
    )
}

/// A rail with a thumb, and the value in figures at the row's edge.
/// `slider` goes on the part that is dragged (give it the observer of
/// `ValueChange<f32>`), `value` on the figures.
pub fn slider(
    ui: &UiAssets,
    range: (f32, f32),
    slider: impl Bundle,
    value: impl Bundle,
) -> impl Bundle {
    (
        Node {
            width: px(CONTROL_WIDTH),
            height: px(CONTROL_HEIGHT),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        children![
            (
                Slider {
                    track_click: TrackClick::Snap,
                    ..default()
                },
                SliderRange::new(range.0, range.1),
                SliderValue(range.0),
                Hovered::default(),
                Node {
                    width: px(SLIDER_WIDTH),
                    height: px(SLIDER_HEIGHT),
                    align_items: AlignItems::Center,
                    ..default()
                },
                slider,
                children![
                    (
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0),
                            top: px(SLIDER_HEIGHT / 2.0 - 1.0),
                            width: percent(100),
                            height: px(2),
                            ..default()
                        },
                        BackgroundColor(color::GUNMETAL_500),
                    ),
                    (
                        SliderFill,
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0),
                            top: px(SLIDER_HEIGHT / 2.0 - 1.0),
                            width: px(0),
                            height: px(2),
                            ..default()
                        },
                        BackgroundColor(color::BONE),
                    ),
                    (
                        SliderThumb,
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0),
                            top: px((SLIDER_HEIGHT - THUMB.y) / 2.0),
                            width: px(THUMB.x),
                            height: px(THUMB.y),
                            ..default()
                        },
                        BackgroundColor(color::HOT),
                    ),
                ],
            ),
            (
                Text::new(""),
                ui.regular(metric::TEXT_OPTION),
                TextColor(color::BONE),
                value,
            ),
        ],
    )
}

/// A slider whose value changed.
type MovedSlider = (With<Slider>, Changed<SliderValue>);
/// The parts of a slider that move with its value.
type SliderPart = Or<(With<SliderThumb>, With<SliderFill>)>;

/// Puts each slider's thumb and fill where its value is.
pub(super) fn place_thumbs(
    sliders: Query<(&SliderValue, &SliderRange, &Children), MovedSlider>,
    mut parts: Query<(&mut Node, Has<SliderThumb>), SliderPart>,
) {
    for (value, range, children) in &sliders {
        let travel = range.thumb_position(value.0) * (SLIDER_WIDTH - THUMB.x);
        for child in children.iter() {
            let Ok((mut node, thumb)) = parts.get_mut(child) else {
                continue;
            };
            if thumb {
                node.left = px(travel);
            } else {
                node.width = px(travel);
            }
        }
    }
}

/// A box with a value in it: a list's current choice (with a caret) or a
/// key binding. `tag` goes on the box, `value` on its text.
pub fn field(ui: &UiAssets, list: bool, tag: impl Bundle, value: impl Bundle) -> impl Bundle {
    (
        Node {
            width: px(CONTROL_WIDTH),
            height: px(CONTROL_HEIGHT),
            border: UiRect::all(px(metric::HAIRLINE)),
            padding: UiRect::horizontal(px(9)),
            align_items: AlignItems::Center,
            justify_content: if list {
                JustifyContent::SpaceBetween
            } else {
                JustifyContent::Center
            },
            ..default()
        },
        BackgroundColor(color::GUNMETAL_800),
        BorderColor::all(color::GUNMETAL_600),
        tag,
        children![
            (
                Text::new(""),
                if list {
                    ui.regular(metric::TEXT_OPTION)
                } else {
                    ui.semibold(metric::TEXT_KEYCAP + 1.0)
                },
                TextColor(color::BONE),
                value,
            ),
            (
                Node {
                    width: px(10),
                    height: px(6),
                    display: if list { Display::Flex } else { Display::None },
                    ..default()
                },
                ImageNode {
                    image: ui.caret_down.clone(),
                    color: color::STEEL,
                    ..default()
                },
            ),
        ],
    )
}

/// An outlined key name.
pub fn keycap(ui: &UiAssets, key: &str, edge: Color, text: Color) -> impl Bundle {
    (
        Node {
            min_width: px(22),
            height: px(22),
            border: UiRect::all(px(metric::HAIRLINE)),
            padding: UiRect::horizontal(px(5)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BorderColor::all(edge),
        children![(
            Text::new(key.to_uppercase()),
            ui.semibold(metric::TEXT_KEYCAP),
            TextColor(text),
        )],
    )
}

/// An outlined button with a centred label, in a layer at a place in its
/// order.
pub fn button(
    ui: &UiAssets,
    label: &str,
    width: f32,
    layer: u8,
    order: i32,
) -> impl Bundle + use<> {
    (
        Button,
        Hovered::default(),
        Look::Button,
        Focusable { layer, order },
        Node {
            width: px(width),
            height: px(32),
            border: UiRect::all(px(metric::HAIRLINE)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(color::GUNMETAL_900.with_alpha(0.9)),
        BorderColor::all(color::GUNMETAL_600),
        children![(
            Part::Label,
            Text::new(label.to_uppercase()),
            ui.semibold(metric::TEXT_OPTION),
            TextColor(color::BONE),
        )],
    )
}
