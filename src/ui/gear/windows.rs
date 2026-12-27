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
//!
//! The store the holder has open (a vehicle's cargo, handoff V8) is a
//! window of the same kind, one at a time, under the id [`CARGO`]: its
//! compartments, and beside them a named place for each stowed tool. It
//! is there while the store is open to the holder and shuts the store
//! when it is closed.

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
    storage::{Grid, StoreId, View},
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

/// The window of the store the holder has open: an id no instance has
/// (they count up from nothing and are never reused), so that a window
/// is one thing to the pointer whatever it shows.
pub const CARGO: ItemId = ItemId(u32::MAX);
/// Where the cargo's window opens: beside the Ground.
const CARGO_AT: Vec2 = Vec2::new(420.0, 90.0);
/// The names over the places for tools, and the gap under each place.
const PLACE_NAME: f32 = 22.0;
const PLACE_GAP: f32 = 14.0;

/// Brings the cargo's window in step with the store: there while a
/// store is open to the holder. `shown` is whether it was there when
/// this was last asked; a window that has gone while the store is still
/// open was closed by hand, and the answer is then to shut the store.
pub fn sync_cargo(bags: &mut Vec<Bag>, open: bool, shown: bool) -> bool {
    let has = bags.iter().any(|bag| bag.id == CARGO);
    match (open, has) {
        (true, false) if shown => return true,
        (true, false) => bags.push(Bag {
            id: CARGO,
            at: CARGO_AT,
        }),
        (false, true) => bags.retain(|bag| bag.id != CARGO),
        _ => {}
    }
    false
}

/// The size of a cell in a store's window: the screen's, or as much
/// smaller as lets the tallest compartment stand on the panel.
fn store_cell(rows: u8) -> f32 {
    let room = PANEL[3] - TITLE - SUMMARY - PAD * 2.0;
    CELL.min((room / f32::from(rows.max(1))).floor())
}

/// Places the window of the store the holder has open.
fn place_store(view: &View, store: StoreId, bag: &mut Bag, geometry: &mut Geometry) {
    let Some(found) = view.items.store(store) else {
        return;
    };
    let (counted, places): (Vec<_>, Vec<_>) = found
        .compartments
        .iter()
        .enumerate()
        .partition(|(_, compartment)| compartment.counted);
    let rows = counted
        .iter()
        .map(|(_, compartment)| compartment.size.1)
        .max()
        .unwrap_or(1);
    let cell = store_cell(rows);
    let wide: f32 = counted
        .iter()
        .map(|(_, compartment)| f32::from(compartment.size.0) * cell)
        .sum::<f32>()
        + BAND_GAP * (counted.len().max(1) as f32 - 1.0);
    let side = places
        .iter()
        .map(|(_, compartment)| f32::from(compartment.size.0) * cell)
        .fold(0.0, f32::max);
    let tall = places
        .iter()
        .map(|(_, compartment)| PLACE_NAME + f32::from(compartment.size.1) * cell + PLACE_GAP)
        .sum::<f32>();
    let grid = Vec2::new(
        wide + if side > 0.0 {
            BAND_GAP + side.max(120.0)
        } else {
            0.0
        },
        (f32::from(rows) * cell).max(tall),
    );
    let size = Vec2::new(
        (grid.x + PAD * 2.0).max(MIN_WIDTH),
        TITLE + SUMMARY + grid.y + PAD,
    );
    bag.at = keep_in(bag.at, size);
    let (x, y) = (bag.at.x, bag.at.y);
    let top = y + TITLE + SUMMARY;
    let mut left = x + PAD;
    let bay = |at: usize, x: f32, y: f32, size: (u8, u8)| Bay {
        grid: Grid::Store {
            store,
            compartment: at as u8,
        },
        x,
        y,
        cell,
        cols: size.0,
        rows: size.1,
        clip: None,
        window: Some(CARGO),
    };
    let mut bays = Vec::new();
    for (at, compartment) in &counted {
        bays.push(bay(*at, left, top, compartment.size));
        left += f32::from(compartment.size.0) * cell + BAND_GAP;
    }
    let mut down = top;
    for (at, compartment) in &places {
        bays.push(bay(*at, left, down + PLACE_NAME, compartment.size));
        down += PLACE_NAME + f32::from(compartment.size.1) * cell + PLACE_GAP;
    }
    for bay in bays {
        geometry.bays.push(bay);
        // What is under a lid that is down is not shown.
        if !view.can_see(bay.grid) {
            continue;
        }
        for (id, (cx, cy, w, h)) in view.in_grid(bay.grid) {
            geometry.tiles.push(Tile {
                id,
                at: [
                    bay.x + f32::from(cx) * cell,
                    bay.y + f32::from(cy) * cell,
                    f32::from(w) * cell,
                    f32::from(h) * cell,
                ],
                clip: None,
                kind: TileKind::Cell,
                window: Some(CARGO),
            });
        }
    }
    geometry.frames.push(Frame {
        id: CARGO,
        at: [x, y, size.x, size.y],
        title: [x, y, size.x - 45.0, TITLE],
        close: [x + size.x - 45.0, y + 1.0, 44.0, TITLE - 1.0],
        buttons: Vec::new(),
    });
}

