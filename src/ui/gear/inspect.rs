/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The inspector: one item looked at closely. A window with the item
//! itself, lit in the studio (`render::studio`) and turned by dragging,
//! its weight, size and condition, what its definition says of it, and
//! what can be done with it.
//!
//! Several may be open at once (Cody, after W1: as in Tarkov). Each is
//! moved by its title bar, the one last pressed is in front, and what is
//! not under one is worked as ever: things are dragged, menus opened and
//! other windows used beside it. One closes by its cross, by Esc (the
//! front one first) and when its item goes out of reach; what is done
//! from its buttons leaves it open.
//!
//! The item is drawn live while its window is open: a camera on a stand
//! of its own draws it into a picture every frame. Closed, nothing of it
//! is left in the world.

use std::collections::BTreeMap;

use bevy::{camera::visibility::RenderLayers, prelude::*};

use super::{
    Gear, GearInput,
    canvas::{Painter, hex},
    hand::text_width,
    layout::{self, inside},
    menu::{self, Icons},
    thumbs, windows,
};
use crate::{
    inventory::{
        Definitions, Items,
        actions::{ActionId, actions},
        fitting,
        instance::{Charge, ItemId},
        model::{Spec, assembly},
        scene::{Hidden, item_scene},
        storage::View,
    },
    render::studio,
};

const WIDTH: f32 = 656.0;
const TITLE: f32 = 46.0;
const VIEW: f32 = 410.0;
/// The viewer of a thing put together from parts is lower: the list of
/// its parts is under it.
const PARTS_VIEW: f32 = 300.0;
/// A line of that list, and how far each level of it is set in.
const PART_LINE: f32 = 19.0;
const PART_INDENT: f32 = 16.0;
const READOUTS: f32 = 76.0;
const BUTTON: f32 = 35.0;
const LINE: f32 = 22.0;
const PAD: f32 = 20.0;
/// The stand the inspected item is on; pictures are taken on stand 0.
/// The most inspectors open at once: each has a stand of its own in the
/// studio (the first of them is this one) and a live picture. One more
/// closes the one longest untouched.
const MOST: usize = 6;
const FIRST_STAND: u8 = 1;
/// How far each next inspector opens from the last.
const CASCADE: f32 = 28.0;
/// The picture is drawn at twice the size it is shown.
const PICTURE: UVec2 = UVec2::new(1308, 820);
/// How the item is first turned, radians, and how far it tips.
const YAW: f32 = -0.44;
const PITCH: f32 = 0.2;
const MOST_PITCH: f32 = 1.3;
/// Radians turned for each pixel dragged.
const TURN: f32 = 0.01;
const ZOOM: (f32, f32) = (0.5, 3.0);
const ZOOM_STEP: f32 = 1.12;
/// The share of the viewer's height the item fills, whichever way it is
/// turned.
const FILL: f32 = 0.74;
/// Frames the item is drawn before its picture is shown.
const SETTLE_FRAMES: u32 = 3;

/// An open inspector: what it shows and how it is turned. Several may be
/// open; they are windows like the contents windows, moved by their title
/// bars, and what is not under one is worked as ever.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inspector {
    pub id: ItemId,
    /// Its stand in the studio.
    stand: u8,
    /// Where it was last, for what asks whether the pointer is on it.
    window: [f32; 4],
    yaw: f32,
    pitch: f32,
    zoom: f32,
    /// The viewer is held, with the pointer last here.
    held: Option<Vec2>,
    /// How far the window has been moved from the middle of the screen,
    /// and the pointer last here while its title bar is held.
    moved: Vec2,
    moving: Option<Vec2>,
}

/// What a frame's input asked of the inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Nothing,
    Close,
    Action(ActionId),
}

struct Rects {
    window: [f32; 4],
    /// The title bar, which the window is moved by.
    title: [f32; 4],
    close: [f32; 4],
    viewer: [f32; 4],
    reset: [f32; 4],
    readouts: f32,
    text: f32,
    lines: Vec<String>,
    bar: f32,
    buttons: Vec<(ActionId, String, [f32; 4], bool)>,
    /// Where the list of parts begins, and its lines.
    parts: f32,
    tree: Vec<PartLine>,
}

