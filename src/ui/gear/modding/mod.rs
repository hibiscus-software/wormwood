/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Modding window (handoff W2, `docs/ui/gear/modding/README.md`): one
//! window over the Gear screen in which a weapon is looked at from all
//! round and its parts are changed. Its readouts and the tree of what is
//! fitted are on the left; on the right the weapon, with a small cell
//! floating by it for every slot, each joined to its place on the weapon
//! by a line. A cell opens the list of the parts within reach that fit
//! its slot; a row of that list is tried on the weapon and the readouts
//! while it is pointed at, and fitted when it is chosen.
//!
//! Nothing is kept here of what is fitted to what: every frame is read
//! from the inventory, and every change is one of `inventory::modding`'s
//! edits, planned for the preview and planned again when it is made.
//!
//! - `floating`: where the cells go, and their lines.
//! - `view`: how the weapon is framed and drawn.
//! - `paint`: the window on the canvas.

pub mod floating;
mod paint;
pub mod view;

use bevy::prelude::*;

use super::{Gear, GearInput, hand::Reach, layout::inside, thumbs::Thumbs};
use crate::{
    inventory::{
        Definitions, fitting,
        instance::{ItemId, Items},
        modding::{self, Candidate, Edit, Planned, Readout, Refusal},
        model::{Spec, SpecPart},
        storage::View,
    },
    weapon::modding::{ModdingClosed, ModdingOpened, ModdingRefused, PartFitted, PartRemoved},
};
use floating::{Placed, Seen, Wanted};
use view::Frame;

/// A slot: the instance that has it and its place among that one's.
pub type SlotKey = (ItemId, u8);

/// The window at the reference size, and where it opens.
const SIZE: Vec2 = Vec2::new(1280.0, 760.0);
const HOME: Vec2 = Vec2::new(320.0, 160.0);
/// How near the edge of the screen it may be dragged.
const INSET: f32 = 6.0;
const TITLE: f32 = 47.0;
/// The readouts' column, with its rule.
const READOUTS: f32 = 301.0;
const FOOTER: f32 = 60.0;
/// A cell, and the region of it that takes the pointer.
const CELL: f32 = 62.0;
const HIT: Vec2 = Vec2::new(92.0, 62.0);
/// The list of parts.
const LIST_WIDTH: f32 = 320.0;
const LIST_ROW: f32 = 46.0;
const LIST_MOST: f32 = 630.0;
/// Radians turned for each pixel dragged, how far it tips, and the wheel.
const TURN: f32 = 0.011;
const MOST_PITCH: f32 = 1.45;
const ZOOM: (f32, f32) = (0.5, 3.0);
const ZOOM_STEP: f32 = 1.12;

const HELP: &str = "Select a slot to change parts. Drag to rotate. Scroll to zoom.";
const PREVIEW: &str = "Preview only. Select to apply or press Esc to cancel.";

/// A slot's cell as it was last set out.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub key: SlotKey,
    pub label: String,
    pub required: bool,
    /// What is fitted to it.
    pub part: Option<ItemId>,
    /// What its picture is of: the fitted part alone.
    picture: Option<Spec>,
    /// The middle of the cell and its point, in the view's plane.
    pub at: Vec2,
    pub point: Vec2,
    /// Its point is on the far side of the weapon.
    pub away: bool,
}

/// What a row of the list does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowKind {
    Inspect(ItemId),
    Remove,
    Part(ItemId),
}

/// What a row's picture is of.
#[derive(Clone, Debug, PartialEq)]
enum Picture {
    /// A loose instance as it lies, with what is fitted to it.
    Item(ItemId),
    /// A fitted part alone.
    Parts(Spec),
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    kind: RowKind,
    label: String,
    /// Where the part is.
    from: String,
    /// Why it cannot be chosen. It is listed all the same.
    refused: Option<String>,
    picture: Picture,
    /// What it would change: kilograms and cells.
    delta: Option<(f32, i32)>,
}

/// The open list of a slot.
#[derive(Clone, Debug)]
struct List {
    key: SlotKey,
    title: String,
    rows: Vec<Row>,
    /// The row the pointer or the keys are on.
    lit: Option<usize>,
    /// What that row would make of the inventory.
    preview: Option<Planned>,
    /// Its top left corner, from the window's.
    at: Vec2,
    scroll: f32,
}