/// The frame of a window: its shadow, its title bar with `name` and
/// `tag`, and its cross.
fn chrome(
    p: &mut Painter,
    icons: &Icons,
    frame: &Frame,
    pointer: Option<Vec2>,
    (name, tag): (&str, &str),
) {
    let [x, y, w, h] = frame.at;
    p.unclip();
    p.rect(x - 4.0, y + 8.0, w + 8.0, h + 6.0, hex(0x000000), 0.35);
    p.rect(x, y, w, h, hex(0x121617), 0.98);
    p.rect(x + 1.0, y + 1.0, w - 2.0, TITLE - 1.0, hex(0x1a1f20), 1.0);
    p.rect(x + 1.0, y + TITLE, w - 2.0, 1.0, hex(0x434a49), 1.0);
    p.outline(x, y, w, h, hex(0x59605e), 1.0);
    p.text(x + 16.0, y + 30.0, name.to_uppercase(), 19.0, layout::WHITE);
    p.end(x + w - 61.0, y + 28.0, tag, 13.0, layout::GREY);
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
}

/// Paints the window of the store the holder has open.
fn paint_store(
    p: &mut Painter,
    view: &View,
    thumbs: &Thumbs,
    geometry: &Geometry,
    frame: &Frame,
    store: StoreId,
    look: &impl Fn(&Tile) -> TileLook,
) {
    let Some(found) = view.items.store(store) else {
        return;
    };
    let [x, y, w, _] = frame.at;
    let base = y + TITLE + 30.0;
    let kg = view.items.store_weight(view.defs, store, true);
    p.text(
        x + PAD,
        base,
        format!("{kg:.1} / {:.0} kg", found.limit_kg),
        15.0,
        layout::WHITE,
    );
    let (held, cells) = found
        .compartments
        .iter()
        .enumerate()
        .filter(|(_, compartment)| compartment.counted)
        .fold((0, 0), |(held, cells), (at, compartment)| {
            let grid = Grid::Store {
                store,
                compartment: at as u8,
            };
            (
                held + view.used(grid),
                cells + u32::from(compartment.size.0) * u32::from(compartment.size.1),
            )
        });
    p.light_end(
        x + w - PAD,
        base,
        format!("{held} / {cells} cells"),
        14.0,
        layout::GREY,
    );
    for bay in geometry.bays.iter().filter(|b| b.window == Some(CARGO)) {
        let Grid::Store { compartment, .. } = bay.grid else {
            continue;
        };
        let Some(data) = found.compartments.get(usize::from(compartment)) else {
            continue;
        };
        layout::compartment(p, bay.x, bay.y, bay.cols, bay.rows, bay.cell);
        if !data.counted {
            // A place for a tool: its name, and whether its lid is down.
            let name = if data.shut {
                format!("{} (lid shut)", data.name)
            } else {
                data.name.clone()
            };
            p.text(bay.x, bay.y - 7.0, name, 13.0, layout::GREY);
            if data.shut {
                let (w, h) = (
                    f32::from(bay.cols) * bay.cell,
                    f32::from(bay.rows) * bay.cell,
                );
                p.rect(bay.x, bay.y, w, h, hex(0x000000), 0.45);
            }
        }
    }
    for tile in geometry.tiles.iter().filter(|t| t.window == Some(CARGO)) {
        layout::tile(p, view, thumbs, tile, look(tile));
    }
    p.unclip();
}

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
        if bag.id == CARGO {
            if let Some(store) = view.items.store_open_to(view.holder) {
                place_store(view, store, bag, geometry);
            }
            continue;
        }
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
        let pointer = pointer.filter(|_| front == Some(frame.id));
        if frame.id == CARGO {
            let Some(store) = view.items.store_open_to(view.holder) else {
                continue;
            };
            let name = view
                .items
                .store(store)
                .map_or("", |store| store.name.as_str());
            chrome(p, icons, frame, pointer, (name, "CARGO"));
            paint_store(p, view, thumbs, geometry, frame, store, &look);
            continue;
        }
        let Some(item) = view.items.get(frame.id) else {
            continue;
        };
        let def = view.defs.get(item.def);
        let [x, y, w, h] = frame.at;
        chrome(p, icons, frame, pointer, (&def.label, "CONTENTS"));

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