/// A slot in the list of parts: how deep it is, what it is called and
/// what is in it.
struct PartLine {
    depth: u8,
    slot: String,
    part: Option<String>,
    required: bool,
}

/// The slots of a thing put together from parts, in the tree's order.
fn part_lines(view: &View, id: ItemId) -> Vec<PartLine> {
    let label = |id: ItemId| {
        view.items
            .get(id)
            .map(|item| view.defs.get(item.def).label.clone())
    };
    fitting::slots(view.items, view.defs, id)
        .into_iter()
        .filter_map(|slot| {
            let owner = view.defs.get(view.items.get(slot.owner)?.def);
            let def = owner.slots.get(usize::from(slot.slot))?;
            Some(PartLine {
                depth: slot.depth,
                slot: def.label.clone(),
                part: slot.part.and_then(label),
                required: def.required,
            })
        })
        .collect()
}

impl Inspector {
    fn new(id: ItemId, stand: u8) -> Self {
        Self {
            id,
            stand,
            window: [0.0; 4],
            yaw: YAW,
            pitch: PITCH,
            zoom: 1.0,
            held: None,
            moved: Vec2::ZERO,
            moving: None,
        }
    }

    fn rects(&self, view: &View) -> Option<Rects> {
        let item = view.items.get(self.id)?;
        let def = view.defs.get(item.def);
        let lines = menu::wrap(&def.description, 16.0, WIDTH - PAD * 2.0);
        let text = 20.0 + 18.0 + 8.0 + lines.len() as f32 * LINE + 16.0;

        // The buttons run in rows, as many as they need.
        let mut placed = Vec::new();
        let (mut left, mut row) = (15.0, 0.0);
        for action in actions(view, self.id) {
            if action.id == ActionId::Inspect {
                continue;
            }
            let w = menu::button_width(&action.label, true);
            if left + w > WIDTH - 15.0 && left > 15.0 {
                left = 15.0;
                row += 1.0;
            }
            placed.push((
                action.id,
                action.label.clone(),
                left,
                row,
                w,
                action.blocked,
            ));
            left += w + 8.0;
        }
        let rows = if placed.is_empty() { 0.0 } else { row + 1.0 };
        let bar = if rows > 0.0 {
            12.0 + rows * BUTTON + (rows - 1.0) * 8.0 + 12.0
        } else {
            0.0
        };

        let tree = part_lines(view, self.id);
        let view_h = if tree.is_empty() { VIEW } else { PARTS_VIEW };
        let list = if tree.is_empty() {
            0.0
        } else {
            12.0 + tree.len() as f32 * PART_LINE + 8.0
        };
        let h = TITLE + view_h + list + READOUTS + text + bar;
        // In the middle of the screen until it is moved, and on the
        // panel wherever it is put.
        let middle = Vec2::new((1920.0 - WIDTH) * 0.5, ((1080.0 - h) * 0.5).max(24.0));
        let at = if self.moved == Vec2::ZERO {
            middle.round()
        } else {
            windows::keep_in(middle + self.moved, Vec2::new(WIDTH, h))
        };
        let (x, y) = (at.x, at.y);
        let viewer = [x + 1.0, y + TITLE, WIDTH - 2.0, view_h];
        let parts = y + TITLE + view_h;
        let readouts = parts + list;
        let bar_y = readouts + READOUTS + text;
        Some(Rects {
            window: [x, y, WIDTH, h],
            title: [x, y, WIDTH - 45.0, TITLE],
            close: [x + WIDTH - 45.0, y + 1.0, 44.0, TITLE - 1.0],
            viewer,
            reset: [x + WIDTH - 118.0, y + TITLE + view_h - 34.0, 110.0, 28.0],
            readouts,
            text: readouts + READOUTS,
            lines,
            parts,
            tree,
            bar: bar_y,
            buttons: placed
                .into_iter()
                .map(|(id, label, left, row, w, blocked)| {
                    let at = [x + left, bar_y + 12.0 + row * (BUTTON + 8.0), w, BUTTON];
                    (id, label, at, blocked.is_some())
                })
                .collect(),
        })
    }