impl List {
    fn height(&self) -> f32 {
        (LIST_ROW * (1 + self.rows.len().max(1)) as f32).min(LIST_MOST)
    }

    /// The most it scrolls.
    fn slack(&self) -> f32 {
        (LIST_ROW * (1 + self.rows.len().max(1)) as f32 - LIST_MOST).max(0.0)
    }
}

/// A button that folds, extends or raises something.
#[derive(Clone, Debug, PartialEq)]
struct PoseButton {
    part: ItemId,
    state: u8,
    to: u8,
    label: String,
}

/// What the window tells the rest of the game (`weapon::modding`).
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Opened(ItemId),
    Closed(ItemId),
    Fitted {
        weapon: ItemId,
        slot: String,
        part: ItemId,
    },
    Removed {
        weapon: ItemId,
        slot: String,
        part: ItemId,
    },
    Refused {
        weapon: ItemId,
        reason: String,
    },
}

/// What a frame's input asked of the window that is not its own to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Nothing,
    Close,
    /// Close, and open the inspector of the weapon.
    Inspect,
    /// Open the inspector of a fitted part over the window.
    InspectPart(ItemId),
}

/// The open Modding window.
#[derive(Clone, Debug)]
pub struct Modding {
    /// The weapon, or the loose part with slots of its own.
    pub root: ItemId,
    /// How far the window has been dragged from where it opens, and
    /// where the pointer was while its title bar is held.
    moved: Vec2,
    moving: Option<Vec2>,
    seen: Seen,
    /// The view is held, with the pointer last here.
    held: Option<Vec2>,
    /// The slot the keys are on.
    focus: Option<SlotKey>,
    /// The slot the pointer is on.
    hover: Option<SlotKey>,
    list: Option<List>,
    cells: Vec<Cell>,
    /// What the cells were set out for: how the weapon was seen, and
    /// each slot's point.
    arranged: Option<(Seen, Vec<(SlotKey, Vec2)>)>,
    /// What the studio shows, and how it is framed.
    stage: Option<(Spec, Frame)>,
    /// The line in the footer, and whether it is a refusal.
    note: Option<(String, bool)>,
    /// Where the pointer was last frame.
    pointer: Option<Vec2>,
}

/// A fitted part alone, as its cell shows it.
fn alone(items: &Items, part: ItemId) -> Option<Spec> {
    let item = items.get(part)?;
    Some(Spec {
        parts: vec![SpecPart {
            def: item.def,
            parent: None,
            slot: 0,
            states: item.states.clone(),
            item: None,
        }],
    })
}

fn label_of(view: &View, id: ItemId) -> String {
    view.items
        .get(id)
        .map_or_else(String::new, |item| view.defs.get(item.def).label.clone())
}

fn slot_label(view: &View, key: SlotKey) -> String {
    view.items
        .get(key.0)
        .and_then(|owner| view.defs.get(owner.def).slots.get(usize::from(key.1)))
        .map_or_else(String::new, |slot| slot.label.clone())
}

impl Modding {
    /// Opens on something parts are fitted to, if the holder can get at
    /// it.
    pub fn open(view: &View, root: ItemId) -> Option<Self> {
        if !modding::alive(view, root) {
            return None;
        }
        let mut opened = Self {
            root,
            moved: Vec2::ZERO,
            moving: None,
            seen: Seen::HOME,
            held: None,
            focus: None,
            hover: None,
            list: None,
            cells: Vec::new(),
            arranged: None,
            stage: None,
            note: None,
            pointer: None,
        };
        opened.arrange(view);
        Some(opened)
    }

    /// The window's top left corner: never nearer the screen's edge than
    /// its inset.
    fn origin(&self) -> Vec2 {
        let most = Vec2::new(super::canvas::WIDTH, super::canvas::HEIGHT) - SIZE - INSET;
        (HOME + self.moved).clamp(Vec2::splat(INSET), most).round()
    }

    fn window(&self) -> [f32; 4] {
        let at = self.origin();
        [at.x, at.y, SIZE.x, SIZE.y]
    }

