/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Gear panel: the layout of `docs/ui/gear/layout` (Gear B), drawn to
//! its measurements. Every number here is a pixel of the 1920 by 1080
//! prototype (`docs/ui/gear/drag-drop/src/gear.js`).
//!
//! [`draw`] paints the panel and the items in it, and records where
//! everything is ([`Geometry`]) for the pointer.

use bevy::prelude::*;

use super::{
    Figures,
    canvas::{Painter, hex},
    thumbs::Thumbs,
};
use crate::inventory::{
    actions::ActionId,
    fitting,
    instance::{ItemId, Known, WeaponSlot},
    storage::{GROUND_SIZE, Grid, POCKET_SIZE, POCKETS, SPECIAL_SLOTS, View, quick::QUICK_SLOTS},
};

pub const WHITE: Color = hex(0xecebe2);
pub const BONE: Color = hex(0xd6d6cc);
pub const GREY: Color = hex(0xa3aaa9);
pub const LINE: Color = hex(0x424847);
pub const GOLD: Color = hex(0xcfab5c);
/// Something required that is missing.
pub const WARNING: Color = hex(0xcfaa5a);
pub const DARK: Color = hex(0x101314);
/// The frame round a scrolling grid and the fixed rows.
const SEAM: Color = hex(0x363e3d);
/// The vitals: health, hydration, energy.
const VITAL: [Color; 3] = [hex(0xb5cf7a), hex(0x86c0de), hex(0xe5cf79)];

/// The panel and its columns.
const X: f32 = 114.0;
const Y: f32 = 62.0;
const W: f32 = 1692.0;
const H: f32 = 956.0;
const R: f32 = X + W;
/// Where the Carried and the Ground columns begin.
const A: f32 = 578.0;
const B: f32 = 1234.0;
/// The bottoms of the tab row and of the column headings, the top of the
/// Quick Use band and of the footer.
const T: f32 = 104.0;
const U: f32 = 145.0;
const D: f32 = 891.0;
const F: f32 = 976.0;

/// The widest a carried grid is, and the gap between its compartments.
const MOUNT_WIDTH: f32 = 292.0;
pub const BAND_GAP: f32 = 8.0;
/// One size of cell everywhere (Cody, stage 18): 56 px, between the
/// 46 px the prototype gave a pack's cells and the 66 px it gave the
/// Ground's, so a large pack does not crowd its column. A pack too wide
/// for the column at this size still gets smaller cells ([`measure`]).
pub const CELL: f32 = 56.0;
const CARRIED_CELL: f32 = CELL;
const FIXED_CELL: f32 = CELL;
const GROUND_CELL: f32 = CELL;
const QUICK_CELL: f32 = CELL;
/// The type size of the name on a tile too small for the full label.
const SMALL_NAME: f32 = 11.0;
/// The Ground's viewport: eight cells wide and fourteen high, in the
/// middle of its column, and its scroll bar beside it.
const GROUND_AT: [f32; 4] = [1296.0, 160.0, 8.0 * CELL, 14.0 * CELL];
const GROUND_BAR: f32 = 1296.0 + 8.0 * CELL + 12.0;
/// From one Quick Use slot to the next.
const QUICK_PITCH: f32 = CELL + 6.0;

const TABS: [&str; 6] = ["CHARACTER", "GEAR", "HEALTH", "SKILLS", "QUESTS", "MAP"];
/// The equipment slots, in the prototype's order: name, column, row,
/// width, height, offset down, and the key shown on it.
const SLOTS: [(&str, f32, f32, f32, f32, f32, &str); 11] = [
    ("HEADSET", 0.0, 0.0, 132.0, 132.0, 0.0, ""),
    ("HEADWEAR", 1.0, 0.0, 132.0, 132.0, 0.0, ""),
    ("FACE COVER", 2.0, 0.0, 132.0, 132.0, 0.0, ""),
    ("ARMBAND", 0.0, 1.0, 132.0, 51.0, 0.0, ""),
    ("DOGTAG", 0.0, 1.0, 132.0, 51.0, 81.0, ""),
    ("BODY ARMOR", 1.0, 1.0, 132.0, 132.0, 0.0, ""),
    ("EYEWEAR", 2.0, 1.0, 132.0, 132.0, 0.0, ""),
    ("ON SLING", 0.0, 2.0, 278.0, 132.0, 0.0, "2"),
    ("HOLSTER", 2.0, 2.0, 132.0, 132.0, 0.0, "1"),
    ("ON BACK", 0.0, 3.0, 278.0, 132.0, 0.0, "3"),
    ("SHEATH", 2.0, 3.0, 132.0, 132.0, 0.0, "V"),
];

