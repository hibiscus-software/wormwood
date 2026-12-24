/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The pointer on the Gear screen: selecting items and dragging them
//! between grids, as `docs/ui/gear/drag-drop` sets it out.
//!
//! A press on an item selects it; dragging it moves it and whatever else
//! is selected, keeping their places to one another, and the rotate key
//! turns the group about the grabbed cell. A press on empty space draws a
//! box that selects what it touches. The source stays where it is until
//! the drop succeeds: the inventory is asked what a release here would do
//! ([`plan_at`]) every frame, and that answer is what is drawn and what is
//! done.

use bevy::prelude::*;

use super::{
    GearInput,
    canvas::{Painter, hex},
    layout::{AreaKey, Geometry, Scroll, Tile, TileKind, inside},
    thumbs::Thumbs,
};
use crate::inventory::{
    Definitions, Items, fitting,
    instance::{Holder, ItemId},
    placement::{Formation, Plan, Reject, Target, apply_plan, formation, plan_at, rotate},
    storage::{Grid, Ground, View},
};

/// How far the pointer moves with the button down before a press is a
/// drag, canvas pixels.
const DRAG_START: f32 = 4.0;
/// The size a cell of a dragged group is drawn at between grids.
const LOOSE_CELL: f32 = 40.0;
/// Holding a dragged group this near the top or bottom of a scrolling
/// grid scrolls it: after the first wait, then at each step.
const EDGE: f32 = 25.0;
const EDGE_WAIT_S: f32 = 0.375;
const EDGE_STEP_S: f32 = 0.16;
/// How long a notice stays, seconds.
const NOTICE_S: f32 = 1.9;
/// The panel, inside which a press on nothing starts a box.
const PANEL: [f32; 4] = [114.0, 62.0, 1692.0, 956.0];

const FITS: (Color, Color, Color) = (hex(0x98ce80), hex(0x579d46), hex(0x91cd80));
const BLOCKED: (Color, Color, Color) = (hex(0xf28b72), hex(0xbe4639), hex(0xf68b74));
const BETWEEN: Color = hex(0xbbc5bb);
const MARQUEE: Color = hex(0x82b2d4);

/// What the button is doing.
#[derive(Clone, Debug)]
enum Drag {
    /// Down on an item, not moved yet.
    Press {
        id: ItemId,
        start: Vec2,
        grab: (i32, i32),
        toggle: bool,
    },
    /// A selection box from `start`.
    Box {
        start: Vec2,
        toggle: bool,
        live: bool,
        /// What was selected before, and what could be.
        before: Vec<ItemId>,
        boxes: Vec<(ItemId, [f32; 4])>,
    },
    /// A group in the hand.
    Move { group: Formation },
    /// A scroll bar, held this far down its thumb.
    Bar { key: AreaKey, grab: f32 },
}

/// The pointer's state on the screen.
#[derive(Default)]
pub struct Hand {
    pub selected: Vec<ItemId>,
    drag: Option<Drag>,
    /// Where the pointer last was.
    pointer: Vec2,
    /// A line shown for a moment, and when it goes.
    notice: Option<(String, f32)>,
    /// The scrolling edge a group is held at, which way, and when it next
    /// scrolls.
    edge: Option<(AreaKey, f32, f32)>,
}

/// What a point of the screen is over, for a group being dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Over {
    target: Target,
    /// The grid's corner and cell size, or the slot's rectangle.
    x: f32,
    y: f32,
    cell: f32,
    /// A slot that takes one thing whatever its size: `(width, height)`.
    slot: Option<(f32, f32)>,
    clip: Option<[f32; 4]>,
    area: Option<AreaKey>,
    col: i32,
    row: i32,
}

fn in_clip(clip: Option<[f32; 4]>, point: Vec2) -> bool {
    clip.is_none_or(|clip| inside(clip, point))
}