    /// The view of the weapon, on the canvas.
    fn view_rect(&self) -> [f32; 4] {
        let at = self.origin();
        [
            at.x + READOUTS,
            at.y + TITLE,
            floating::VIEW.x,
            floating::VIEW.y,
        ]
    }

    fn close_rect(&self) -> [f32; 4] {
        let at = self.origin();
        [at.x + SIZE.x - 45.0, at.y + 1.0, 44.0, TITLE - 1.0]
    }

    fn title_rect(&self) -> [f32; 4] {
        let at = self.origin();
        [at.x, at.y, SIZE.x - 45.0, TITLE]
    }

    /// The footer's three buttons: Reset view, Inspect, Close.
    fn footer_buttons(&self) -> [[f32; 4]; 3] {
        let at = self.origin();
        let y = at.y + SIZE.y - FOOTER + 12.0;
        let right = at.x + SIZE.x - 1.0 - 15.0;
        [2.0, 1.0, 0.0].map(|place| [right - 100.0 - place * 108.0, y, 100.0, 35.0])
    }

    /// The buttons under the tree, two by two.
    fn pose_rects(&self, count: usize) -> Vec<[f32; 4]> {
        let at = self.origin();
        let width = (READOUTS - 1.0 - 40.0 - 6.0) * 0.5;
        let rows = count.div_ceil(2) as f32;
        let top = at.y + SIZE.y - FOOTER - 16.0 - rows * 30.0 - (rows - 1.0).max(0.0) * 6.0;
        (0..count)
            .map(|index| {
                [
                    at.x + 20.0 + (index % 2) as f32 * (width + 6.0),
                    top + (index / 2) as f32 * 36.0,
                    width,
                    30.0,
                ]
            })
            .collect()
    }

    fn list_rect(&self) -> Option<[f32; 4]> {
        let list = self.list.as_ref()?;
        let at = self.origin() + list.at;
        Some([at.x, at.y, LIST_WIDTH, list.height()])
    }

    /// Each row of the list that is in sight, with its place on the
    /// canvas.
    fn list_rows(&self) -> Vec<(usize, [f32; 4])> {
        let (Some(list), Some([x, y, w, h])) = (&self.list, self.list_rect()) else {
            return Vec::new();
        };
        (0..list.rows.len())
            .map(|index| {
                let top = y + LIST_ROW * (1 + index) as f32 - list.scroll;
                (index, [x, top, w, LIST_ROW])
            })
            .filter(|(_, row)| row[1] >= y + LIST_ROW - 1.0 && row[1] + LIST_ROW <= y + h + 1.0)
            .collect()
    }

    /// A cell's region on the canvas.
    fn cell_rect(&self, cell: &Cell) -> [f32; 4] {
        let [x, y, ..] = self.view_rect();
        [
            x + cell.at.x - HIT.x * 0.5,
            y + cell.at.y - HIT.y * 0.5,
            HIT.x,
            HIT.y,
        ]
    }

    fn cell_at(&self, pointer: Vec2) -> Option<&Cell> {
        // The one set out last is drawn over the others.
        self.cells
            .iter()
            .rev()
            .find(|cell| inside(self.cell_rect(cell), pointer))
    }

    /// What the studio is to show, once there is anything.
    pub fn staged(&self) -> Option<(&Spec, &Frame)> {
        self.stage.as_ref().map(|(spec, frame)| (spec, frame))
    }

    /// The pictures of fitted parts its cells and rows show.
    fn pictures(&self, defs: &Definitions) -> Vec<(Spec, (u8, u8))> {
        let mut wanted: Vec<(Spec, (u8, u8))> = Vec::new();
        let rows = self.list.iter().flat_map(|list| &list.rows);
        let specs = self
            .cells
            .iter()
            .filter_map(|cell| cell.picture.as_ref())
            .chain(rows.filter_map(|row| match &row.picture {
                Picture::Parts(spec) => Some(spec),
                _ => None,
            }));
        for spec in specs {
            if !wanted.iter().any(|(have, _)| have == spec) {
                let cells = spec
                    .parts
                    .first()
                    .map_or((1, 1), |part| defs.get(part.def).size);
                wanted.push((spec.clone(), cells));
            }
        }
        wanted
    }