/// A scrolling part of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AreaKey {
    Ground,
    Pack,
}

/// How far each scrolling part is scrolled, pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    pub ground: f32,
    pub pack: f32,
}

impl Scroll {
    pub fn of(&mut self, key: AreaKey) -> &mut f32 {
        match key {
            AreaKey::Ground => &mut self.ground,
            AreaKey::Pack => &mut self.pack,
        }
    }
}

/// A scrolling part as drawn: its viewport, how far it can scroll, its
/// bar and one step of the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub key: AreaKey,
    pub at: [f32; 4],
    pub max: f32,
    pub step: f32,
    pub bar_x: f32,
    pub bar_y: f32,
    pub bar_len: f32,
}

/// A grid on the screen: one compartment, with square cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bay {
    pub grid: Grid,
    pub x: f32,
    pub y: f32,
    pub cell: f32,
    pub cols: u8,
    pub rows: u8,
    /// The viewport it is seen through.
    pub clip: Option<[f32; 4]>,
    /// The contents window it is in; `None` in the panel.
    pub window: Option<ItemId>,
}

impl Bay {
    pub fn rect(&self) -> [f32; 4] {
        [
            self.x,
            self.y,
            f32::from(self.cols) * self.cell,
            f32::from(self.rows) * self.cell,
        ]
    }
}

/// Where an item is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileKind {
    /// In a cell of a grid.
    Cell,
    /// On a mount: the worn pack, what both hands carry, or a weapon in
    /// its slot.
    Mount,
    /// A Quick Use link.
    Quick(u8),
}

/// An item as drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub id: ItemId,
    pub at: [f32; 4],
    pub clip: Option<[f32; 4]>,
    pub kind: TileKind,
    pub window: Option<ItemId>,
}

/// A contents window as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The pack it shows.
    pub id: ItemId,
    pub at: [f32; 4],
    /// The part it is moved by.
    pub title: [f32; 4],
    pub close: [f32; 4],
    /// Its buttons, and whether each cannot be done now.
    pub buttons: Vec<(ActionId, [f32; 4], bool)>,
}

/// Where everything was drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    pub bays: Vec<Bay>,
    pub tiles: Vec<Tile>,
    pub areas: Vec<Area>,
    /// The backpack mount.
    pub mount: [f32; 4],
    /// The square of what both hands carry.
    pub hands: [f32; 4],
    /// The Quick Use slots.
    pub quick: Vec<[f32; 4]>,
    /// The weapon slots: the sling's, then the back's.
    pub slots: [[f32; 4]; 2],
    /// The equipment slots that take nothing yet.
    pub reserved: Vec<[f32; 4]>,
    /// The footer's Close key.
    pub close: [f32; 4],
    /// The contents windows, front last.
    pub frames: Vec<Frame>,
}

impl Geometry {
    /// The pack of the front window under a point.
    pub fn window_at(&self, point: Vec2) -> Option<ItemId> {
        self.frames
            .iter()
            .rev()
            .find(|frame| inside(frame.at, point))
            .map(|frame| frame.id)
    }

    /// Whether any window covers part of a rectangle.
    pub fn covered(&self, at: [f32; 4]) -> bool {
        self.frames.iter().any(|frame| {
            let f = frame.at;
            at[0] < f[0] + f[2]
                && f[0] < at[0] + at[2]
                && at[1] < f[1] + f[3]
                && f[1] < at[1] + at[3]
        })
    }
}

pub fn inside(at: [f32; 4], point: Vec2) -> bool {
    point.x >= at[0] && point.x < at[0] + at[2] && point.y >= at[1] && point.y < at[1] + at[3]
}

/// The cell size and the whole height of a pack's grid as carried: the
/// widest row of compartments fits the mount's width.
pub fn measure(bands: &[Vec<(u8, u8)>]) -> (f32, f32) {
    let mut cell = CARRIED_CELL;
    for row in bands {
        let cols: f32 = row.iter().map(|(w, _)| f32::from(*w)).sum();
        let room = MOUNT_WIDTH - BAND_GAP * (row.len() as f32 - 1.0);
        cell = cell.min((room / cols.max(1.0)).floor());
    }
    let height: f32 = bands
        .iter()
        .map(|row| band_rows(row) * cell + BAND_GAP)
        .sum::<f32>()
        - BAND_GAP;
    (cell, height.max(0.0))
}

