/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The item menu: what can be done with the item under a right click, in
//! the order the inventory lists it (`inventory::actions`), and the one
//! question the screen asks before doing something: whether to drop a
//! pack with things in it.
//!
//! What cannot be done now is still listed, greyed, with the reason. The
//! parts that can be taken off a weapon are a list of their own, behind
//! "Remove part". Drop
//! is set apart at the bottom, in rust red. Up, Down and Enter work the
//! list; a click outside puts it away.

use std::collections::HashMap;

use bevy::prelude::*;

use super::{
    GearInput,
    canvas::{Painter, hex},
    hand::text_width,
    layout::inside,
};
use crate::inventory::{
    actions::{Action, ActionId, actions},
    instance::ItemId,
    placement::Plan,
    storage::View,
};

pub const BRIGHT: Color = hex(0xf1efe6);
pub const TEXT: Color = hex(0xdbdcd3);
pub const MUTED: Color = hex(0xa1a9a7);
pub const DANGER: Color = hex(0xdf8167);
pub const AMBER: Color = hex(0xcfaa5a);
const WIDTH: f32 = 204.0;
const ROW: f32 = 35.0;
/// Drop's row: taller, under a line.
const WARN_ROW: f32 = 38.0;
const WARN_GAP: f32 = 3.0;
const PAD: f32 = 4.0;
/// The confirmation's window.
const CONFIRM_WIDTH: f32 = 422.0;
const BUTTON: f32 = 35.0;

/// The glyphs of the screen, by name (`tools/ui/gen_ui_textures.py`).
pub type Icons = HashMap<&'static str, Handle<Image>>;

pub const ICON_NAMES: [&str; 14] = [
    "inspect", "open", "equip", "pose", "take", "pack", "pocket", "use", "bind", "drop", "close",
    "reset", "rotate", "zoom",
];

pub fn icon_of(action: ActionId) -> &'static str {
    match action {
        ActionId::Inspect => "inspect",
        ActionId::Open => "open",
        ActionId::Equip => "equip",
        ActionId::Pose => "pose",
        ActionId::Take => "take",
        ActionId::ToPack => "pack",
        ActionId::ToPockets => "pocket",
        ActionId::Use => "use",
        ActionId::Shortcut => "bind",
        ActionId::Drop | ActionId::PutDown => "drop",
        ActionId::Carry | ActionId::RemovePart(_) => "take",
        ActionId::Parts => "open",
        ActionId::State(..) => "pose",
    }
}

/// An open menu.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub id: ItemId,
    /// Its top left corner.
    at: Vec2,
    /// The row the keys or the pointer are on, among those that can be
    /// chosen.
    lit: Option<usize>,
    /// It shows the parts that can be taken off, not the actions.
    parts: bool,
}

/// The rows of a menu. W2: replaced by the Modding screen; until then
/// the parts that can come off are a second list behind their heading,
/// which leads to it and back.
fn listed(view: &View, id: ItemId, parts: bool) -> Vec<Action> {
    actions(view, id)
        .into_iter()
        .filter(|action| match action.id {
            ActionId::RemovePart(_) => parts,
            ActionId::Parts => true,
            _ => !parts,
        })
        .collect()
}

/// The question before a pack with things in it is dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirm {
    pub id: ItemId,
    /// The move that asked, if it was a drag and not the menu.
    pub plan: Option<Plan>,
}

/// What the menu or the question settled on.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    Nothing,
    /// Something was pressed that the menu took for itself.
    Swallowed,
    Action(ItemId, ActionId),
}

fn row_height(action: &Action) -> f32 {
    if action.id == ActionId::Drop {
        WARN_ROW + WARN_GAP
    } else {
        ROW
    }
}

fn height(list: &[Action]) -> f32 {
    PAD * 2.0 + list.iter().map(row_height).sum::<f32>()
}