    /// The buttons for what folds, extends and rises on the weapon as it
    /// is, in the tree's order.
    fn poses(&self, view: &View) -> Vec<PoseButton> {
        let mut buttons = Vec::new();
        for part in fitting::parts(view.items, view.defs, self.root) {
            let Some(item) = view.items.get(part) else {
                continue;
            };
            for (state, def) in view.defs.get(item.def).states().iter().enumerate() {
                let (Some(menu), Some(now)) = (&def.menu, item.states.get(state)) else {
                    continue;
                };
                let to = ((usize::from(*now) + 1) % def.values.len()) as u8;
                buttons.push(PoseButton {
                    part,
                    state: state as u8,
                    to,
                    label: menu[usize::from(to)].clone(),
                });
            }
        }
        buttons.truncate(4);
        buttons
    }

    /// Sets the cells out: reads the weapon as it is shown, finds each
    /// slot's point through the same turn and scale as the camera's, and
    /// places the cells about them. While a list is open the cells stay
    /// where they are and only their points follow.
    fn arrange(&mut self, view: &View) {
        let defs = view.defs;
        let live = Spec::of(view.items, defs, self.root);
        let weapon = view
            .items
            .get(self.root)
            .is_some_and(|item| defs.get(item.def).weapon.is_some());
        let Some(bounds) = live.bounds(defs) else {
            self.stage = None;
            self.cells.clear();
            return;
        };
        // Framed by the weapon as it is: a row tried on does not shift it.
        let frame = Frame::of(&bounds, self.seen, weapon);
        let preview = self.list.as_ref().and_then(|list| list.preview.as_ref());
        let (items, spec) = match preview {
            Some(planned) => (&planned.items, Spec::of(&planned.items, defs, self.root)),
            None => (view.items, live),
        };
        let places = spec.places(defs);
        let index_of = |id: ItemId| spec.parts.iter().position(|part| part.item == Some(id));
        let mut slots = fitting::slots(items, defs, self.root);
        let callout = |slot: &fitting::Slot| {
            items
                .get(slot.owner)
                .and_then(|owner| defs.get(owner.def).slots.get(usize::from(slot.slot)))
                .map(|def| def.callout)
                .unwrap_or_default()
        };
        // The one order of the cells, which is also the keys'.
        slots.sort_by_key(|slot| callout(slot).order);

        let mut cells = Vec::with_capacity(slots.len());
        let mut wanted = Vec::with_capacity(slots.len());
        for slot in &slots {
            let Some(owner) = items.get(slot.owner) else {
                continue;
            };
            let owner_def = defs.get(owner.def);
            let Some(slot_def) = owner_def.slots.get(usize::from(slot.slot)) else {
                continue;
            };
            // A filled slot is pointed at where its part says, an empty
            // one where the part that has it says.
            let fitted = slot.part.and_then(|part| {
                let def = defs.get(items.get(part)?.def);
                Some((def, &def.part.as_ref()?.anchor, index_of(part)?))
            });
            let (def, anchor, index) = match fitted {
                Some(fitted) => fitted,
                None => match index_of(slot.owner) {
                    Some(index) => (owner_def, &slot_def.anchor, index),
                    None => continue,
                },
            };
            let (point, normal) = view::anchor(defs, def, &places[index], anchor);
            let point = frame.project(point);
            cells.push(Cell {
                key: (slot.owner, slot.slot),
                label: slot_def.label.clone(),
                required: slot_def.required,
                part: slot.part,
                picture: slot.part.and_then(|part| alone(items, part)),
                at: Vec2::ZERO,
                point,
                away: frame.away(normal),
            });
            wanted.push(Wanted {
                point,
                offset: Vec2::from(slot_def.callout.offset),
                fan: slot_def.callout.fan,
            });
        }

        let was = |key: SlotKey| self.cells.iter().find(|cell| cell.key == key);
        let points: Vec<(SlotKey, Vec2)> = cells
            .iter()
            .map(|cell| (cell.key, cell.point.round()))
            .collect();
        let same = self
            .arranged
            .as_ref()
            .is_some_and(|(seen, old)| *seen == self.seen && *old == points);
        if same && cells.iter().all(|cell| was(cell.key).is_some()) {
            // Nothing moved: nothing is placed again.
            for cell in &mut cells {
                if let Some(old) = was(cell.key) {
                    cell.at = old.at;
                }
            }
        } else {
            let outline = view::outline(&spec, defs, &places, &frame);
            let previous: Vec<Option<Placed>> = cells
                .iter()
                .map(|cell| {
                    was(cell.key).map(|old| Placed {
                        at: old.at,
                        point: old.point,
                    })
                })
                .collect();
            // Side-on as it opens the cells go where the data says, with
            // no memory of where they were.
            let remembered = (self.seen != Seen::HOME).then_some(previous.as_slice());
            let placed = floating::place(&wanted, self.seen, &outline, remembered);
            let pinned = self.list.is_some();
            for (index, cell) in cells.iter_mut().enumerate() {
                cell.at = match previous[index].filter(|_| pinned) {
                    Some(old) => old.at,
                    None => placed[index].at,
                };
            }
            if !pinned {
                self.arranged = Some((self.seen, points));
            }
        }
        self.cells = cells;
        self.stage = Some((spec, frame));
        if self
            .focus
            .is_some_and(|key| !self.cells.iter().any(|cell| cell.key == key))
        {
            self.focus = None;
        }
    }