fn band_rows(row: &[(u8, u8)]) -> f32 {
    f32::from(row.iter().map(|(_, h)| *h).max().unwrap_or(0))
}

fn empty(p: &mut Painter, hatch: &Handle<Image>, x: f32, y: f32, w: f32, h: f32) {
    p.rect(x, y, w, h, hex(0x0e1112), 0.73);
    p.tiled([x, y, w, h], hatch.clone(), 0.29);
    p.outline(x, y, w, h, hex(0x454a49), 0.91);
}

/// One outline per compartment, with light lines between its cells.
pub fn compartment(p: &mut Painter, x: f32, y: f32, cols: u8, rows: u8, cell: f32) {
    let (w, h) = (f32::from(cols) * cell, f32::from(rows) * cell);
    p.rect(x, y, w, h, hex(0x171c1d), 0.86);
    p.outline(x, y, w, h, hex(0x515957), 1.0);
    for i in 1..cols {
        p.rect(
            x + f32::from(i) * cell,
            y + 1.0,
            1.0,
            h - 2.0,
            hex(0x707976),
            0.9,
        );
    }
    for j in 1..rows {
        p.rect(
            x + 1.0,
            y + f32::from(j) * cell,
            w - 2.0,
            1.0,
            hex(0x707976),
            0.9,
        );
    }
}

fn frame(p: &mut Painter, x: f32, y: f32, w: f32, h: f32) {
    p.thick_outline([x, y, w, h], SEAM, 2.0);
}

/// What the panel is drawn from.
pub struct Scene<'a> {
    pub view: &'a View<'a>,
    pub figures: &'a Figures,
    /// What the holder carries, kg.
    pub weight: f32,
    pub hatch: &'a Handle<Image>,
    /// The marks of the vitals: health, hydration, energy.
    pub vital_icons: [&'a Handle<Image>; 3],
    /// The clock, as the HUD shows it.
    pub clock: String,
    /// The names of the keys that close the screen and turn an item.
    pub close_key: String,
    pub rotate_key: String,
    /// What the pointer is over, for the parts that light up.
    pub pointer: Option<Vec2>,
}

/// A scrolling viewport: clamps the scroll, records the area and draws
/// its bar. Returns the top its contents are drawn from.
#[allow(clippy::too_many_arguments)]
fn viewport(
    p: &mut Painter,
    geometry: &mut Geometry,
    scroll: &mut Scroll,
    pointer: Option<Vec2>,
    key: AreaKey,
    at: [f32; 4],
    total: f32,
    bar_x: f32,
    step: f32,
) -> f32 {
    let [_, y, _, h] = at;
    let max = (total - h).max(0.0);
    let off = scroll.of(key).round().clamp(0.0, max);
    *scroll.of(key) = off;
    let len = (h * h / h.max(total)).round().max(28.0);
    let bar_y = y + if max > 0.0 {
        ((h - len) * off / max).round()
    } else {
        0.0
    };
    geometry.areas.push(Area {
        key,
        at,
        max,
        step,
        bar_x,
        bar_y,
        bar_len: len,
    });
    if max > 0.0 {
        let over = pointer.is_some_and(|at| inside([bar_x - 5.0, y, 14.0, h], at));
        p.rect(bar_x, y, 4.0, h, hex(0x070a0b), 1.0);
        let bar = if over { WHITE } else { hex(0x89908d) };
        p.rect(bar_x, bar_y, 4.0, len, bar, 1.0);
    }
    y - off
}

/// A mount of the Carried column: its heading, its square and what is on
/// it, or `bare` when nothing is. Returns where its grid begins.
fn mount(
    p: &mut Painter,
    hatch: &Handle<Image>,
    (name, bare): (&str, &str),
    x: f32,
    y: f32,
    worn: Option<(&str, Option<&str>, String)>,
) -> [f32; 4] {
    let b = y + 26.0;
    p.rect(x, y, MOUNT_WIDTH, 20.0, hex(0x2b3030), 1.0);
    p.text(x + 7.0, y + 15.0, name, 13.0, WHITE);
    empty(p, hatch, x, b, 96.0, 96.0);
    match worn {
        Some((label, finish, count)) => {
            p.end(x + 285.0, y + 15.0, count, 13.0, GREY);
            p.text(x + 110.0, b + 43.0, label, 15.0, WHITE);
            if let Some(finish) = finish {
                p.light(x + 110.0, b + 64.0, finish, 14.0, GREY);
            }
        }
        None => p.light(x + 110.0, b + 53.0, bare, 15.0, GREY),
    }
    [x, b, 96.0, 96.0]
}