/// Each action's row on the screen.
fn rows(menu: &Menu, list: &[Action]) -> Vec<[f32; 4]> {
    let mut y = menu.at.y + PAD;
    list.iter()
        .map(|action| {
            let h = row_height(action);
            let top = y
                + (h - if action.id == ActionId::Drop {
                    WARN_ROW
                } else {
                    ROW
                });
            y += h;
            [menu.at.x + PAD, top, WIDTH - PAD * 2.0, y - top]
        })
        .collect()
}

impl Menu {
    /// Opens by the pointer, turned inward near an edge of the screen.
    pub fn open(view: &View, id: ItemId, pointer: Vec2) -> Option<Self> {
        let list = listed(view, id, false);
        if list.is_empty() {
            return None;
        }
        let h = height(&list);
        let left = if pointer.x + 8.0 + WIDTH > 1908.0 {
            pointer.x - WIDTH - 8.0
        } else {
            pointer.x + 8.0
        };
        Some(Self {
            id,
            at: Vec2::new(
                left.clamp(12.0, 1908.0 - WIDTH),
                (pointer.y - 7.0).clamp(12.0, (1068.0 - h).max(12.0)),
            ),
            lit: None,
            parts: false,
        })
    }

    /// Works the menu for a frame.
    pub fn act(&mut self, view: &View, input: &GearInput) -> (Chosen, bool) {
        let list = listed(view, self.id, self.parts);
        if list.is_empty() {
            return (Chosen::Nothing, false);
        }
        let open: Vec<usize> = (0..list.len())
            .filter(|index| list[*index].blocked.is_none())
            .collect();
        let rows = rows(self, &list);
        let under = input
            .pointer
            .and_then(|at| rows.iter().position(|row| inside(*row, at)));
        if let Some(index) = under
            && let Some(place) = open.iter().position(|other| *other == index)
        {
            self.lit = Some(place);
        }
        if !open.is_empty() {
            let last = open.len() - 1;
            if input.down {
                self.lit = Some(self.lit.map_or(0, |lit| (lit + 1) % open.len()));
            }
            if input.up {
                self.lit = Some(self.lit.map_or(last, |lit| (lit + last) % open.len()));
            }
        }
        let lit = self.lit.and_then(|lit| open.get(lit).copied());
        let pressed = under.filter(|index| input.left_pressed && list[*index].blocked.is_none());
        let chosen = lit.filter(|_| input.accept).or(pressed);
        if chosen.is_some_and(|index| list[index].id == ActionId::Parts) {
            // Into the list of parts, or back out of it.
            self.parts = !self.parts;
            self.lit = None;
            return (Chosen::Swallowed, true);
        }
        if input.accept
            && let Some(index) = lit
        {
            return (Chosen::Action(self.id, list[index].id), false);
        }
        if input.left_pressed {
            return match under.filter(|index| list[*index].blocked.is_none()) {
                Some(index) => (Chosen::Action(self.id, list[index].id), false),
                // On a row that cannot be done the menu stays; anywhere
                // else it goes.
                None => (Chosen::Swallowed, under.is_some()),
            };
        }
        (Chosen::Nothing, true)
    }