    /// Whether the pointer is on the window.
    pub fn covers(&self, at: Vec2) -> bool {
        inside(self.window, at)
    }

    /// Whether it is being turned or moved.
    fn busy(&self) -> bool {
        self.held.is_some() || self.moving.is_some()
    }

    /// Works the inspector for a frame. Says what was asked of it, and
    /// whether the frame's presses and wheel were its own: what is under
    /// it is not to have them.
    pub fn act(&mut self, view: &View, input: &GearInput) -> (Asked, bool) {
        let Some(rects) = self.rects(view) else {
            return (Asked::Close, false);
        };
        self.window = rects.window;
        let (asked, took) = self.act_in(&rects, input);
        (asked, took)
    }

    fn act_in(&mut self, rects: &Rects, input: &GearInput) -> (Asked, bool) {
        let pointer = input.pointer;
        if let Some(last) = self.moving {
            match (input.left, pointer) {
                (true, Some(at)) => {
                    // From where the window is, so that one held against
                    // the panel's edge comes away at once.
                    let middle = Vec2::new(
                        (1920.0 - WIDTH) * 0.5,
                        ((1080.0 - rects.window[3]) * 0.5).max(24.0),
                    );
                    let here = Vec2::new(rects.window[0], rects.window[1]);
                    self.moved = here + (at - last) - middle;
                    self.moving = Some(at);
                }
                (true, None) => {}
                (false, _) => self.moving = None,
            }
            return (Asked::Nothing, true);
        }
        if let Some(last) = self.held {
            match (input.left, pointer) {
                (true, Some(at)) => {
                    let moved = at - last;
                    self.yaw += moved.x * TURN;
                    self.pitch = (self.pitch + moved.y * TURN).clamp(-MOST_PITCH, MOST_PITCH);
                    self.held = Some(at);
                }
                (true, None) => {}
                (false, _) => self.held = None,
            }
            return (Asked::Nothing, true);
        }
        let Some(at) = pointer.filter(|at| inside(rects.window, *at)) else {
            return (Asked::Nothing, false);
        };
        if input.wheel != 0.0 && inside(rects.viewer, at) {
            self.zoom = (self.zoom * ZOOM_STEP.powf(input.wheel)).clamp(ZOOM.0, ZOOM.1);
        }
        if !input.left_pressed {
            // A right click or the wheel on it is not for what is under.
            return (Asked::Nothing, input.right_pressed || input.wheel != 0.0);
        }
        if inside(rects.close, at) {
            return (Asked::Close, true);
        }
        if inside(rects.reset, at) {
            *self = Self {
                moved: self.moved,
                window: self.window,
                ..Self::new(self.id, self.stand)
            };
            return (Asked::Nothing, true);
        }
        if let Some((id, _, _, blocked)) = rects.buttons.iter().find(|b| inside(b.2, at)) {
            return if *blocked {
                (Asked::Nothing, true)
            } else {
                (Asked::Action(*id), true)
            };
        }
        if inside(rects.viewer, at) {
            self.held = Some(at);
        } else if inside(rects.title, at) {
            self.moving = Some(at);
        }
        (Asked::Nothing, true)
    }

    pub fn paint(
        &self,
        p: &mut Painter,
        view: &View,
        icons: &Icons,
        picture: Option<Handle<Image>>,
        pointer: Option<Vec2>,
    ) {
        let (Some(rects), Some(item)) = (self.rects(view), view.items.get(self.id)) else {
            return;
        };
        let def = view.defs.get(item.def);
        let [x, y, w, h] = rects.window;
        p.rect(x - 4.0, y + 8.0, w + 8.0, h + 6.0, hex(0x000000), 0.35);
        p.rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, hex(0x434a49), 1.0);
        p.rect(x, y, w, h, hex(0x121617), 1.0);
        p.rect(x + 1.0, y + 1.0, w - 2.0, TITLE - 1.0, hex(0x1a1f20), 1.0);
        p.text(
            x + 16.0,
            y + 30.0,
            fitting::name(view.items, view.defs, self.id).to_uppercase(),
            19.0,
            layout::WHITE,
        );
        p.end(
            x + w - 61.0,
            y + 28.0,
            def.category.label().to_uppercase(),
            13.0,
            layout::GREY,
        );
        let [cx, cy, cw, ch] = rects.close;
        let over_close = pointer.is_some_and(|at| inside(rects.close, at));
        if over_close {
            p.rect(cx, cy, cw, ch, hex(0x333936), 1.0);
        }
        p.rect(cx, cy, 1.0, ch, hex(0x434a49), 1.0);
        if let Some(icon) = icons.get("close") {
            p.icon(
                [cx + (cw - 16.0) * 0.5, cy + (ch - 16.0) * 0.5, 16.0, 16.0],
                icon.clone(),
                layout::WHITE,
            );
        }