/// Paints the panel into `p` and returns where everything is.
pub fn draw(p: &mut Painter, scene: &Scene, scroll: &mut Scroll) -> Geometry {
    let view = scene.view;
    let mut geometry = Geometry::default();
    let worn = view
        .worn()
        .and_then(|id| view.items.get(id))
        .map(|pack| (pack, view.defs.get(pack.def)));
    let pack_cells = worn.map_or(0, |(_, def)| def.capacity());
    let pocket_cells = u32::from(POCKETS) * u32::from(POCKET_SIZE.0) * u32::from(POCKET_SIZE.1);
    let count = pocket_cells + u32::from(SPECIAL_SLOTS) + pack_cells;
    let used_in = |grids: &[Grid]| grids.iter().map(|grid| view.used(*grid)).sum::<u32>();
    let pack_grids = view.zones(view.worn());
    let own: Vec<Grid> = view
        .pockets()
        .into_iter()
        .chain((0..SPECIAL_SLOTS).map(|slot| Grid::Special(view.holder, slot)))
        .collect();

    // The veil over the world, the panel and its tabs.
    p.rect(-2000.0, -1000.0, 5920.0, 3080.0, hex(0x070a0b), 0.43);
    p.rect(X, Y, W, H, DARK, 0.93);
    p.outline(X, Y, W, H, hex(0x515655), 1.0);
    p.rect(X + 1.0, Y + 1.0, W - 2.0, 40.0, hex(0x191d1e), 1.0);
    p.rect(X, T - 1.0, W, 1.0, LINE, 1.0);
    for (i, tab) in TABS.into_iter().enumerate() {
        let x = X + i as f32 * 124.0;
        let here = i == 1;
        if here {
            p.rect(x, Y + 1.0, 124.0, 40.0, hex(0x292e2f), 1.0);
            p.rect(x, T - 3.0, 124.0, 2.0, GOLD, 1.0);
        }
        p.middle(
            x + 62.0,
            Y + 26.0,
            tab,
            14.0,
            if here { WHITE } else { GREY },
        );
    }
    let figures = scene.figures;
    p.end(
        R - 94.0,
        Y + 26.0,
        format!("{:.1} / {:.1} KG", scene.weight, figures.limit),
        14.0,
        GREY,
    );
    p.end(R - 22.0, Y + 26.0, scene.clock.clone(), 15.0, WHITE);

    // The three columns and their headings.
    p.rect(A, T, 1.0, D - T, LINE, 1.0);
    p.rect(B, T, 1.0, F - T, LINE, 1.0);
    p.rect(X, T, W, 40.0, hex(0x1c2021), 0.8);
    p.rect(X, U - 1.0, W, 1.0, LINE, 1.0);
    let headings = [
        (
            X,
            A,
            "EQUIPMENT",
            format!(
                "{} / {}",
                WeaponSlot::ALL
                    .into_iter()
                    .filter(|slot| view.items.in_slot(view.holder, *slot).is_some())
                    .count(),
                SLOTS.len()
            ),
        ),
        (
            A,
            B,
            "CARRIED",
            format!("{} / {count} CELLS", used_in(&own) + used_in(&pack_grids)),
        ),
        (B, R, "GROUND", format!("{} NEARBY", view.ground.len())),
    ];
    for (left, right, title, sub) in headings {
        p.text(left + 19.0, T + 26.0, title, 15.0, WHITE);
        p.end(right - 19.0, T + 26.0, sub, 13.0, GREY);
    }

    // Equipment: drawn, and taking nothing yet but the two weapon slots.
    for (name, i, j, w, h, off, key) in SLOTS {
        let (x, y) = (133.0 + i * 146.0, 160.0 + j * 164.0 + off);
        p.rect(x, y, w, 20.0, hex(0x303536), 0.9);
        p.text(x + 6.0, y + 15.0, name, 13.0, WHITE);
        if !key.is_empty() {
            p.end(x + w - 7.0, y + 15.0, key, 12.0, GREY);
        }
        empty(p, scene.hatch, x, y + 20.0, w, h);
        let at = [x, y + 20.0, w, h];
        let slot = match name {
            "ON SLING" => WeaponSlot::Sling,
            "ON BACK" => WeaponSlot::Back,
            _ => {
                geometry.reserved.push(at);
                continue;
            }
        };
        geometry.slots[slot as usize] = at;
        if let Some(id) = view.items.in_slot(view.holder, slot) {
            geometry.tiles.push(Tile {
                id,
                at,
                clip: None,
                kind: TileKind::Mount,
                window: None,
            });
            // The slot keeps the weapon that is up in the hands.
            if view
                .items
                .raised(view.holder)
                .is_some_and(|(up, _)| up == id)
            {
                p.end(x + w - 30.0, y + 15.0, "IN HANDS", 12.0, GOLD);
            }
        }
    }

    // The vitals. A vital with no pool reads zero of zero.
    p.rect(133.0, 823.0, 426.0, 1.0, LINE, 1.0);
    let vitals = [figures.health, figures.hydration, figures.energy];
    for (i, (now, most)) in vitals.into_iter().enumerate() {
        let cx = 133.0 + 14.0 + i as f32 * 147.0;
        let now = if now.is_finite() { now.max(0.0) } else { 0.0 };
        let most = if most.is_finite() { most.max(0.0) } else { 0.0 };
        let mark = scene.vital_icons[i].clone();
        p.icon([cx - 12.0, 855.0 - 12.0, 24.0, 24.0], mark, VITAL[i]);
        let value = format!("{}", now.round() as i64);
        // Each figure is about 10.5 px wide at this size.
        let after = cx + 17.0 + value.len() as f32 * 10.6 + 3.0;
        p.text(cx + 17.0, 862.0, value, 21.0, VITAL[i]);
        p.light(
            after,
            861.0,
            format!("/ {}", most.round() as i64),
            13.0,
            GREY,
        );
    }

    // Carried: the mounts, then the pockets and special slots.
    p.rect(906.0, 160.0, 1.0, 600.0, hex(0x353a39), 1.0);
    let bare = "Not equipped";
    mount(p, scene.hatch, ("TACTICAL RIG", bare), 597.0, 160.0, None);
    mount(p, scene.hatch, ("BELT", bare), 597.0, 160.0 + 156.0, None);
    // What both hands carry: dragged from here into a grid it is stowed.
    let held = view
        .items
        .in_hands(view.holder)
        .and_then(|id| view.items.get(id))
        .map(|item| (item, view.defs.get(item.def)));
    let label = held.map(|(item, def)| {
        (
            def.label.as_str(),
            def.finish_name(item.finish),
            format!("{:.1} kg", view.items.loaded_weight(view.defs, item.id)),
        )
    });
    geometry.hands = mount(
        p,
        scene.hatch,
        ("HANDS", "Empty"),
        597.0,
        160.0 + 2.0 * 156.0,
        label,
    );
    if let Some((item, _)) = held {
        geometry.tiles.push(Tile {
            id: item.id,
            at: geometry.hands,
            clip: None,
            kind: TileKind::Mount,
            window: None,
        });
    }
    let (px, py) = (924.0, 160.0);
    let label = worn.map(|(pack, def)| {
        (
            def.label.as_str(),
            def.finish_name(pack.finish),
            format!("{} / {}", used_in(&pack_grids), def.capacity()),
        )
    });
    geometry.mount = mount(p, scene.hatch, ("BACKPACK", bare), px, py, label);
    if let Some((pack, def)) = worn {
        geometry.tiles.push(Tile {
            id: pack.id,
            at: geometry.mount,
            clip: None,
            kind: TileKind::Mount,
            window: None,
        });
        // The viewport ends on a cell's edge, counting the gaps between
        // the rows of compartments.
        let (cell, total) = measure(&def.storage);
        let room = 468.0;
        let mut height = 0.0;
        for row in &def.storage {
            let from = height + if height > 0.0 { BAND_GAP } else { 0.0 };
            let rows = band_rows(row);
            let fit = rows.min(((room - from) / cell).floor());
            if fit > 0.0 {
                height = from + fit * cell;
            }
            if fit < rows {
                break;
            }
        }
        let at = [px, py + 132.0, MOUNT_WIDTH, height];
        let mut top = viewport(
            p,
            &mut geometry,
            scroll,
            scene.pointer,
            AreaKey::Pack,
            at,
            total,
            px + 299.0,
            cell,
        );
        p.clip(at[0], at[1], at[2], at[3]);
        let mut compartment_index = 0;
        for row in &def.storage {
            let mut left = px;
            for &(cols, rows) in row {
                compartment(p, left, top, cols, rows, cell);
                geometry.bays.push(Bay {
                    grid: Grid::Pack {
                        item: pack.id,
                        compartment: compartment_index,
                    },
                    x: left,
                    y: top,
                    cell,
                    cols,
                    rows,
                    clip: Some(at),
                    window: None,
                });
                compartment_index += 1;
                left += f32::from(cols) * cell + BAND_GAP;
            }
            top += band_rows(row) * cell + BAND_GAP;
        }
        p.unclip();
    }
    p.rect(597.0, 776.0, 619.0, 1.0, LINE, 1.0);

    // The fixed rows: two pockets of two cells, three special slots.
    let fixed_y = 815.0;
    let n = FIXED_CELL;
    let rows = [
        ("POCKETS", 597.0, POCKETS, POCKET_SIZE.0, false),
        ("SPECIAL SLOTS", 924.0, SPECIAL_SLOTS, 1, true),
    ];
    for (name, x, groups, span, hatched) in rows {
        let w = n * f32::from(groups) * f32::from(span);
        p.rect(x, fixed_y - 20.0, w, 20.0, hex(0x303536), 0.9);
        p.text(x + 6.0, fixed_y - 5.0, name, 13.0, WHITE);
        if hatched {
            p.rect(x, fixed_y, w, n, hex(0x0e1112), 0.73);
            p.tiled([x, fixed_y, w, n], scene.hatch.clone(), 0.29);
        } else {
            p.rect(x, fixed_y, w, n, hex(0x171c1d), 0.86);
        }
        frame(p, x, fixed_y, w, n);
        for group in 0..groups {
            let left = x + f32::from(group) * f32::from(span) * n;
            if group > 0 {
                p.rect(left - 1.0, fixed_y, 2.0, n, SEAM, 1.0);
            }
            for i in 1..span {
                let line_x = left + f32::from(i) * n;
                p.rect(line_x, fixed_y + 2.0, 1.0, n - 4.0, hex(0x5c6563), 1.0);
            }
            geometry.bays.push(Bay {
                grid: if hatched {
                    Grid::Special(view.holder, group)
                } else {
                    Grid::Pocket(view.holder, group)
                },
                x: left,
                y: fixed_y,
                cell: n,
                cols: span,
                rows: 1,
                clip: None,
                window: None,
            });
        }
    }

    // The Ground: what lies within reach.
    let (cols, rows) = GROUND_SIZE;
    let top = viewport(
        p,
        &mut geometry,
        scroll,
        scene.pointer,
        AreaKey::Ground,
        GROUND_AT,
        f32::from(rows) * GROUND_CELL,
        GROUND_BAR,
        GROUND_CELL,
    );
    let [gx, gy, gw, gh] = GROUND_AT;
    p.clip(gx, gy, gw, gh);
    compartment(p, gx, top, cols, rows, GROUND_CELL);
    p.unclip();
    frame(p, gx, gy, gw, gh);
    geometry.bays.push(Bay {
        grid: Grid::Ground,
        x: gx,
        y: top,
        cell: GROUND_CELL,
        cols,
        rows,
        clip: Some(GROUND_AT),
        window: None,
    });

    // Quick Use.
    p.rect(X, D, B - X, 1.0, LINE, 1.0);
    p.rect(
        X + 1.0,
        D + 1.0,
        B - X - 1.0,
        F - D - 1.0,
        hex(0x141819),
        0.7,
    );
    p.text(133.0, D + 47.0, "QUICK USE", 13.0, GREY);
    for slot in 0..QUICK_SLOTS {
        let (x, y) = (322.0 + f32::from(slot) * QUICK_PITCH, D + 14.0);
        p.rect(x, y, QUICK_CELL, QUICK_CELL, DARK, 1.0);
        p.outline(x, y, QUICK_CELL, QUICK_CELL, hex(0x404645), 1.0);
        p.rect(x + 1.0, y + 1.0, 17.0, 17.0, hex(0x323735), 1.0);
        let key = crate::inventory::storage::quick::key_label(slot);
        p.middle(x + 9.5, y + 13.0, key.to_string(), 11.0, BONE);
        geometry.quick.push([x, y, QUICK_CELL, QUICK_CELL]);
        if let Some(id) = view.items.quick(view.holder, slot) {
            geometry.tiles.push(Tile {
                id,
                at: [x, y, QUICK_CELL, QUICK_CELL],
                clip: None,
                kind: TileKind::Quick(slot),
                window: None,
            });
        }
    }

    // The footer: the keys of this screen.
    p.rect(X, F, W, 1.0, LINE, 1.0);
    p.rect(X + 1.0, F + 1.0, W - 2.0, 40.0, hex(0x191d1d), 1.0);
    let base = F + 26.0;
    let key_x = X + 19.0;
    let key_w = (scene.close_key.len() as f32 * 7.5 + 12.0).max(34.0);
    geometry.close = [key_x - 4.0, F + 3.0, 156.0, 36.0];
    let over = scene.pointer.is_some_and(|at| inside(geometry.close, at));
    let (fill, edge) = if over {
        (hex(0x363d3c), hex(0xa7afaa))
    } else {
        (hex(0x101415), hex(0x626968))
    };
    p.rect(key_x, F + 10.0, key_w, 22.0, fill, 1.0);
    p.outline(key_x, F + 10.0, key_w, 22.0, edge, 1.0);
    p.middle(
        key_x + key_w * 0.5,
        base,
        scene.close_key.clone(),
        13.0,
        WHITE,
    );
    let close_label = if over { WHITE } else { GREY };
    p.text(key_x + key_w + 10.0, base, "CLOSE", 13.0, close_label);
    let hints = X + 175.0;
    p.rect(hints, F + 11.0, 1.0, 20.0, LINE, 1.0);
    p.text(hints + 21.0, base, "DRAG EMPTY SPACE / SELECT", 13.0, GREY);
    p.text(hints + 239.0, base, "CTRL + CLICK / TOGGLE", 13.0, GREY);
    let rotate = format!("{} / ROTATE", scene.rotate_key);
    p.text(hints + 435.0, base, rotate, 13.0, GREY);
    p.end(R - 190.0, base, "RIGHT-CLICK / ACTIONS", 13.0, GREY);
    p.rect(R - 174.0, F + 14.0, 1.0, 14.0, LINE, 1.0);
    p.end(R - 19.0, base, "DOUBLE-CLICK / INSPECT", 13.0, GREY);

    // The items in the panel's grids.
    let bays = geometry.bays.clone();
    for bay in bays {
        for (id, (x, y, w, h)) in view.in_grid(bay.grid) {
            geometry.tiles.push(Tile {
                id,
                at: [
                    bay.x + f32::from(x) * bay.cell,
                    bay.y + f32::from(y) * bay.cell,
                    f32::from(w) * bay.cell,
                    f32::from(h) * bay.cell,
                ],
                clip: bay.clip,
                kind: TileKind::Cell,
                window: bay.window,
            });
        }
    }
    geometry
}