fn intersect(a: [f32; 4], b: [f32; 4]) -> Option<[f32; 4]> {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    let w = (a[0] + a[2]).min(b[0] + b[2]) - x;
    let h = (a[1] + a[3]).min(b[1] + b[3]) - y;
    (w > 0.0 && h > 0.0).then_some([x, y, w, h])
}

/// The item drawn topmost under a point.
pub fn tile_at(geometry: &Geometry, point: Vec2) -> Option<&Tile> {
    // A window hides what is under it.
    let window = geometry.window_at(point);
    geometry
        .tiles
        .iter()
        .rev()
        .filter(|tile| tile.window == window)
        .find(|tile| inside(tile.at, point) && in_clip(tile.clip, point))
}

fn over(geometry: &Geometry, point: Vec2) -> Option<Over> {
    let slot = |target, at: [f32; 4]| Over {
        target,
        x: at[0],
        y: at[1],
        cell: at[2],
        slot: Some((at[2], at[3])),
        clip: None,
        area: None,
        col: 0,
        row: 0,
    };
    let window = geometry.window_at(point);
    for bay in &geometry.bays {
        if bay.window != window || !inside(bay.rect(), point) || !in_clip(bay.clip, point) {
            continue;
        }
        let (mut x, mut target) = (bay.x, Target::Grid(bay.grid));
        if let Grid::Pocket(_, pocket) = bay.grid {
            // The pockets are one row, a seam in the middle.
            x -= f32::from(pocket) * f32::from(bay.cols) * bay.cell;
            target = Target::Pockets;
        }
        let area = geometry
            .areas
            .iter()
            .find(|area| Some(area.at) == bay.clip)
            .map(|area| area.key);
        return Some(Over {
            target,
            x,
            y: bay.y,
            cell: bay.cell,
            slot: None,
            clip: bay.clip,
            area,
            col: ((point.x - x) / bay.cell).floor() as i32,
            row: ((point.y - bay.y) / bay.cell).floor() as i32,
        });
    }
    if window.is_some() {
        return None;
    }
    if inside(geometry.mount, point) {
        return Some(slot(Target::Worn, geometry.mount));
    }
    if let Some(index) = geometry.quick.iter().position(|at| inside(*at, point)) {
        return Some(slot(Target::Quick(index as u8), geometry.quick[index]));
    }
    geometry
        .reserved
        .iter()
        .find(|at| inside(**at, point))
        .map(|at| slot(Target::Reserved, *at))
}

impl Hand {
    /// Keeps of `ids` what can be reached, leaving out what is inside a
    /// pack that is itself picked: the pack carries it.
    fn select_only(&mut self, view: &View, ids: &[ItemId]) {
        self.selected.clear();
        for &id in ids {
            let inside_picked = view
                .items
                .parent(id)
                .is_some_and(|parent| ids.contains(&parent));
            if view.reach(id) && !inside_picked && !self.selected.contains(&id) {
                self.selected.push(id);
            }
        }
    }

    pub fn dragging(&self) -> bool {
        matches!(self.drag, Some(Drag::Move { .. }))
    }

    /// Whether an item is in the hand.
    pub fn lifted(&self, id: ItemId) -> bool {
        match &self.drag {
            Some(Drag::Move { group }) => group.parts.iter().any(|part| part.id == id),
            _ => false,
        }
    }

    /// Lets go of what is held, moving nothing. Says whether anything
    /// was.
    pub fn cancel_drag(&mut self) -> bool {
        self.edge = None;
        self.drag.take().is_some()
    }

    /// Says whether anything was selected.
    pub fn clear_selection(&mut self) -> bool {
        let any = !self.selected.is_empty();
        self.selected.clear();
        any
    }

    pub fn pointer(&self) -> Vec2 {
        self.pointer
    }

    pub fn tell(&mut self, text: impl Into<String>, now: f32) {
        self.notice = Some((text.into(), now + NOTICE_S));
    }

    /// Everything is let go of: the screen has closed.
    pub fn reset(&mut self) {
        self.drag = None;
        self.edge = None;
        self.selected.clear();
        self.notice = None;
    }
}