        // The item, on a backdrop that is lightest behind it.
        let [vx, vy, vw, vh] = rects.viewer;
        p.gradient(
            rects.viewer,
            hex(0x1c2323),
            hex(0x232b2b),
            0.45,
            hex(0x101415),
        );
        if let Some(picture) = picture {
            p.picture(rects.viewer, picture, 0, 1.0);
        }
        p.rect(vx, vy - 1.0, vw, 1.0, hex(0x434a49), 1.0);
        p.rect(vx, vy + vh, vw, 1.0, hex(0x434a49), 1.0);
        let hint = vy + vh - 15.0;
        let mut left = vx + 18.0;
        for (icon, text) in [("rotate", "DRAG TO ROTATE"), ("zoom", "SCROLL TO ZOOM")] {
            if let Some(icon) = icons.get(icon) {
                p.icon([left, hint - 12.0, 14.0, 14.0], icon.clone(), layout::BONE);
            }
            p.text(left + 21.0, hint, text, 12.0, layout::BONE);
            left += 21.0 + text_width(text, 12.0) + 14.0;
            if icon == "rotate" {
                p.rect(left - 8.0, hint - 11.0, 1.0, 13.0, hex(0x59605e), 1.0);
                left += 8.0;
            }
        }
        let over_reset = pointer.is_some_and(|at| inside(rects.reset, at));
        let ink = if over_reset {
            layout::WHITE
        } else {
            layout::BONE
        };
        if let Some(icon) = icons.get("reset") {
            let at = [rects.reset[0] + 2.0, hint - 12.0, 14.0, 14.0];
            p.icon(at, icon.clone(), ink);
        }
        p.text(rects.reset[0] + 23.0, hint, "RESET VIEW", 12.0, ink);

        // The parts, each slot under what it is on: what is in it, or
        // that it is empty, or that something must go there.
        for (index, line) in rects.tree.iter().enumerate() {
            let base = rects.parts + 12.0 + index as f32 * PART_LINE + 14.0;
            let left = x + PAD + f32::from(line.depth) * PART_INDENT;
            p.light(left, base, line.slot.clone(), 14.0, layout::GREY);
            let value = x + PAD + 250.0;
            match (&line.part, line.required) {
                (Some(part), _) => p.text(value, base, part.clone(), 14.0, layout::WHITE),
                (None, true) => p.text(value, base, "Required", 14.0, layout::WARNING),
                (None, false) => p.light(value, base, "empty", 14.0, hex(0x7b8281)),
            }
        }
        if !rects.tree.is_empty() {
            p.rect(
                x + PAD,
                rects.readouts,
                w - PAD * 2.0,
                1.0,
                hex(0x363d3c),
                1.0,
            );
        }

