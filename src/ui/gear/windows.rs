/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Contents windows: what is inside a pack within reach, in a window that
//! stays open beside the other grids. Several may be open; the one last
//! touched is on top. A window is moved by its title bar, and its grids
//! are grids like any other: things are dragged in, out and between them.
//!
//! A window closes by its cross, by Esc once nothing else is in the way,
//! and when its pack goes out of reach.

use bevy::prelude::*;

use super::{
    canvas::{Painter, hex},
    layout::{self, BAND_GAP, Bay, CELL, Frame, Geometry, Tile, TileKind, TileLook, inside},
    menu::{self, Icons},
    thumbs::Thumbs,
};
use crate::inventory::{
    actions::{ActionId, actions},
    instance::ItemId,
    storage::{Grid, View},
};

const TITLE: f32 = 46.0;
const SUMMARY: f32 = 48.0;
const PAD: f32 = 18.0;
const FOOT: f32 = 60.0;
const BUTTON: f32 = 35.0;
const MIN_WIDTH: f32 = 330.0;
/// Where the first window opens, and how far each next one is set off.
const FIRST_AT: Vec2 = Vec2::new(137.0, 160.0);
const CASCADE: f32 = 28.0;
/// The panel, which windows stay inside.
const PANEL: [f32; 4] = [114.0, 62.0, 1692.0, 956.0];
/// What a window offers of its pack, in the menu's order.
const OFFERED: [ActionId; 3] = [ActionId::Inspect, ActionId::Equip, ActionId::Drop];

/// An open window: the pack it shows and where its corner is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bag {
    pub id: ItemId,
    pub at: Vec2,
}

/// Opens a pack's window, or brings it to the front.
pub fn open(bags: &mut Vec<Bag>, id: ItemId) {
    if let Some(index) = bags.iter().position(|bag| bag.id == id) {
        let bag = bags.remove(index);
        bags.push(bag);
        return;
    }
    let step = (bags.len() % 6) as f32 * CASCADE;
    bags.push(Bag {
        id,
        at: FIRST_AT + Vec2::splat(step),
    });
}

/// Keeps a window's corner where the whole window is on the panel.
pub fn keep_in(at: Vec2, size: Vec2) -> Vec2 {
    Vec2::new(
        at.x.clamp(PANEL[0], (PANEL[0] + PANEL[2] - size.x).max(PANEL[0])),
        at.y.clamp(PANEL[1], (PANEL[1] + PANEL[3] - size.y).max(PANEL[1])),
    )
    .round()
}

fn grid_size(bands: &[Vec<(u8, u8)>]) -> Vec2 {
    let mut size = Vec2::ZERO;
    for row in bands {
        let cols: f32 = row.iter().map(|(w, _)| f32::from(*w)).sum();
        let rows = f32::from(row.iter().map(|(_, h)| *h).max().unwrap_or(0));
        size.x = size
            .x
            .max(cols * CELL + BAND_GAP * (row.len() as f32 - 1.0));
        size.y += rows * CELL + BAND_GAP;
    }
    size.y = (size.y - BAND_GAP).max(0.0);
    size
}

/// Works out where each open window and what is in it are, front last,
/// and adds them to what was drawn.
pub fn place(view: &View, bags: &mut [Bag], geometry: &mut Geometry) {
    for bag in bags {
        let Some(item) = view.items.get(bag.id) else {
            continue;
        };
        let def = view.defs.get(item.def);
        let grid = grid_size(&def.storage);
        let size = Vec2::new(
            (grid.x + PAD * 2.0).max(MIN_WIDTH),
            TITLE + SUMMARY + grid.y + PAD + FOOT,
        );
        bag.at = keep_in(bag.at, size);
        let (x, y) = (bag.at.x, bag.at.y);

        let mut top = y + TITLE + SUMMARY;
        let mut compartment = 0;
        for row in &def.storage {
            let mut left = x + PAD;
            for &(cols, rows) in row {
                geometry.bays.push(Bay {
                    grid: Grid::Pack {
                        item: bag.id,
                        compartment,
                    },
                    x: left,
                    y: top,
                    cell: CELL,
                    cols,
                    rows,
                    clip: None,
                    window: Some(bag.id),
                });
                compartment += 1;
                left += f32::from(cols) * CELL + BAND_GAP;
            }
            let rows = f32::from(row.iter().map(|(_, h)| *h).max().unwrap_or(0));
            top += rows * CELL + BAND_GAP;
        }
        let bays: Vec<Bay> = geometry
            .bays
            .iter()
            .filter(|bay| bay.window == Some(bag.id))
            .copied()
            .collect();
        for bay in bays {
            for (id, (cx, cy, w, h)) in view.in_grid(bay.grid) {
                geometry.tiles.push(Tile {
                    id,
                    at: [
                        bay.x + f32::from(cx) * CELL,
                        bay.y + f32::from(cy) * CELL,
                        f32::from(w) * CELL,
                        f32::from(h) * CELL,
                    ],
                    clip: None,
                    kind: TileKind::Cell,
                    window: Some(bag.id),
                });
            }
        }

        let mut buttons = Vec::new();
        let mut left = x + 15.0;
        let by = y + size.y - FOOT + 13.0;
        for action in actions(view, bag.id) {
            if !OFFERED.contains(&action.id) {
                continue;
            }
            let w = menu::button_width(&action.label, true);
            buttons.push((action.id, [left, by, w, BUTTON], action.blocked.is_some()));
            left += w + 8.0;
        }
        geometry.frames.push(Frame {
            id: bag.id,
            at: [x, y, size.x, size.y],
            title: [x, y, size.x - 45.0, TITLE],
            close: [x + size.x - 45.0, y + 1.0, 44.0, TITLE - 1.0],
            buttons,
        });
    }
}