/// What the screen owns that the hand works on.
pub struct Reach<'a> {
    pub items: &'a mut Items,
    pub defs: &'a Definitions,
    pub ground: &'a mut Ground,
    pub holder: Holder,
    /// Set when the hand has moved something.
    pub changed: bool,
}

impl Reach<'_> {
    pub fn view(&self) -> View<'_> {
        View {
            items: self.items,
            defs: self.defs,
            ground: self.ground,
            holder: self.holder,
        }
    }
}

/// What a press that was not taken by the hand fell on.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    /// The footer's Close key.
    Close,
    /// A worn pack with things in it was let go of over the Ground: the
    /// move waits to be confirmed.
    ConfirmDrop(ItemId, Plan),
}

/// Works the pointer for a frame, on what was drawn last.
pub fn act(
    hand: &mut Hand,
    input: &GearInput,
    geometry: &Geometry,
    scroll: &mut Scroll,
    reach: &mut Reach,
    now: f32,
) -> Outcome {
    let pointer = input.pointer.unwrap_or(hand.pointer);
    hand.pointer = pointer;
    if hand.notice.as_ref().is_some_and(|(_, until)| now >= *until) {
        hand.notice = None;
    }
    {
        let view = reach.view();
        hand.selected.retain(|id| view.reach(*id));
    }
    let mut outcome = Outcome::Nothing;

    if input.left_pressed && hand.drag.is_none() {
        hand.notice = None;
        let bar = geometry.areas.iter().find(|area| {
            geometry.window_at(pointer).is_none()
                && area.max > 0.0
                && inside([area.bar_x - 5.0, area.at[1], 14.0, area.at[3]], pointer)
        });
        let view = reach.view();
        if inside(geometry.close, pointer) && geometry.window_at(pointer).is_none() {
            outcome = Outcome::Close;
        } else if let Some(area) = bar {
            // On the thumb it is held where it was taken; elsewhere the
            // thumb comes to the pointer.
            let on_thumb = pointer.y >= area.bar_y && pointer.y < area.bar_y + area.bar_len;
            let grab = if on_thumb {
                pointer.y - area.bar_y
            } else {
                area.bar_len * 0.5
            };
            hand.drag = Some(Drag::Bar {
                key: area.key,
                grab,
            });
        } else if let Some(tile) = tile_at(geometry, pointer).filter(|tile| view.reach(tile.id)) {
            let (w, h) = view.items.footprint(view.defs, tile.id);
            let cell_of = |at: f32, from: f32, span: f32, cells: u8| {
                (((at - from) * f32::from(cells) / span).floor() as i32)
                    .clamp(0, i32::from(cells) - 1)
            };
            let grab = (
                cell_of(pointer.x, tile.at[0], tile.at[2], w),
                cell_of(pointer.y, tile.at[1], tile.at[3], h),
            );
            let id = tile.id;
            let toggle = input.ctrl || input.shift;
            if toggle {
                let mut next = hand.selected.clone();
                if input.ctrl && next.contains(&id) {
                    next.retain(|other| *other != id);
                } else {
                    next.retain(|other| Some(*other) != view.items.parent(id));
                    next.push(id);
                }
                hand.select_only(&view, &next);
            } else if !hand.selected.contains(&id) {
                hand.select_only(&view, &[id]);
            }
            hand.drag = Some(Drag::Press {
                id,
                start: pointer,
                grab,
                toggle,
            });
        } else if inside(PANEL, pointer) {
            let toggle = input.ctrl || input.shift;
            // A box begun in a window takes only what is in it; one on
            // the panel leaves out what a window covers.
            let window = geometry.window_at(pointer);
            let boxes = geometry
                .tiles
                .iter()
                .filter(|tile| !matches!(tile.kind, TileKind::Quick(_)))
                .filter(|tile| tile.window == window)
                .filter(|tile| window.is_some() || !geometry.covered(tile.at))
                .filter_map(|tile| {
                    let seen = match tile.clip {
                        Some(clip) => intersect(tile.at, clip)?,
                        None => tile.at,
                    };
                    Some((tile.id, seen))
                })
                .collect();
            hand.drag = Some(Drag::Box {
                start: pointer,
                toggle: input.ctrl,
                live: false,
                before: if toggle {
                    hand.selected.clone()
                } else {
                    Vec::new()
                },
                boxes,
            });
            if !toggle {
                hand.selected.clear();
            }
        }
    }

    // A press becomes a move once the pointer has gone far enough.
    if let Some(Drag::Press {
        id, start, grab, ..
    }) = hand.drag.clone()
        && input.left
        && pointer.distance(start) >= DRAG_START
    {
        let view = reach.view();
        if !hand.selected.contains(&id) {
            let mut next = hand.selected.clone();
            next.push(id);
            hand.select_only(&view, &next);
        }
        let group = formation(&view, &hand.selected, id, grab);
        hand.drag = Some(Drag::Move { group });
    }

    match &mut hand.drag {
        Some(Drag::Move { group }) => {
            if input.rotate {
                rotate(group);
            }
            // Held at the top or bottom edge of a scrolling grid, the
            // grid scrolls under the group.
            let held = over(geometry, pointer).and_then(|over| {
                let area = geometry.areas.iter().find(|a| Some(a.key) == over.area)?;
                let [_, y, _, h] = area.at;
                let way = if pointer.y < y + EDGE {
                    -1.0
                } else if pointer.y >= y + h - EDGE {
                    1.0
                } else {
                    return None;
                };
                (area.max > 0.0).then_some((area.key, way, area.step, area.max))
            });
            match held {
                None => hand.edge = None,
                Some((key, way, step, max)) => match hand.edge {
                    Some((at, going, next)) if at == key && going == way => {
                        if now >= next {
                            let off = scroll.of(key);
                            *off = (*off + way * step).clamp(0.0, max);
                            hand.edge = Some((key, way, now + EDGE_STEP_S));
                        }
                    }
                    _ => hand.edge = Some((key, way, now + EDGE_WAIT_S)),
                },
            }
        }
        Some(Drag::Bar { key, grab }) => {
            if let Some(area) = geometry.areas.iter().find(|area| area.key == *key) {
                let [_, y, _, h] = area.at;
                let run = (h - area.bar_len).max(1.0);
                let share = ((pointer.y - *grab - y) / run).clamp(0.0, 1.0);
                *scroll.of(*key) = (share * area.max / area.step).round() * area.step;
            }
        }
        Some(Drag::Box {
            start,
            toggle,
            live,
            before,
            boxes,
        }) => {
            if *live || pointer.distance(*start) >= DRAG_START {
                *live = true;
                let marquee = marquee(*start, pointer);
                let mut next = before.clone();
                for (id, at) in boxes.iter() {
                    if intersect(*at, marquee).is_none() {
                        continue;
                    }
                    if *toggle && before.contains(id) {
                        next.retain(|other| other != id);
                    } else if !next.contains(id) {
                        next.push(*id);
                    }
                }
                let view = View {
                    items: reach.items,
                    defs: reach.defs,
                    ground: reach.ground,
                    holder: reach.holder,
                };
                // `select_only` borrows the whole hand; the box is put
                // back after it.
                let mut selected = Hand::default();
                selected.select_only(&view, &next);
                hand.selected = selected.selected;
            }
        }
        Some(Drag::Press { .. }) | None => {}
    }

    if input.left_released || (!input.left && hand.drag.is_some() && !input.left_pressed) {
        hand.edge = None;
        match hand.drag.take() {
            Some(Drag::Press { id, toggle, .. }) => {
                if !toggle {
                    let view = reach.view();
                    hand.select_only(&view, &[id]);
                }
            }
            Some(Drag::Move { group }) => {
                let plan = {
                    let view = reach.view();
                    preview(&view, geometry, &group, pointer).1
                };
                // A worn pack with things in it is not put down without
                // asking.
                let loaded = match &plan {
                    Ok(Plan::Moves { moves, .. }) => {
                        let worn = reach.items.worn(reach.holder).map(|pack| pack.id);
                        let to_ground = |m: &crate::inventory::placement::Move| {
                            Some(m.id) == worn
                                && matches!(
                                    m.to,
                                    crate::inventory::placement::Dest::Cell(Grid::Ground, ..)
                                )
                                && reach.items.inside(m.id).next().is_some()
                        };
                        let equips = moves
                            .iter()
                            .any(|m| matches!(m.to, crate::inventory::placement::Dest::Worn));
                        moves
                            .iter()
                            .find(|m| to_ground(m))
                            .filter(|_| !equips)
                            .map(|m| m.id)
                    }
                    _ => None,
                };
                if let (Some(id), Ok(plan)) = (loaded, &plan) {
                    return Outcome::ConfirmDrop(id, plan.clone());
                }
                if let Ok(plan) = plan {
                    let to_mount = matches!(&plan, Plan::Moves { label, .. }
                        if *label == "Equip" || *label == "Swap backpack");
                    let single = matches!(&plan, Plan::Moves { moves, .. } if moves.len() <= 1)
                        || matches!(&plan, Plan::Fit { .. });
                    match apply_plan(reach.items, reach.defs, reach.ground, reach.holder, &plan) {
                        Ok(()) => {
                            reach.changed = true;
                            if to_mount {
                                scroll.pack = 0.0;
                            }
                            // A group that moved stays selected.
                            if to_mount || single {
                                hand.selected.clear();
                            }
                        }
                        Err(_) => hand.tell("Placement changed", now),
                    }
                }
            }
            Some(Drag::Box { .. } | Drag::Bar { .. }) | None => {}
        }
    }
    outcome
}