        // Four figures.
        let pack = def.is_pack();
        let weight = view.items.loaded_weight(view.defs, self.id);
        let (cols, rows) = view.items.size(view.defs, self.id);
        let third = if let Some(weapon) = &def.weapon {
            let _ = weapon;
            (
                "STATUS".to_owned(),
                if fitting::is_complete(view.items, view.defs, self.id) {
                    "Complete"
                } else {
                    "Incomplete"
                }
                .to_owned(),
                String::new(),
            )
        } else if pack {
            let held: u32 = view
                .zones(Some(self.id))
                .into_iter()
                .map(|grid| view.used(grid))
                .sum();
            (
                "STORAGE".to_owned(),
                held.to_string(),
                format!("/ {} cells", def.capacity()),
            )
        } else if let Some(holds) = &def.holds {
            // A container: what is in it, of what it holds.
            match item.contents {
                Some(contents) => (
                    "CONTENTS".to_owned(),
                    format!("{:.1} L", contents.litres),
                    format!("{} / {:.0} L", contents.fluid.title(), holds.litres),
                ),
                None => (
                    "CONTENTS".to_owned(),
                    "Empty".to_owned(),
                    format!("/ {:.0} L", holds.litres),
                ),
            }
        } else if let Some(power) = item.power {
            (
                "CHARGE".to_owned(),
                format!("{:.0}%", power * 100.0),
                String::new(),
            )
        } else {
            match (item.charge, &def.detail) {
                (Charge::Uses(left), _) => ("USES".to_owned(), left.to_string(), "left".to_owned()),
                (Charge::Pool(left), _) => (
                    "REMAINING".to_owned(),
                    format!("{left:.0}"),
                    "left".to_owned(),
                ),
                (Charge::None, Some((label, value))) => {
                    (label.to_uppercase(), value.clone(), String::new())
                }
                (Charge::None, None) => (
                    "TYPE".to_owned(),
                    def.category.label().to_owned(),
                    String::new(),
                ),
            }
        };
        let figures = [
            (
                if pack { "LOADED WEIGHT" } else { "WEIGHT" }.to_owned(),
                format!("{weight:.2} kg"),
                String::new(),
            ),
            (
                "SIZE".to_owned(),
                if def.stows() {
                    format!("{cols} × {rows}")
                } else {
                    "Carry only".to_owned()
                },
                String::new(),
            ),
            third,
            // The word a vehicle's condition panel has for it, and what
            // is wrong with a tyre first (handoff V7).
            (
                "CONDITION".to_owned(),
                match item.puncture {
                    Some(left) if left <= 0.0 => "Flat".to_owned(),
                    Some(_) => "Leaking".to_owned(),
                    None => crate::vehicle::wear::health::item_word(item.condition).to_owned(),
                },
                format!("{:.0}%", item.condition),
            ),
        ];
        let top = rects.readouts;
        let column = (w - PAD * 2.0) / 4.0;
        for (index, (label, value, unit)) in figures.into_iter().enumerate() {
            let left = x + PAD + index as f32 * column;
            if index > 0 {
                p.rect(left - 18.0, top + 18.0, 1.0, 40.0, hex(0x363d3c), 1.0);
            }
            p.text(left, top + 30.0, label, 12.0, layout::GREY);
            let after = left + text_width(&value, 18.0) * 0.95 + 6.0;
            let ink = if value == "Incomplete" {
                layout::WARNING
            } else {
                layout::WHITE
            };
            p.text(left, top + 55.0, value, 18.0, ink);
            if !unit.is_empty() {
                p.light(after, top + 55.0, unit, 14.0, layout::GREY);
            }
            if index == 3 {
                // The condition as a bar as well.
                let share = (item.condition / 100.0).clamp(0.0, 1.0);
                p.rect(after + 4.0, top + 47.0, 54.0, 4.0, hex(0x363d3c), 1.0);
                p.rect(
                    after + 4.0,
                    top + 47.0,
                    54.0 * share,
                    4.0,
                    hex(0xc9cdbf),
                    1.0,
                );
            }
        }
        p.rect(x + PAD, rects.text, w - PAD * 2.0, 1.0, hex(0x363d3c), 1.0);