/// Paints the windows, back to front, each with what is in it.
pub fn paint(
    p: &mut Painter,
    view: &View,
    thumbs: &Thumbs,
    icons: &Icons,
    geometry: &Geometry,
    pointer: Option<Vec2>,
    look: impl Fn(&Tile) -> TileLook,
) {
    // The pointer is on the front window under it and no other.
    let front = pointer.and_then(|at| geometry.window_at(at));
    for frame in &geometry.frames {
        let Some(item) = view.items.get(frame.id) else {
            continue;
        };
        let def = view.defs.get(item.def);
        let pointer = pointer.filter(|_| front == Some(frame.id));
        let [x, y, w, h] = frame.at;
        p.unclip();
        p.rect(x - 4.0, y + 8.0, w + 8.0, h + 6.0, hex(0x000000), 0.35);
        p.rect(x, y, w, h, hex(0x121617), 0.98);
        p.rect(x + 1.0, y + 1.0, w - 2.0, TITLE - 1.0, hex(0x1a1f20), 1.0);
        p.rect(x + 1.0, y + TITLE, w - 2.0, 1.0, hex(0x434a49), 1.0);
        p.outline(x, y, w, h, hex(0x59605e), 1.0);
        p.text(
            x + 16.0,
            y + 30.0,
            def.label.to_uppercase(),
            19.0,
            layout::WHITE,
        );
        p.end(x + w - 61.0, y + 28.0, "CONTENTS", 13.0, layout::GREY);
        let [cx, cy, cw, ch] = frame.close;
        let over = pointer.is_some_and(|at| inside(frame.close, at));
        if over {
            p.rect(cx, cy, cw, ch, hex(0x333936), 1.0);
        }
        p.rect(cx, cy, 1.0, ch, hex(0x434a49), 1.0);
        if let Some(icon) = icons.get("close") {
            let ink = if over { layout::WHITE } else { layout::BONE };
            p.icon(
                [cx + (cw - 16.0) * 0.5, cy + (ch - 16.0) * 0.5, 16.0, 16.0],
                icon.clone(),
                ink,
            );
        }

        // Which pack this is and where, then what it holds.
        let place = if view.worn() == Some(frame.id) {
            "Worn"
        } else if view.ground.contains(frame.id) {
            "Ground"
        } else {
            "Carried"
        };
        let which = match def.finish_name(item.finish) {
            Some(finish) => format!("{finish}  /  {place}"),
            None => place.to_owned(),
        };
        let base = y + TITLE + 30.0;
        p.text(x + PAD, base, which, 15.0, layout::WHITE);
        let held: u32 = view
            .zones(Some(frame.id))
            .into_iter()
            .map(|grid| view.used(grid))
            .sum();
        let weight = view.items.loaded_weight(view.defs, frame.id);
        p.light_end(
            x + w - PAD,
            base,
            format!("{held} / {} cells   ·   {weight:.2} kg", def.capacity()),
            14.0,
            layout::GREY,
        );

        for bay in geometry.bays.iter().filter(|b| b.window == Some(frame.id)) {
            layout::compartment(p, bay.x, bay.y, bay.cols, bay.rows, bay.cell);
        }
        for tile in geometry.tiles.iter().filter(|t| t.window == Some(frame.id)) {
            layout::tile(p, view, thumbs, tile, look(tile));
        }
        p.unclip();

        let bar = y + h - FOOT;
        p.rect(x + 1.0, bar, w - 2.0, FOOT - 1.0, hex(0x1a1f20), 1.0);
        p.rect(x + 1.0, bar, w - 2.0, 1.0, hex(0x434a49), 1.0);
        let list = actions(view, frame.id);
        for (id, at, blocked) in &frame.buttons {
            let Some(action) = list.iter().find(|action| action.id == *id) else {
                continue;
            };
            menu::button(
                p,
                *at,
                &action.label,
                icons.get(menu::icon_of(*id)),
                *id == ActionId::Drop,
                *blocked,
                pointer,
            );
        }
    }
}
