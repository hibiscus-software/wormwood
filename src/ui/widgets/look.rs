/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How every control looks in each of its states. One system decides, so
//! a state reads the same on every screen: flat fills, square edges, one
//! amber accent for what is current (`docs/ui/WORMWOOD_UI_V3.md`,
//! "Visual language").

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::{InteractionDisabled, Pressed},
};

use super::focus::{Focusable, MenuFocus};
use crate::ui::theme::color;

/// The kind of control, which sets how its states are drawn.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// A line of the pause list: an amber stroke and a tint when current.
    PauseRow,
    /// A row of a settings page.
    OptionRow,
    /// An outlined button: footers, confirmations, stepper arrows.
    Button,
    /// A tab of the settings header.
    Tab,
    /// A line of an open list.
    Item,
    /// Text that can be chosen: Back beside its keycap.
    Link,
}

/// Its label turns red when it is the current control: it destroys
/// something.
#[derive(Component, Debug, Clone, Copy)]
pub struct Danger;

/// The screen's main action: a brighter edge at rest.
#[derive(Component, Debug, Clone, Copy)]
pub struct Primary;

/// The one of its kind that is in effect: the open tab, the list's value.
#[derive(Component, Debug, Clone, Copy)]
pub struct Selected;

/// The parts of a control that change with its state. Direct children of
/// the control.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Label,
    Icon,
    /// Shown only on the current control.
    Mark,
}

type Styled<'a> = (
    Entity,
    &'a Look,
    Option<&'a Hovered>,
    (
        Has<Pressed>,
        Has<InteractionDisabled>,
        Has<Selected>,
        Has<Danger>,
        Has<Primary>,
        Has<Focusable>,
    ),
    &'a mut BackgroundColor,
    &'a mut BorderColor,
    &'a Children,
);

type Parts<'a> = (
    &'a Part,
    Option<&'a mut TextColor>,
    Option<&'a mut ImageNode>,
    Option<&'a mut Visibility>,
);

pub(super) fn style(focus: Res<MenuFocus>, mut controls: Query<Styled>, mut parts: Query<Parts>) {
    for (entity, look, hovered, flags, mut fill, mut border, children) in &mut controls {
        let (pressed, disabled, selected, danger, primary, focusable) = flags;
        // A control the focus can be on is current when it has it; the
        // others (arrows, tabs) when the pointer is on them.
        let hot = !disabled
            && if focusable {
                focus.0 == Some(entity)
            } else {
                hovered.is_some_and(Hovered::get)
            };
        let warn = if danger { color::EMPTY } else { color::HOT };
        let (bg, line, text) = match look {
            Look::PauseRow => (
                Color::NONE,
                Color::NONE,
                if hot {
                    warn
                } else {
                    color::BONE.with_alpha(0.86)
                },
            ),
            Look::OptionRow => {
                if disabled {
                    (Color::NONE, Color::NONE, color::GUNMETAL_500)
                } else if hot {
                    (
                        color::GUNMETAL_700.with_alpha(0.45),
                        Color::NONE,
                        color::HOT,
                    )
                } else {
                    (Color::NONE, Color::NONE, color::BONE)
                }
            }
            Look::Button => {
                if disabled {
                    (
                        color::GUNMETAL_900.with_alpha(0.5),
                        color::GUNMETAL_700,
                        color::GUNMETAL_500,
                    )
                } else if pressed {
                    (color::GUNMETAL_800, color::AMBER, color::AMBER)
                } else if hot {
                    (
                        color::GUNMETAL_700,
                        if danger { color::EMPTY } else { color::BONE },
                        warn,
                    )
                } else {
                    (
                        color::GUNMETAL_900.with_alpha(0.9),
                        if primary {
                            color::STEEL
                        } else {
                            color::GUNMETAL_600
                        },
                        color::BONE,
                    )
                }
            }
            Look::Tab => {
                if selected {
                    (Color::NONE, color::AMBER, color::HOT)
                } else if hot {
                    (Color::NONE, Color::NONE, color::BONE)
                } else {
                    (Color::NONE, Color::NONE, color::STEEL)
                }
            }
            Look::Item => {
                let text = if selected { color::AMBER } else { color::BONE };
                if hot {
                    (
                        color::GUNMETAL_700,
                        Color::NONE,
                        if selected { text } else { color::HOT },
                    )
                } else {
                    (Color::NONE, Color::NONE, text)
                }
            }
            Look::Link => (
                Color::NONE,
                Color::NONE,
                if hot { color::HOT } else { color::BONE },
            ),
        };
        fill.set_if_neq(BackgroundColor(bg));
        let line = BorderColor::all(line);
        if *border != line {
            *border = line;
        }
        for child in children.iter() {
            let Ok((part, label, icon, mark)) = parts.get_mut(child) else {
                continue;
            };
            match part {
                Part::Label => {
                    if let Some(mut label) = label {
                        label.set_if_neq(TextColor(text));
                    }
                }
                Part::Icon => {
                    if let Some(mut icon) = icon
                        && icon.color != text
                    {
                        icon.color = text;
                    }
                }
                Part::Mark => {
                    if let Some(mut mark) = mark {
                        mark.set_if_neq(if hot {
                            Visibility::Inherited
                        } else {
                            Visibility::Hidden
                        });
                    }
                }
            }
        }
    }
}