    pub fn paint(&self, p: &mut Painter, view: &View, icons: &Icons) {
        let list = listed(view, self.id, self.parts);
        let open: Vec<usize> = (0..list.len())
            .filter(|index| list[*index].blocked.is_none())
            .collect();
        let lit = self.lit.and_then(|lit| open.get(lit).copied());
        let h = height(&list);
        p.rect(
            self.at.x - 2.0,
            self.at.y + 4.0,
            WIDTH + 4.0,
            h + 4.0,
            hex(0x000000),
            0.3,
        );
        p.rect(self.at.x, self.at.y, WIDTH, h, hex(0x151919), 0.98);
        p.outline(self.at.x, self.at.y, WIDTH, h, hex(0x565c59), 1.0);
        for (index, (action, [x, y, w, h])) in list.iter().zip(rows(self, &list)).enumerate() {
            let warn = action.id == ActionId::Drop;
            if warn {
                p.rect(x, y - 1.0, w, 1.0, hex(0x3e4442), 1.0);
            }
            let here = lit == Some(index);
            if here {
                let (fill, edge) = if warn {
                    (hex(0x492f28), DANGER)
                } else {
                    (hex(0x333936), AMBER)
                };
                p.rect(x, y, w, h, fill, 1.0);
                p.rect(x, y, 2.0, h, edge, 1.0);
            }
            let (ink, glyph) = if action.blocked.is_some() {
                (hex(0x7b8281), hex(0x7b8281))
            } else if warn {
                (DANGER, DANGER)
            } else if here {
                (BRIGHT, hex(0xb2b9b5))
            } else {
                (TEXT, hex(0xb2b9b5))
            };
            if let Some(icon) = icons.get(icon_of(action.id)) {
                p.icon(
                    [x + 12.0, y + (h - 17.0) * 0.5, 17.0, 17.0],
                    icon.clone(),
                    glyph,
                );
            }
            let base = y + h * 0.5 + 5.0;
            p.text(x + 40.0, base, action.label.clone(), 15.0, ink);
            if let Some(reason) = action.blocked {
                p.light_end(x + w - 12.0, base, reason, 13.0, MUTED);
            }
            if action.id == ActionId::Parts {
                let way = if self.parts { "<" } else { ">" };
                p.light_end(x + w - 12.0, base, way, 15.0, MUTED);
            }
        }
    }
}

/// A button of a window: its rectangle, and whether the pointer is on it.
pub fn button(
    p: &mut Painter,
    at: [f32; 4],
    label: &str,
    icon: Option<&Handle<Image>>,
    warn: bool,
    blocked: bool,
    pointer: Option<Vec2>,
) {
    let [x, y, w, h] = at;
    let over = !blocked && pointer.is_some_and(|pointer| inside(at, pointer));
    let (fill, edge, ink) = match (warn, over) {
        (false, false) => (hex(0x242929), hex(0x49514f), TEXT),
        (false, true) => (hex(0x333936), hex(0x49514f), BRIGHT),
        (true, false) => (hex(0x2c2220), hex(0x67463c), DANGER),
        (true, true) => (hex(0x492f28), hex(0x67463c), hex(0xffd7c4)),
    };
    let ink = if blocked { hex(0x7b8281) } else { ink };
    p.rect(x, y, w, h, fill, 1.0);
    p.outline(x, y, w, h, edge, 1.0);
    if over {
        p.rect(x, y, 2.0, h, if warn { DANGER } else { AMBER }, 1.0);
    }
    let text_w = text_width(label, 15.0) * 0.92;
    let whole = text_w + if icon.is_some() { 24.0 } else { 0.0 };
    let mut from = x + (w - whole) * 0.5;
    if let Some(icon) = icon {
        p.icon([from, y + (h - 16.0) * 0.5, 16.0, 16.0], icon.clone(), ink);
        from += 24.0;
    }
    p.text(from, y + h * 0.5 + 5.0, label, 15.0, ink);
}

/// How wide a window's button is for its label.
pub fn button_width(label: &str, icon: bool) -> f32 {
    (text_width(label, 15.0) * 0.92 + if icon { 24.0 } else { 0.0 } + 26.0).max(100.0)
}

/// Breaks a paragraph into lines no wider than `room`.
pub fn wrap(text: &str, size: f32, room: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("there is always a line");
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        // Mixed case in the regular weight runs narrower than capitals.
        if text_width(&longer, size) * 0.84 > room && !line.is_empty() {
            lines.push(word.to_owned());
        } else {
            *line = longer;
        }
    }
    lines
}