fn marquee(start: Vec2, now: Vec2) -> [f32; 4] {
    let (min, max) = (start.min(now), start.max(now));
    [min.x, min.y, max.x - min.x, max.y - min.y]
}

/// What the group is over and what letting go of it there would do.
fn preview(
    view: &View,
    geometry: &Geometry,
    group: &Formation,
    pointer: Vec2,
) -> (Option<Over>, Result<Plan, Reject>) {
    // W2: replaced by the Modding screen. Until then one part held over
    // a weapon, or over a loose part that takes parts, is fitted to it.
    if let [part] = group.parts.as_slice()
        && let Some(tile) = tile_at(geometry, pointer).filter(|tile| {
            tile.kind == TileKind::Cell && tile.id != part.id && takes(view, tile.id, part.id)
        })
    {
        let onto = Over {
            target: Target::Onto(tile.id),
            x: tile.at[0],
            y: tile.at[1],
            cell: tile.at[2],
            slot: Some((tile.at[2], tile.at[3])),
            clip: tile.clip,
            area: None,
            col: 0,
            row: 0,
        };
        return (Some(onto), plan_at(view, group, onto.target, 0, 0));
    }
    let over = over(geometry, pointer);
    let plan = match over {
        Some(over) => plan_at(view, group, over.target, over.col, over.row),
        None => plan_at(view, group, Target::Nothing, 0, 0),
    };
    (over, plan)
}