    /// Opens the list of a slot: what can be done with what is on it, and
    /// every part within reach that fits it.
    fn open_list(&mut self, view: &View, open: &[ItemId], key: SlotKey, context: bool) {
        self.close_list();
        let Some(cell) = self.cells.iter().find(|cell| cell.key == key).cloned() else {
            return;
        };
        if context && cell.part.is_none() {
            return;
        }
        let (owner, slot) = key;
        let before = modding::readout(view.items, view.defs, self.root);
        let cells_of = |read: &Readout| i32::from(read.size.0) * i32::from(read.size.1);
        let mut rows = Vec::new();
        if let Some(part) = cell.part {
            let picture = cell
                .picture
                .clone()
                .map_or(Picture::Nothing, Picture::Parts);
            if context {
                rows.push(Row {
                    kind: RowKind::Inspect(part),
                    label: "Inspect".to_owned(),
                    from: String::new(),
                    refused: None,
                    picture: picture.clone(),
                    delta: None,
                });
            }
            let refused = modding::plan(view, self.root, Edit::Remove { owner, slot }).err();
            rows.push(Row {
                kind: RowKind::Remove,
                label: format!("Remove {}", label_of(view, part)),
                from: String::new(),
                refused: refused.map(|refusal| refusal.text()),
                picture,
                delta: None,
            });
        }
        if !context {
            for Candidate {
                part,
                from,
                refused,
            } in modding::candidates(view, open, self.root, owner, slot)
            {
                let edit = if cell.part.is_some() {
                    Edit::Swap { owner, slot, part }
                } else {
                    Edit::Fit { owner, slot, part }
                };
                let delta = refused
                    .is_none()
                    .then(|| modding::plan(view, self.root, edit).ok())
                    .flatten()
                    .map(|planned| {
                        let after = modding::readout(&planned.items, view.defs, self.root);
                        (
                            after.weight - before.weight,
                            cells_of(&after) - cells_of(&before),
                        )
                    });
                rows.push(Row {
                    kind: RowKind::Part(part),
                    label: label_of(view, part),
                    from,
                    refused: refused.map(|refusal| refusal.text()),
                    picture: Picture::Item(part),
                    delta,
                });
            }
        }
        let mut list = List {
            key,
            title: cell.label.clone(),
            rows,
            lit: None,
            preview: None,
            at: Vec2::ZERO,
            scroll: 0.0,
        };
        // Beside the cell where it is now: to its right, or to its left
        // where the window ends.
        let middle = Vec2::new(READOUTS, TITLE) + cell.at;
        list.at = Vec2::new(
            if middle.x + 362.0 > 1270.0 {
                middle.x - 360.0
            } else {
                middle.x + 40.0
            },
            (middle.y - 31.0).clamp(50.0, (694.0 - list.height()).max(50.0)),
        )
        .round();
        self.list = Some(list);
        self.focus = Some(key);
    }