        // Which one it is, then what the definition says of it.
        let heading = match (def.finish_name(item.finish), pack) {
            (Some(finish), true) => format!("{finish}   /   {:.2} kg empty", def.weight_kg),
            (Some(finish), false) => finish.to_owned(),
            (None, true) => format!("{:.2} kg empty", def.weight_kg),
            (None, false) => match &def.weapon {
                // A weapon: its class, its calibre and how it fires.
                Some(weapon) => {
                    let modes: Vec<&str> =
                        weapon.fire_modes.iter().map(|mode| mode.label()).collect();
                    let at = fitting::fire_mode(view.items, view.defs, self.id)
                        .map_or(String::new(), |mode| format!(" (at {})", mode.label()));
                    format!(
                        "{}   /   {}   /   {}{at}",
                        weapon.class.label(),
                        weapon.calibre_name.as_ref().unwrap_or(&weapon.calibre),
                        modes.join(", ")
                    )
                }
                None => match &def.ammo {
                    // A round: its load and what it does.
                    Some(ammo) => format!(
                        "{}   /   {:.0} m/s   /   damage {:.0}   /   penetration {:.0}{}",
                        ammo.load,
                        ammo.velocity_ms,
                        ammo.damage,
                        ammo.penetration,
                        if ammo.tracer.is_some() {
                            "   /   tracer"
                        } else {
                            ""
                        }
                    ),
                    None => def.label.clone(),
                },
            },
        };
        p.text(
            x + PAD,
            rects.text + 20.0 + 15.0,
            heading,
            16.0,
            layout::WHITE,
        );
        for (index, line) in rects.lines.iter().enumerate() {
            let base = rects.text + 20.0 + 18.0 + 8.0 + 16.0 + index as f32 * LINE;
            p.light(x + PAD, base, line.clone(), 16.0, hex(0xc2c6c0));
        }

        if !rects.buttons.is_empty() {
            let bar = rects.bar;
            p.rect(x + 1.0, bar, w - 2.0, y + h - bar - 1.0, hex(0x1a1f20), 1.0);
            p.rect(x + 1.0, bar, w - 2.0, 1.0, hex(0x434a49), 1.0);
            for (id, label, at, blocked) in &rects.buttons {
                menu::button(
                    p,
                    *at,
                    label,
                    icons.get(menu::icon_of(*id)),
                    *id == ActionId::Drop,
                    *blocked,
                    pointer,
                );
            }
        }
        p.outline(x, y, w, h, hex(0x59605e), 1.0);
    }
}

/// What is on a stand: the inspector's item, the camera on it and the
/// picture it draws.
struct Shown {
    id: ItemId,
    scene: String,
    subject: Entity,
    camera: Entity,
    image: Handle<Image>,
    /// Frames it has been drawn.
    drawn: u32,
}

/// The inspectors' stands, by number, and the lamps they share while any
/// is in use.
#[derive(Resource, Default)]
pub struct Viewer {
    stands: BTreeMap<u8, Shown>,
    lamps: Vec<Entity>,
}

impl Viewer {
    /// An inspector's live picture, once its item has been drawn.
    pub fn picture(&self, inspector: &Inspector) -> Option<Handle<Image>> {
        self.stands
            .get(&inspector.stand)
            .filter(|shown| shown.id == inspector.id && shown.drawn >= SETTLE_FRAMES)
            .map(|shown| shown.image.clone())
    }
}

/// Opens an item's inspector, or brings the one it has to the front. One
/// more than there are stands for closes the one longest untouched.
pub fn open(inspectors: &mut Vec<Inspector>, id: ItemId) {
    if let Some(index) = inspectors.iter().position(|open| open.id == id) {
        let inspector = inspectors.remove(index);
        inspectors.push(inspector);
        return;
    }
    if inspectors.len() >= MOST {
        inspectors.remove(0);
    }
    let stand = (FIRST_STAND..)
        .find(|stand| inspectors.iter().all(|open| open.stand != *stand))
        .unwrap_or(FIRST_STAND);
    let mut inspector = Inspector::new(id, stand);
    // The first is in the middle of the screen; each next one is set off
    // from where the last one opened.
    inspector.moved = Vec2::splat(CASCADE * ((stand - FIRST_STAND) as usize % MOST) as f32);
    inspectors.push(inspector);
}