/// Whether `onto` is something parts are fitted to and `part` is a part.
fn takes(view: &View, onto: ItemId, part: ItemId) -> bool {
    let def_of = |id: ItemId| view.items.get(id).map(|item| view.defs.get(item.def));
    def_of(part).is_some_and(|def| def.part.is_some())
        && !fitting::slots(view.items, view.defs, onto).is_empty()
}

/// About how wide a line of semibold capitals is.
pub fn text_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.52
}

/// A tag beside what is being done: what it would do, and how much.
fn tag(p: &mut Painter, at: Vec2, edge: Color, reason: &str, detail: Option<&str>) {
    let reason = reason.to_uppercase();
    let reason_w = text_width(&reason, 14.0);
    let detail = detail.map(str::to_uppercase);
    let detail_w = detail.as_ref().map_or(0.0, |d| text_width(d, 14.0) + 22.0);
    let w = 10.0 + reason_w + detail_w + 10.0;
    let (x, y) = (at.x.clamp(8.0, 1912.0 - w), at.y.clamp(8.0, 1032.0));
    p.rect(x, y, w, 29.0, hex(0x111515), 0.97);
    p.outline(x, y, w, 29.0, hex(0x49514f), 1.0);
    p.rect(x, y, 2.0, 29.0, edge, 1.0);
    p.text(x + 11.0, y + 20.0, reason, 14.0, edge);
    if let Some(detail) = detail {
        let from = x + 11.0 + reason_w + 11.0;
        p.rect(from, y + 6.0, 1.0, 17.0, hex(0x4f5857), 1.0);
        p.text(from + 11.0, y + 20.0, detail, 14.0, hex(0xedece4));
    }
}