    /// Puts the list away, and with it whatever it was trying on.
    fn close_list(&mut self) -> bool {
        if self.list.take().is_none() {
            return false;
        }
        self.note = None;
        true
    }

    /// Moves the list's mark to a row, or off the rows, and tries that
    /// row on.
    fn light(&mut self, view: &View, row: Option<usize>) {
        let root = self.root;
        let Some(list) = &mut self.list else {
            return;
        };
        if list.lit == row {
            return;
        }
        list.lit = row;
        list.preview = None;
        self.note = None;
        let Some(index) = row else {
            return;
        };
        let (owner, slot) = list.key;
        let edit = match list.rows[index].kind {
            RowKind::Inspect(_) => return,
            RowKind::Remove => Edit::Remove { owner, slot },
            RowKind::Part(part) if list.rows.iter().any(|row| row.kind == RowKind::Remove) => {
                Edit::Swap { owner, slot, part }
            }
            RowKind::Part(part) => Edit::Fit { owner, slot, part },
        };
        match modding::plan(view, root, edit) {
            Ok(planned) => {
                list.preview = Some(planned);
                self.note = Some((PREVIEW.to_owned(), false));
            }
            Err(refusal) => self.note = Some((refusal.text(), true)),
        }
        // The row is brought into sight.
        let top = LIST_ROW * index as f32;
        let seen = list.height() - LIST_ROW;
        if top < list.scroll {
            list.scroll = top;
        } else if top + LIST_ROW > list.scroll + seen {
            list.scroll = top + LIST_ROW - seen;
        }
    }

    /// Does an edit, on the inventory as it is now.
    fn change(&mut self, reach: &mut Reach, edit: Edit, news: &mut Vec<News>) -> bool {
        let slot = match edit {
            Edit::Fit { owner, slot, .. }
            | Edit::Remove { owner, slot }
            | Edit::Swap { owner, slot, .. } => slot_label(&reach.view(), (owner, slot)),
            Edit::Pose { .. } => String::new(),
        };
        let done = modding::commit(
            reach.items,
            reach.defs,
            reach.ground,
            reach.holder,
            self.root,
            edit,
        );
        let weapon = self.root;
        match done {
            Err(refusal) => {
                self.refuse(refusal, news);
                false
            }
            Ok(done) => {
                reach.changed = true;
                self.list = None;
                let view = reach.view();
                let mut said = match (&done.fitted, &done.removed) {
                    (Some(part), _) => format!("{} fitted", label_of(&view, *part)),
                    (None, Some((part, _))) => format!("{} removed", label_of(&view, *part)),
                    (None, None) => "Position updated".to_owned(),
                };
                if let Some((part, place)) = &done.removed {
                    said = format!("{said}   /   {place}");
                    news.push(News::Removed {
                        weapon,
                        slot: slot.clone(),
                        part: *part,
                    });
                }
                if let Some(part) = done.fitted {
                    news.push(News::Fitted { weapon, slot, part });
                }
                self.note = Some((said, false));
                true
            }
        }
    }

    fn refuse(&mut self, refusal: Refusal, news: &mut Vec<News>) {
        let reason = refusal.text();
        news.push(News::Refused {
            weapon: self.root,
            reason: reason.clone(),
        });
        self.note = Some((reason, true));
    }

    /// Chooses a row of the list.
    fn choose(&mut self, reach: &mut Reach, row: usize, news: &mut Vec<News>) -> Asked {
        let Some(list) = &self.list else {
            return Asked::Nothing;
        };
        let (owner, slot) = list.key;
        let filled = list.rows.iter().any(|row| row.kind == RowKind::Remove);
        let Some(kind) = list.rows.get(row).map(|row| row.kind) else {
            return Asked::Nothing;
        };
        match kind {
            RowKind::Inspect(part) => {
                self.close_list();
                Asked::InspectPart(part)
            }
            RowKind::Remove => {
                self.change(reach, Edit::Remove { owner, slot }, news);
                Asked::Nothing
            }
            RowKind::Part(part) => {
                let edit = if filled {
                    Edit::Swap { owner, slot, part }
                } else {
                    Edit::Fit { owner, slot, part }
                };
                self.change(reach, edit, news);
                Asked::Nothing
            }
        }
    }