/// Works the open inspectors for a frame, the front one first. Says
/// what one of them asked to have done, and whether the frame's presses
/// were theirs.
pub fn act(
    inspectors: &mut Vec<Inspector>,
    view: &View,
    input: &GearInput,
) -> (Option<(ItemId, ActionId)>, bool) {
    // One goes with its item.
    inspectors.retain(|open| view.reach(open.id));
    // One that is being turned or moved has the pointer wherever it is.
    let order: Vec<usize> = match inspectors.iter().position(Inspector::busy) {
        Some(busy) => vec![busy],
        None => (0..inspectors.len()).rev().collect(),
    };
    for index in order {
        let (asked, took) = inspectors[index].act(view, input);
        let id = inspectors[index].id;
        match asked {
            Asked::Close => {
                inspectors.remove(index);
                return (None, took);
            }
            Asked::Action(action) => {
                let inspector = inspectors.remove(index);
                inspectors.push(inspector);
                return (Some((id, action)), true);
            }
            Asked::Nothing if took => {
                // A press on one brings it to the front.
                if input.left_pressed {
                    let inspector = inspectors.remove(index);
                    inspectors.push(inspector);
                }
                return (None, true);
            }
            Asked::Nothing => {}
        }
    }
    (None, false)
}

/// The front inspector the pointer is on.
pub fn at(inspectors: &[Inspector], pointer: Vec2) -> Option<&Inspector> {
    inspectors.iter().rev().find(|open| open.covers(pointer))
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Viewer>()
        .add_systems(Update, show.after(super::GearSystems::Act));
}