/// Paints one item: its tile, its picture and, where there is room, its
/// name and what it holds.
pub fn tile(p: &mut Painter, view: &View, thumbs: &Thumbs, tile: &Tile, look: TileLook) {
    let Some(item) = view.items.get(tile.id) else {
        return;
    };
    let def = view.defs.get(item.def);
    let [x, y, w, h] = tile.at;
    let quick = matches!(tile.kind, TileKind::Quick(_));
    let named = w > 82.0 && h > 81.0 && tile.kind != TileKind::Mount;
    let bag = named && def.is_pack();
    match tile.clip {
        Some([cx, cy, cw, ch]) => p.clip(cx, cy, cw, ch),
        None => p.unclip(),
    }
    let body = [x + 1.0, y + 1.0, w - 2.0, h - 2.0];
    match look {
        TileLook::Lifted => {
            p.rect(body[0], body[1], body[2], body[3], hex(0x1c2222), 0.45);
            p.dashed(body, hex(0x818985).with_alpha(0.45));
        }
        _ if quick => {}
        TileLook::Plain => {
            p.gradient(body, hex(0x333935), hex(0x222726), 0.65, hex(0x1a1e1d));
            p.outline(body[0], body[1], body[2], body[3], hex(0x656d67), 1.0);
        }
        TileLook::Lit | TileLook::Chosen => {
            p.gradient(body, hex(0x454638), hex(0x2c2e29), 0.5, hex(0x222522));
            let edge = if look == TileLook::Chosen {
                hex(0xd0af68)
            } else {
                GOLD
            };
            p.outline(body[0], body[1], body[2], body[3], edge, 1.0);
            p.outline(
                body[0] + 1.0,
                body[1] + 1.0,
                body[2] - 2.0,
                body[3] - 2.0,
                edge,
                0.44,
            );
            if look == TileLook::Chosen {
                p.rect(body[0], body[1], 8.0, 2.0, hex(0xf3d68c), 1.0);
                p.rect(body[0], body[1], 2.0, 8.0, hex(0xf3d68c), 1.0);
            }
        }
    }

    // The picture, as large as fits its part of the tile, turned with the
    // item.
    let share = if quick { 0.74 } else { 0.88 };
    let art_w = (w - 4.0) * share;
    let art_h = if bag {
        h - 44.0
    } else if named {
        h - 28.0
    } else if tile.kind == TileKind::Cell {
        // Under the short name.
        h - 20.0
    } else {
        (h - 4.0) * share
    };
    let nudge = if named && !bag {
        Vec2::new(0.0, 4.0)
    } else if quick {
        Vec2::splat(3.0)
    } else if tile.kind == TileKind::Cell && !named {
        Vec2::new(0.0, 6.0)
    } else {
        Vec2::ZERO
    };
    let turns = if matches!(tile.kind, TileKind::Cell) {
        item.turns % 4
    } else {
        0
    };
    if let Some(thumb) = thumbs.of_item(view.items, view.defs, item) {
        let odd = turns % 2 == 1;
        let (box_w, box_h) = if odd { (art_h, art_w) } else { (art_w, art_h) };
        let pic_w = box_w.min(box_h * thumb.aspect);
        let pic_h = pic_w / thumb.aspect;
        let (seen_w, seen_h) = if odd { (pic_h, pic_w) } else { (pic_w, pic_h) };
        let centre = Vec2::new(x + w * 0.5, y + h * 0.5) + nudge;
        let alpha = if look == TileLook::Lifted { 0.45 } else { 1.0 };
        p.picture(
            [
                centre.x - seen_w * 0.5,
                centre.y - seen_h * 0.5,
                seen_w,
                seen_h,
            ],
            thumb.image.clone(),
            turns,
            alpha,
        );
    }
    // The short name, in capitals, at the top right of every item in a
    // cell; a large tile has room for the finish as well.
    if tile.kind == TileKind::Cell && look != TileLook::Lifted {
        let name = match def.finish_name(item.finish) {
            Some(finish) if named && def.is_pack() => format!("{} / {finish}", def.label),
            _ => def.label.clone(),
        }
        .to_uppercase();
        if named {
            p.label(x + w - 7.0, y + 17.0, name, 13.0, hex(0xf1efe6));
        } else {
            p.label(x + w - 5.0, y + 13.0, name, SMALL_NAME, hex(0xf1efe6));
        }
    }
    // A weapon that lacks something it needs says so.
    if tile.kind == TileKind::Cell
        && look != TileLook::Lifted
        && fitting::incomplete(view.items, view.defs, item.id)
    {
        let size = if named { 13.0 } else { SMALL_NAME };
        p.label(x + w - 5.0, y + h - 7.0, "INCOMPLETE", size, WARNING);
    }
    if bag && look != TileLook::Lifted {
        let held: u32 = view
            .zones(Some(item.id))
            .into_iter()
            .map(|grid| view.used(grid))
            .sum();
        let count = format!("{held} / {}", def.capacity());
        p.label(x + w - 7.0, y + h - 9.0, count, 13.0, hex(0xf1efe6));
    }
    // Rounds: how many lie in the cell, or are left in the carton.
    if tile.kind == TileKind::Cell && look != TileLook::Lifted {
        let count = match (&def.ammo, &def.carton) {
            (Some(_), _) if item.count > 1 => Some(item.count.to_string()),
            (_, Some(carton)) => Some(format!("{} / {}", item.count, carton.holds)),
            _ => None,
        };
        if let Some(count) = count {
            p.label(x + w - 5.0, y + h - 7.0, count, SMALL_NAME, hex(0xf1efe6));
        }
    }
    // A magazine: a bar for how full it is, and the count once whoever
    // carries it has loaded or checked it.
    if let Some(holds) = &def.magazine
        && look != TileLook::Lifted
    {
        let fill = item.rounds.len() as f32 / f32::from(holds.capacity.max(1));
        p.rect(x + 4.0, y + h - 5.0, w - 8.0, 3.0, hex(0x1b1f1e), 0.9);
        p.rect(
            x + 4.0,
            y + h - 5.0,
            (w - 8.0) * fill,
            3.0,
            hex(0xc9b574),
            1.0,
        );
        if tile.kind == TileKind::Cell
            && let Known::Counted { rounds, since: 0 } = item.known
        {
            let count = format!("{rounds} / {}", holds.capacity);
            p.label(x + w - 5.0, y + h - 10.0, count, SMALL_NAME, hex(0xf1efe6));
        }
    }
    p.unclip();
}

/// How a tile is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileLook {
    Plain,
    /// Under the pointer, or the one a menu is open on.
    Lit,
    /// Selected.
    Chosen,
    /// Being dragged: its place is kept, faint and dashed.
    Lifted,
}