    fn reset_view(&mut self) {
        self.seen = Seen::HOME;
        self.arranged = None;
    }

    /// Esc: the list goes first. Says whether there was one.
    pub fn escape(&mut self) -> bool {
        self.close_list()
    }

    /// Works the window for a frame. `open` are the bags whose contents
    /// windows are open: what is in them may be fitted.
    pub fn act(
        &mut self,
        input: &GearInput,
        reach: &mut Reach,
        open: &[ItemId],
        news: &mut Vec<News>,
    ) -> Asked {
        // The session ends with the weapon's reach, the tree as it was.
        if !modding::alive(&reach.view(), self.root) {
            return Asked::Close;
        }
        let asked = self.work(input, reach, open, news);
        if modding::alive(&reach.view(), self.root) {
            self.arrange(&reach.view());
        }
        self.pointer = input.pointer;
        asked
    }

    fn work(
        &mut self,
        input: &GearInput,
        reach: &mut Reach,
        open: &[ItemId],
        news: &mut Vec<News>,
    ) -> Asked {
        let pointer = input.pointer;
        // A window held by its title bar follows the pointer.
        if let Some(last) = self.moving {
            match (input.left, pointer) {
                (true, Some(at)) => {
                    self.moved = self.origin() + (at - last) - HOME;
                    self.moving = Some(at);
                }
                (true, None) => {}
                (false, _) => self.moving = None,
            }
            return Asked::Nothing;
        }
        // The weapon held is turned on two axes.
        if let Some(last) = self.held {
            match (input.left, pointer) {
                (true, Some(at)) => {
                    let by = at - last;
                    self.seen.yaw += by.x * TURN;
                    self.seen.pitch =
                        (self.seen.pitch + by.y * TURN).clamp(-MOST_PITCH, MOST_PITCH);
                    self.held = Some(at);
                }
                (true, None) => {}
                (false, _) => self.held = None,
            }
            return Asked::Nothing;
        }

        // The keys.
        if input.zero {
            self.close_list();
            self.reset_view();
            return Asked::Nothing;
        }
        if input.tab && !self.cells.is_empty() {
            self.close_list();
            let count = self.cells.len();
            let at = self
                .focus
                .and_then(|key| self.cells.iter().position(|cell| cell.key == key));
            let next = match (at, input.shift) {
                (None, false) => 0,
                (None, true) => count - 1,
                (Some(at), false) => (at + 1) % count,
                (Some(at), true) => (at + count - 1) % count,
            };
            self.focus = Some(self.cells[next].key);
            return Asked::Nothing;
        }
        if let Some(list) = &self.list {
            let count = list.rows.len();
            if count > 0 && (input.down || input.up) {
                // Through every row, those that cannot be chosen too.
                let next = match (list.lit, input.down) {
                    (None, true) => 0,
                    (None, false) => count - 1,
                    (Some(lit), true) => (lit + 1) % count,
                    (Some(lit), false) => (lit + count - 1) % count,
                };
                self.light(&reach.view(), Some(next));
                return Asked::Nothing;
            }
            if (input.accept || input.space)
                && let Some(lit) = list.lit
            {
                return self.choose(reach, lit, news);
            }
        } else if input.accept
            && let Some(key) = self.focus
        {
            self.open_list(&reach.view(), open, key, false);
            return Asked::Nothing;
        }

        // The pointer.
        let Some(at) = pointer else {
            return Asked::Nothing;
        };
        if let Some(rect) = self.list_rect() {
            let over = inside(rect, at);
            let row = self
                .list_rows()
                .into_iter()
                .find(|(_, row)| inside(*row, at))
                .map(|(index, _)| index);
            if over && input.wheel != 0.0 {
                if let Some(list) = &mut self.list {
                    list.scroll = (list.scroll - input.wheel * LIST_ROW).clamp(0.0, list.slack());
                }
                return Asked::Nothing;
            }
            // The pointer lights a row only as it moves: the keys' row
            // is left alone under a pointer that is still.
            if self.pointer != pointer || input.left_pressed {
                self.light(&reach.view(), row.filter(|_| over));
            }
            if input.left_pressed {
                return match row.filter(|_| over) {
                    Some(row) => self.choose(reach, row, news),
                    None => {
                        // A press off the list puts it away and does no
                        // more.
                        if !over {
                            self.close_list();
                        }
                        Asked::Nothing
                    }
                };
            }
            if input.right_pressed && !over {
                self.close_list();
            }
            return Asked::Nothing;
        }

        self.hover = self.cell_at(at).map(|cell| cell.key);
        if input.right_pressed {
            if let Some(key) = self.hover {
                self.open_list(&reach.view(), open, key, true);
            }
            return Asked::Nothing;
        }
        let in_view = inside(self.view_rect(), at);
        if input.wheel != 0.0 && in_view {
            self.seen.zoom = (self.seen.zoom * ZOOM_STEP.powf(input.wheel)).clamp(ZOOM.0, ZOOM.1);
            return Asked::Nothing;
        }
        if !input.left_pressed {
            return Asked::Nothing;
        }
        if inside(self.close_rect(), at) {
            return Asked::Close;
        }
        if let Some(key) = self.hover {
            self.open_list(&reach.view(), open, key, false);
            return Asked::Nothing;
        }
        let [reset, inspect, shut] = self.footer_buttons();
        if inside(reset, at) {
            self.reset_view();
            return Asked::Nothing;
        }
        if inside(inspect, at) {
            return Asked::Inspect;
        }
        if inside(shut, at) {
            return Asked::Close;
        }
        let poses = self.poses(&reach.view());
        let rects = self.pose_rects(poses.len());
        if let Some((button, _)) = poses.iter().zip(rects).find(|(_, rect)| inside(*rect, at)) {
            let edit = Edit::Pose {
                part: button.part,
                state: button.state,
                value: button.to,
            };
            self.change(reach, edit, news);
            return Asked::Nothing;
        }
        if in_view {
            if input.double {
                self.reset_view();
            } else {
                self.held = Some(at);
            }
        } else if inside(self.title_rect(), at) {
            self.moving = Some(at);
        }
        Asked::Nothing
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<view::Stage>().add_systems(
        Update,
        (
            (tell, pictures).after(super::GearSystems::Act),
            view::show
                .after(super::GearSystems::Act)
                .before(crate::inventory::model::ModelSystems),
        )
            .run_if(in_state(crate::app::AppState::InGame)),
    );
}

/// Tells the rest of the game what the window did.
fn tell(
    mut gear: ResMut<Gear>,
    mut opened: MessageWriter<ModdingOpened>,
    mut closed: MessageWriter<ModdingClosed>,
    mut fitted: MessageWriter<PartFitted>,
    mut removed: MessageWriter<PartRemoved>,
    mut refused: MessageWriter<ModdingRefused>,
) {
    if gear.news.is_empty() {
        return;
    }
    for news in std::mem::take(&mut gear.news) {
        match news {
            News::Opened(weapon) => {
                opened.write(ModdingOpened { weapon });
            }
            News::Closed(weapon) => {
                closed.write(ModdingClosed { weapon });
            }
            News::Fitted { weapon, slot, part } => {
                fitted.write(PartFitted { weapon, slot, part });
            }
            News::Removed { weapon, slot, part } => {
                removed.write(PartRemoved { weapon, slot, part });
            }
            News::Refused { weapon, reason } => {
                refused.write(ModdingRefused { weapon, reason });
            }
        }
    }
}

/// Asks the picture cache for the fitted parts the window shows alone.
fn pictures(gear: Res<Gear>, defs: Res<Definitions>, mut thumbs: ResMut<Thumbs>) {
    let wanted = gear
        .modding
        .as_ref()
        .filter(|_| gear.open)
        .map(|modding| modding.pictures(&defs))
        .unwrap_or_default();
    if !thumbs.wants(&defs, &wanted) {
        thumbs.want(&defs, wanted);
    }
}

#[cfg(test)]
mod tests;