/// Keeps the stands as the inspectors want them: each one's item on its
/// stand, turned and framed, and nothing where no inspector is.
#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    gear: Res<Gear>,
    mut viewer: ResMut<Viewer>,
    items: Res<Items>,
    (defs, room): (Res<Definitions>, Res<studio::Studio>),
    mut images: ResMut<Assets<Image>>,
    children: Query<&Children>,
    bare: Query<(), (With<Mesh3d>, Without<RenderLayers>)>,
    lit: Query<(), (With<Mesh3d>, With<RenderLayers>)>,
    mut places: Query<&mut Transform>,
    mut projections: Query<&mut Projection>,
) {
    let viewer = &mut *viewer;
    let open: &[Inspector] = if gear.open { &gear.inspectors } else { &[] };
    // The lamps are lit for the Modding window's stand as well.
    let lit_for = !open.is_empty() || (gear.open && gear.modding.is_some());
    // A stand whose inspector has gone, or shows something else now, is
    // cleared.
    let stale: Vec<u8> = viewer
        .stands
        .iter()
        .filter(|(stand, shown)| {
            !open
                .iter()
                .any(|inspector| inspector.stand == **stand && inspector.id == shown.id)
        })
        .map(|(stand, _)| *stand)
        .collect();
    for stand in stale {
        if let Some(shown) = viewer.stands.remove(&stand) {
            commands.entity(shown.subject).despawn();
            commands.entity(shown.camera).despawn();
            images.remove(&shown.image);
        }
    }
    if !lit_for {
        for lamp in viewer.lamps.drain(..) {
            commands.entity(lamp).despawn();
        }
        return;
    }
    if viewer.lamps.is_empty() {
        viewer.lamps = studio::lamps()
            .into_iter()
            .map(|lamp| commands.spawn(lamp).id())
            .collect();
    }

    for inspector in open {
        let Some(item) = items.get(inspector.id) else {
            continue;
        };
        let def = defs.get(item.def);
        let (models, hidden) = def.look(item);
        let scene = &models.inventory;
        // What is put together from parts is shown as it is, and framed
        // by the whole of it.
        let spec = def.assembles().then(|| Spec::of(&items, &defs, item.id));
        let bounds = match &spec {
            Some(spec) => spec.bounds(&defs),
            None => defs.bounds(scene),
        };
        let Some(bounds) = bounds else {
            continue;
        };
        // Framed by its longest diagonal, so it fits however it is turned.
        let size = bounds.size();
        let height = size.length().max(1e-3) / FILL / inspector.zoom;
        // As wide as the place it is shown in, which is lower above a
        // list of parts: the picture is stretched to that place, so what
        // is drawn into it must be of that shape or it comes out squashed.
        let shown_height = if fitting::slots(&items, &defs, inspector.id).is_empty() {
            VIEW
        } else {
            PARTS_VIEW
        };
        let width = height * (WIDTH - 2.0) / shown_height;
        // A weapon starts as it lies in its cells: its muzzle to the left.
        let facing = if spec.is_some() {
            thumbs::side_on()
        } else {
            thumbs::facing(size)
        };
        let rotation =
            Quat::from_rotation_x(inspector.pitch) * Quat::from_rotation_y(inspector.yaw) * facing;
        let at = studio::turned(inspector.stand, bounds.centre(), rotation);

        // Another pose of the same item is another scene: the stand is
        // set again.
        if viewer
            .stands
            .get(&inspector.stand)
            .is_some_and(|shown| shown.scene != *scene)
            && let Some(shown) = viewer.stands.remove(&inspector.stand)
        {
            commands.entity(shown.subject).despawn();
            commands.entity(shown.camera).despawn();
            images.remove(&shown.image);
        }
        let shown = viewer.stands.entry(inspector.stand).or_insert_with(|| {
            let image = images.add(studio::picture(PICTURE));
            let camera = studio::camera(&room, inspector.stand, image.clone(), width, height);
            Shown {
                id: inspector.id,
                scene: scene.clone(),
                subject: match spec {
                    // It follows the instance: a part taken off while it
                    // is looked at goes from the stand as well.
                    Some(spec) => commands.spawn(assembly(spec, Some(inspector.id), at)).id(),
                    None => commands
                        .spawn((item_scene(scene, at), Hidden(hidden.clone())))
                        .id(),
                },
                camera: commands.spawn(camera).id(),
                image,
                drawn: 0,
            }
        });
        if let Ok(mut projection) = projections.get_mut(shown.camera) {
            *projection = studio::projection(width, height);
        }
        if let Ok(mut place) = places.get_mut(shown.subject) {
            *place = at;
        }
        let mut any = false;
        for entity in children.iter_descendants(shown.subject) {
            if bare.contains(entity) {
                commands.entity(entity).insert(studio::layers());
            }
            any |= lit.contains(entity);
        }
        shown.drawn = if any { shown.drawn + 1 } else { 0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Several inspectors are open at once, each on a stand of its own;
    /// asking for one that is open brings it to the front, and one more
    /// than there is room for closes the one longest untouched.
    #[test]
    fn inspectors_open_side_by_side() {
        let mut open_now = Vec::new();
        for id in 1..=3 {
            open(&mut open_now, ItemId(id));
        }
        let ids = |open_now: &[Inspector]| open_now.iter().map(|i| i.id.0).collect::<Vec<_>>();
        assert_eq!(ids(&open_now), [1, 2, 3]);
        open(&mut open_now, ItemId(1));
        assert_eq!(ids(&open_now), [2, 3, 1]);
        assert_eq!(open_now.len(), 3);
        for id in 4..=7 {
            open(&mut open_now, ItemId(id));
        }
        assert_eq!(open_now.len(), MOST);
        assert_eq!(ids(&open_now), [3, 1, 4, 5, 6, 7]);
        let mut stands: Vec<u8> = open_now.iter().map(|i| i.stand).collect();
        stands.sort_unstable();
        stands.dedup();
        assert_eq!(stands.len(), MOST, "no two share a stand");
        assert!(stands.iter().all(|stand| *stand >= FIRST_STAND));
        // The first opens in the middle; the next are set off from it.
        assert_eq!(
            open_now.iter().find(|i| i.id.0 == 1).unwrap().moved,
            Vec2::ZERO
        );
        assert_ne!(
            open_now.iter().find(|i| i.id.0 == 3).unwrap().moved,
            Vec2::ZERO
        );
    }

    /// The front one under the pointer is the one that answers it.
    #[test]
    fn the_front_inspector_has_the_pointer() {
        let mut open_now = Vec::new();
        open(&mut open_now, ItemId(1));
        open(&mut open_now, ItemId(2));
        open_now[0].window = [100.0, 100.0, 400.0, 400.0];
        open_now[1].window = [300.0, 300.0, 400.0, 400.0];
        assert_eq!(
            at(&open_now, Vec2::new(350.0, 350.0)).unwrap().id,
            ItemId(2)
        );
        assert_eq!(
            at(&open_now, Vec2::new(150.0, 150.0)).unwrap().id,
            ItemId(1)
        );
        assert!(at(&open_now, Vec2::new(50.0, 50.0)).is_none());
    }
}