/// Paints what follows the pointer: the selection box, the group in the
/// hand over where it would land, the count of what is selected, and any
/// notice.
pub fn paint(p: &mut Painter, hand: &Hand, view: &View, geometry: &Geometry, thumbs: &Thumbs) {
    let pointer = hand.pointer;
    match &hand.drag {
        Some(Drag::Box {
            start, live: true, ..
        }) => {
            let [x, y, w, h] = marquee(*start, pointer);
            p.rect(x, y, w, h, hex(0x528abd), 0.25);
            p.outline(x, y, w, h, MARQUEE, 1.0);
            if !hand.selected.is_empty() {
                let at = Vec2::new(
                    if pointer.x >= start.x {
                        pointer.x + 14.0
                    } else {
                        pointer.x - 119.0
                    },
                    if pointer.y >= start.y {
                        pointer.y + 14.0
                    } else {
                        pointer.y - 41.0
                    },
                );
                let count = format!("{} selected", hand.selected.len());
                tag(p, at, MARQUEE, &count, None);
            }
        }
        Some(Drag::Move { group }) => {
            let (over, plan) = preview(view, geometry, group, pointer);
            let lead = group.parts[0];
            let detail = if group.parts.len() > 1 {
                format!("{} items", group.parts.len())
            } else {
                format!("{} × {}", lead.w, lead.h)
            };
            let picture = |id: ItemId| thumbs.of_item(view.items, view.defs, view.items.get(id)?);
            let (mut left, mut top, mut bottom) = (f32::MAX, f32::MAX, f32::MIN);
            match over {
                Some(over) => {
                    let (edge, wash, inner) = if plan.is_ok() { FITS } else { BLOCKED };
                    if let Some([x, y, w, h]) = over.clip {
                        p.clip(x, y, w, h);
                    }
                    let stamps: Vec<_> = match over.slot {
                        Some((w, h)) => vec![(lead, over.x, over.y, w, h)],
                        None => group
                            .parts
                            .iter()
                            .map(|part| {
                                (
                                    *part,
                                    over.x + (over.col + part.x) as f32 * over.cell,
                                    over.y + (over.row + part.y) as f32 * over.cell,
                                    part.w as f32 * over.cell,
                                    part.h as f32 * over.cell,
                                )
                            })
                            .collect(),
                    };
                    for (part, x, y, w, h) in stamps {
                        left = left.min(x);
                        top = top.min(y);
                        bottom = bottom.max(y + h);
                        if over.slot.is_some() {
                            p.rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, wash, 0.42);
                        } else {
                            let cell = over.cell;
                            for j in 0..part.h {
                                for i in 0..part.w {
                                    let (cx, cy) = (x + i as f32 * cell, y + j as f32 * cell);
                                    p.rect(cx + 1.0, cy + 1.0, cell - 2.0, cell - 2.0, wash, 0.42);
                                    p.outline(
                                        cx + 1.0,
                                        cy + 1.0,
                                        cell - 2.0,
                                        cell - 2.0,
                                        inner,
                                        0.45,
                                    );
                                }
                            }
                        }
                        p.thick_outline([x, y, w, h], edge, 2.0);
                        if let Some(thumb) = picture(part.id) {
                            let alpha = if plan.is_ok() { 0.81 } else { 0.4 };
                            ghost_picture(
                                p,
                                thumb.image.clone(),
                                thumb.aspect,
                                part.turns,
                                [x, y, w, h],
                                alpha,
                            );
                        }
                    }
                    p.unclip();
                    let reason = match &plan {
                        Ok(Plan::Moves { label, .. }) => label,
                        Ok(Plan::Bind { .. }) => "Assign shortcut",
                        Ok(Plan::Fit { .. }) => "Fit part",
                        Err(reject) => reject.text(),
                    };
                    let below = if bottom > 920.0 {
                        top - 37.0
                    } else {
                        bottom + 8.0
                    };
                    tag(
                        p,
                        Vec2::new(left.round(), below.round()),
                        edge,
                        reason,
                        Some(&detail),
                    );
                }
                None => {
                    for part in &group.parts {
                        let at = [
                            pointer.x + (part.x as f32 - 0.5) * LOOSE_CELL,
                            pointer.y + (part.y as f32 - 0.5) * LOOSE_CELL,
                            part.w as f32 * LOOSE_CELL,
                            part.h as f32 * LOOSE_CELL,
                        ];
                        p.rect(at[0], at[1], at[2], at[3], hex(0x151a1a), 0.71);
                        p.outline(at[0], at[1], at[2], at[3], hex(0x96a196), 0.42);
                        if let Some(thumb) = picture(part.id) {
                            ghost_picture(
                                p,
                                thumb.image.clone(),
                                thumb.aspect,
                                part.turns,
                                at,
                                0.81,
                            );
                        }
                    }
                    let at = Vec2::new(pointer.x + 18.0, pointer.y + 27.0);
                    tag(p, at, BETWEEN, "Choose a cell", Some(&detail));
                }
            }
        }
        _ => {}
    }
    if !hand.selected.is_empty() {
        let count = format!("{} SELECTED", hand.selected.len());
        p.end(1214.0, 929.0, count, 14.0, hex(0xd7ba79));
        p.end(1214.0, 946.0, "ESC / CLEAR", 12.0, hex(0x9fa9a5));
    }
    if let Some((text, _)) = &hand.notice {
        let w = text_width(text, 16.0) * 0.92 + 38.0;
        let (x, y) = (960.0 - w * 0.5, 915.0);
        p.rect(x, y, w, 39.0, hex(0x141819), 0.98);
        p.outline(x, y, w, 39.0, hex(0x434a49), 1.0);
        p.rect(x, y, 2.0, 39.0, hex(0xcfaa5a), 1.0);
        p.light(x + 20.0, y + 25.0, text.clone(), 16.0, hex(0xf1efe6));
    }
}

/// An item's picture in a ghost: 85% of it, turned with the item.
fn ghost_picture(
    p: &mut Painter,
    image: Handle<Image>,
    aspect: f32,
    turns: u8,
    at: [f32; 4],
    alpha: f32,
) {
    let [x, y, w, h] = at;
    let odd = turns % 2 == 1;
    let (box_w, box_h) = if odd {
        (h * 0.85, w * 0.85)
    } else {
        (w * 0.85, h * 0.85)
    };
    let pic_w = box_w.min(box_h * aspect);
    let pic_h = pic_w / aspect;
    let (seen_w, seen_h) = if odd { (pic_h, pic_w) } else { (pic_w, pic_h) };
    p.picture(
        [
            x + (w - seen_w) * 0.5,
            y + (h - seen_h) * 0.5,
            seen_w,
            seen_h,
        ],
        image,
        turns % 4,
        alpha,
    );
}