impl Confirm {
    fn text(&self, view: &View) -> (String, Vec<String>) {
        let label = view
            .items
            .get(self.id)
            .map_or("", |item| view.defs.get(item.def).label.as_str());
        let inside = view.items.inside(self.id).count();
        let others = match &self.plan {
            Some(Plan::Moves { moves, .. }) => moves.len().saturating_sub(1),
            _ => 0,
        };
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let mut body = format!(
            "{inside} item{} inside will stay in the backpack on the ground.",
            plural(inside)
        );
        if others > 0 {
            body += &format!(
                " You will also drop {others} selected item{}.",
                plural(others)
            );
        }
        (
            format!("Drop {label} backpack?"),
            wrap(&body, 16.0, CONFIRM_WIDTH - 42.0),
        )
    }

    /// The window, and its Cancel and Drop buttons.
    fn rects(&self, lines: usize) -> ([f32; 4], [f32; 4], [f32; 4]) {
        let details = 21.0 + 23.0 + 7.0 + lines as f32 * 22.0 + 21.0;
        let h = details + 1.0 + 12.0 + BUTTON + 12.0;
        let (x, y) = (
            ((1920.0 - CONFIRM_WIDTH) * 0.5).round(),
            ((1080.0 - h) * 0.5).round(),
        );
        let drop_w = button_width("Drop", true);
        let cancel_w = button_width("Cancel", false);
        let by = y + details + 1.0 + 12.0;
        let drop = [x + CONFIRM_WIDTH - 15.0 - drop_w, by, drop_w, BUTTON];
        let cancel = [drop[0] - 8.0 - cancel_w, by, cancel_w, BUTTON];
        ([x, y, CONFIRM_WIDTH, h], cancel, drop)
    }

    /// Works the question for a frame: `Some(true)` to drop, `Some(false)`
    /// to leave it.
    pub fn act(&self, view: &View, input: &GearInput) -> Option<bool> {
        let (_, lines) = self.text(view);
        let (_, cancel, drop) = self.rects(lines.len());
        let pointer = input.pointer?;
        if !input.left_pressed {
            return None;
        }
        if inside(drop, pointer) {
            Some(true)
        } else if inside(cancel, pointer) {
            Some(false)
        } else {
            None
        }
    }

    pub fn paint(&self, p: &mut Painter, view: &View, icons: &Icons, pointer: Option<Vec2>) {
        let (title, lines) = self.text(view);
        let ([x, y, w, h], cancel, drop) = self.rects(lines.len());
        p.rect(-2000.0, -1000.0, 5920.0, 3080.0, hex(0x050606), 0.52);
        p.rect(x - 4.0, y + 8.0, w + 8.0, h + 6.0, hex(0x000000), 0.35);
        p.rect(x, y, w, h, hex(0x121617), 1.0);
        p.outline(x, y, w, h, hex(0x59605e), 1.0);
        p.text(x + 21.0, y + 21.0 + 18.0, title, 19.0, BRIGHT);
        for (index, line) in lines.iter().enumerate() {
            let base = y + 21.0 + 23.0 + 7.0 + 16.0 + index as f32 * 22.0;
            p.light(x + 21.0, base, line.clone(), 16.0, hex(0xc2c6c0));
        }
        let bar = cancel[1] - 12.0;
        p.rect(x + 1.0, bar, w - 2.0, y + h - bar - 1.0, hex(0x1a1f20), 1.0);
        p.rect(x + 1.0, bar - 1.0, w - 2.0, 1.0, hex(0x434a49), 1.0);
        button(p, cancel, "Cancel", None, false, false, pointer);
        button(p, drop, "Drop", icons.get("drop"), true, false, pointer);
    }
}

/// The line that says what the item under the pointer is.
pub fn tip(p: &mut Painter, text: &str, pointer: Vec2) {
    let w = text_width(text, 15.0) * 0.88 + 22.0;
    let x = (pointer.x + 18.0).min(1908.0 - w);
    let y = (pointer.y + 17.0).min(1068.0 - 32.0);
    p.rect(x, y + 3.0, w, 32.0, hex(0x000000), 0.3);
    p.rect(x, y, w, 32.0, hex(0x141819), 0.98);
    p.outline(x, y, w, 32.0, hex(0x434a49), 1.0);
    p.light(x + 11.0, y + 21.0, text, 15.0, BRIGHT);
}
