/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Modding window on the canvas, to the numbers of
//! `docs/ui/gear/modding/README.md` ("Modding geometry", "Type",
//! "Colours and states") and of the prototype's `src/theme.css`, which
//! the README's tables are a digest of.

use bevy::prelude::*;

use crate::weapon::{
    recoil::{self, RecoilTuning},
    wear::{self, WearTuning},
};

use super::{
    super::{
        canvas::{Painter, hex},
        hand::text_width,
        layout::inside,
        menu::{self, Icons},
        thumbs::{Thumb, Thumbs},
    },
    CELL, Cell, FOOTER, HELP, LIST_ROW, Modding, Picture, READOUTS, RowKind, SIZE, TITLE, floating,
};
use crate::inventory::{
    fitting,
    instance::{ItemId, Items},
    modding::{self, Readout},
    storage::View,
};

const BODY: Color = hex(0x121617);
const HEAD: Color = hex(0x222829);
const EDGE: Color = hex(0x59605e);
const RULE: Color = hex(0x434a49);
const MODEL: Color = hex(0x242929);
const FOOT: Color = hex(0x1a1f20);
const PRIMARY: Color = hex(0xf1efe6);
const TEXT: Color = hex(0xd4d5cb);
const SECOND: Color = hex(0xa1a9a7);
const AMBER: Color = hex(0xcfaa5a);
const RUST: Color = hex(0xdf8167);
const BETTER: Color = hex(0x98ce80);
const WORSE: Color = hex(0xf28b72);
const HOVER: Color = hex(0x333936);
/// Mixed-case text runs narrower than the capitals `text_width` is for.
const MIXED: f32 = 0.86;

/// The largest rectangle of a picture's shape in the middle of `at`.
fn contain(at: [f32; 4], aspect: f32) -> [f32; 4] {
    let [x, y, w, h] = at;
    let (pw, ph) = if aspect >= w / h {
        (w, w / aspect.max(1e-3))
    } else {
        (h * aspect, h)
    };
    [x + (w - pw) * 0.5, y + (h - ph) * 0.5, pw, ph]
}

fn better_or_worse(change: f32) -> Color {
    // Less weight and fewer cells are better.
    if change < 0.0 {
        BETTER
    } else if change > 0.0 {
        WORSE
    } else {
        SECOND
    }
}

/// The instances of a tree with how deep each is, in the tree's order.
fn tree(items: &Items, view: &View, root: ItemId) -> Vec<(u8, ItemId)> {
    let mut lines = vec![(0, root)];
    lines.extend(
        fitting::slots(items, view.defs, root)
            .into_iter()
            .filter_map(|slot| Some((slot.depth + 1, slot.part?))),
    );
    lines
}

impl Modding {
    fn thumb<'a>(&self, view: &View, thumbs: &'a Thumbs, picture: &Picture) -> Option<&'a Thumb> {
        match picture {
            Picture::Item(id) => thumbs.of_item(view.items, view.defs, view.items.get(*id)?),
            Picture::Parts(spec) => thumbs.of_parts(view.defs, spec),
            Picture::Nothing => None,
        }
    }

    pub fn paint(
        &self,
        p: &mut Painter,
        view: &View,
        (thumbs, icons): (&Thumbs, &Icons),
        tuning: (&RecoilTuning, &WearTuning),
        picture: Option<Handle<Image>>,
        pointer: Option<Vec2>,
    ) {
        let Some(item) = view.items.get(self.root) else {
            return;
        };
        let def = view.defs.get(item.def);
        let [x, y, w, h] = self.window();
        // With a list open only the list answers the pointer.
        let free = pointer.filter(|_| self.list.is_none());

        // The veil over the screen, the shadow and the frame.
        p.rect(-2000.0, -1000.0, 5920.0, 3080.0, hex(0x040607), 0.41);
        p.rect(x - 4.0, y + 8.0, w + 8.0, h + 6.0, hex(0x000000), 0.6);
        p.rect(x, y, w, h, BODY, 1.0);

        // The title.
        p.rect(x + 1.0, y + 1.0, w - 2.0, TITLE - 1.0, HEAD, 1.0);
        p.text(x + 16.0, y + 31.0, "MODDING", 19.0, PRIMARY);
        let after = x + 16.0 + text_width("MODDING", 19.0) + 16.0;
        p.rect(after, y + 14.0, 1.0, 20.0, EDGE, 1.0);
        p.text(
            after + 17.0,
            y + 30.0,
            def.label.to_uppercase(),
            16.0,
            SECOND,
        );
        p.rect(x + 1.0, y + TITLE - 1.0, w - 2.0, 1.0, hex(0x454c4b), 1.0);
        let close = self.close_rect();
        if free.is_some_and(|at| inside(close, at)) {
            p.rect(
                close[0],
                close[1],
                close[2],
                close[3] - 1.0,
                hex(0x53352f),
                1.0,
            );
        }
        p.rect(close[0], close[1], 1.0, close[3] - 1.0, hex(0x414846), 1.0);
        if let Some(icon) = icons.get("close") {
            p.icon(
                [
                    close[0] + (close[2] - 18.0) * 0.5,
                    close[1] + (close[3] - 18.0) * 0.5,
                    18.0,
                    18.0,
                ],
                icon.clone(),
                PRIMARY,
            );
        }

        self.paint_readouts(p, view, tuning, free);
        self.paint_view(p, view, thumbs, picture, free);

        // The footer.
        let foot = y + h - FOOTER;
        p.rect(x + 1.0, foot, w - 2.0, FOOTER - 1.0, FOOT, 1.0);
        p.rect(x + 1.0, foot, w - 2.0, 1.0, RULE, 1.0);
        let (said, warn) = match &self.note {
            Some((said, warn)) => (said.as_str(), *warn),
            None => (HELP, false),
        };
        p.light(
            x + 16.0,
            foot + 36.0,
            said,
            15.0,
            if warn { RUST } else { SECOND },
        );
        for (rect, label) in
            self.footer_buttons()
                .into_iter()
                .zip(["Reset view", "Inspect", "Close"])
        {
            menu::button(p, rect, label, None, false, false, free);
        }
        p.outline(x, y, w, h, EDGE, 1.0);

        self.paint_list(p, view, thumbs);
    }

    /// The left column: what it is, whether it is whole, its figures, the
    /// tree of what is fitted and the buttons for what moves.
    fn paint_readouts(
        &self,
        p: &mut Painter,
        view: &View,
        (recoil, wear): (&RecoilTuning, &WearTuning),
        pointer: Option<Vec2>,
    ) {
        let Some(item) = view.items.get(self.root) else {
            return;
        };
        let def = view.defs.get(item.def);
        let at = self.origin();
        let (x, top) = (at.x + 1.0, at.y + TITLE);
        let left = x + 20.0;
        let right = x + READOUTS - 1.0 - 20.0;
        p.rect(
            x + READOUTS - 1.0,
            top,
            1.0,
            SIZE.y - TITLE - FOOTER,
            RULE,
            1.0,
        );

        // What a row of the list would make of it is shown beside what
        // it is.
        let preview = self.list.as_ref().and_then(|list| list.preview.as_ref());
        let shown = preview.map_or(view.items, |planned| &planned.items);
        // A worn barrel shoots wider and slower than its figures
        // (handoff W6).
        let read = |items: &Items| {
            let read = modding::readout(items, view.defs, self.root);
            let worn = wear::worn(items, view.defs, wear, self.root);
            Readout {
                accuracy_moa: read.accuracy_moa.map(|moa| moa * worn.group),
                velocity_ms: read.velocity_ms.map(|speed| speed * worn.speed),
                ..read
            }
        };
        let now = read(view.items);
        let then = read(shown);

        p.text(
            left,
            top + 39.0,
            fitting::name(view.items, view.defs, self.root),
            20.0,
            PRIMARY,
        );
        let class = match &def.weapon {
            Some(weapon) => format!(
                "{}   /   {}",
                weapon.class.label(),
                weapon.calibre_name.as_ref().unwrap_or(&weapon.calibre)
            ),
            None => def.category.label().to_owned(),
        };
        p.text(left, top + 60.0, class.to_uppercase(), 13.0, SECOND);
        if then.missing.is_empty() {
            p.light(left, top + 90.0, "Complete", 15.0, PRIMARY);
        } else {
            let missing = format!("Missing {}", then.missing.join(", "));
            p.light(left, top + 90.0, missing, 15.0, AMBER);
        }

        // The figures, between two rules.
        let cells = |read: &Readout| f32::from(read.size.0) * f32::from(read.size.1);
        let size = |read: &Readout| format!("{} × {}", read.size.0, read.size.1);
        let kg = |read: &Readout| format!("{:.2}", read.weight);
        let dash = "—".to_owned();
        let moa = |read: &Readout| {
            read.accuracy_moa
                .map_or(dash.clone(), |moa| format!("{moa:.1}"))
        };
        let speed = |read: &Readout| {
            read.velocity_ms
                .map_or(dash.clone(), |speed| format!("{speed:.0}"))
        };
        let kick_now = recoil::readout(recoil, view.items, view.defs, self.root);
        let kick_then = recoil::readout(recoil, shown, view.defs, self.root);
        let kick = |read: &Option<(f32, f32)>| {
            read.map_or(dash.clone(), |(rise, turn)| {
                format!("{rise:.1} / {turn:.1}")
            })
        };
        let figures: [(&str, String, String, &str, f32); 6] = [
            (
                "Weight",
                kg(&now),
                kg(&then),
                "kg",
                then.weight - now.weight,
            ),
            (
                "Size",
                size(&now),
                size(&then),
                "cells",
                cells(&then) - cells(&now),
            ),
            // Nothing works this one out yet (handoff W2, step 4).
            ("Ergonomics", dash.clone(), dash.clone(), "", 0.0),
            // The rise and the turn of a shot, aimed and standing, with
            // the reference load (handoff W5): less is better.
            (
                "Recoil",
                kick(&kick_now),
                kick(&kick_then),
                if kick_now.or(kick_then).is_some() {
                    "deg"
                } else {
                    ""
                },
                kick_then.map_or(0.0, |(rise, _)| rise) - kick_now.map_or(0.0, |(rise, _)| rise),
            ),
            // A tighter group is better; so is a faster bullet.
            (
                "Accuracy",
                moa(&now),
                moa(&then),
                if now.accuracy_moa.or(then.accuracy_moa).is_some() {
                    "MOA"
                } else {
                    ""
                },
                then.accuracy_moa.unwrap_or(0.0) - now.accuracy_moa.unwrap_or(0.0),
            ),
            (
                "Muzzle velocity",
                speed(&now),
                speed(&then),
                if now.velocity_ms.or(then.velocity_ms).is_some() {
                    "m/s"
                } else {
                    ""
                },
                now.velocity_ms.unwrap_or(0.0) - then.velocity_ms.unwrap_or(0.0),
            ),
        ];
        let width = READOUTS - 1.0 - 40.0;
        p.rect(left, top + 107.0, width, 1.0, RULE, 1.0);
        p.rect(left, top + 262.0, width, 1.0, RULE, 1.0);
        for (index, (name, old, new, unit, change)) in figures.into_iter().enumerate() {
            let base = top + 119.0 + 22.0 * index as f32 + 16.0;
            p.light(left, base, name, 15.0, SECOND);
            let differs = old != new;
            let mut end = right;
            if !unit.is_empty() {
                p.end(end, base, unit, 15.0, PRIMARY);
                end -= text_width(unit, 15.0) * MIXED + 5.0;
            }
            let ink = if differs {
                better_or_worse(change)
            } else {
                PRIMARY
            };
            p.end(end, base, new.clone(), 15.0, ink);
            if differs {
                end -= text_width(&new, 15.0) * MIXED + 4.0;
                p.light_end(end, base, format!("{old} >"), 15.0, SECOND);
            }
        }

        // The tree of what is fitted, as the row would leave it.
        p.text(left, top + 290.0, "FITTED PARTS", 13.0, SECOND);
        for (index, (depth, id)) in tree(shown, view, self.root).into_iter().enumerate() {
            let base = top + 300.0 + 18.0 * index as f32 + 13.0;
            let label = shown
                .get(id)
                .map_or("", |item| view.defs.get(item.def).label.as_str());
            let indent = left + 13.0 * f32::from(depth);
            if depth == 0 {
                p.text(indent, base, label, 14.0, PRIMARY);
            } else {
                p.rect(indent, base - 5.0, 8.0, 1.0, EDGE, 1.0);
                p.light(indent + 15.0, base, label, 14.0, TEXT);
            }
        }

        // What folds, extends and rises.
        let poses = self.poses(view);
        for (button, rect) in poses.iter().zip(self.pose_rects(poses.len())) {
            let [bx, by, bw, bh] = rect;
            let over = pointer.is_some_and(|at| inside(rect, at));
            p.rect(bx, by, bw, bh, if over { HOVER } else { FOOT }, 1.0);
            p.outline(bx, by, bw, bh, hex(0x49514f), 1.0);
            p.light_middle(
                bx + bw * 0.5,
                by + 20.0,
                button.label.clone(),
                14.0,
                PRIMARY,
            );
        }
    }

    /// The weapon, the lines and the cells.
    fn paint_view(
        &self,
        p: &mut Painter,
        view: &View,
        thumbs: &Thumbs,
        picture: Option<Handle<Image>>,
        pointer: Option<Vec2>,
    ) {
        let rect = self.view_rect();
        let [vx, vy, vw, vh] = rect;
        let corner = Vec2::new(vx, vy);
        p.rect(vx, vy, vw, vh, MODEL, 1.0);
        if let Some(picture) = picture {
            p.picture(rect, picture, 0, 1.0);
        }
        // One line is traced in amber: the open list's, else the one
        // under the pointer, else the one the keys are on.
        let open = self.list.as_ref().map(|list| list.key);
        let under = pointer.and_then(|at| self.cell_at(at)).map(|cell| cell.key);
        let traced = open.or(under).or(self.focus);

        p.clip(vx, vy, vw, vh);
        for cell in &self.cells {
            let line = floating::leader(cell.at, cell.point);
            let (from, to) = (corner + line.from, corner + line.to);
            let tracked = traced == Some(cell.key);
            let (ink, strength) = if tracked {
                (AMBER, 1.0)
            } else if cell.away {
                (SECOND, 0.3)
            } else {
                (SECOND, 0.78)
            };
            let stroke = ink.with_alpha(if tracked { 1.0 } else { strength * 0.68 });
            if line.inside {
                p.line(from, to, stroke, if tracked { 1.5 } else { 1.0 });
                p.rect(to.x - 3.5, to.y - 3.5, 7.0, 7.0, BODY, strength);
                p.rect(to.x - 2.5, to.y - 2.5, 5.0, 5.0, ink, strength);
            } else {
                // Its point is out of view: dashes to the edge, and no
                // end drawn where there is none.
                p.dashed_line(from, to, stroke, 4.0);
            }
        }
        for cell in &self.cells {
            let lit = under == Some(cell.key) || (open.is_none() && self.focus == Some(cell.key));
            self.paint_cell(p, view, thumbs, cell, corner, lit, open == Some(cell.key));
        }
        p.unclip();
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_cell(
        &self,
        p: &mut Painter,
        view: &View,
        thumbs: &Thumbs,
        cell: &Cell,
        corner: Vec2,
        lit: bool,
        chosen: bool,
    ) {
        let at = corner + cell.at;
        let (x, y) = (at.x - CELL * 0.5, at.y - CELL * 0.5);
        let filled = cell.part.is_some();
        let need = cell.required && !filled;
        // A cell whose point is out of view is drawn fainter.
        let out = cell.point.x < 0.0
            || cell.point.y < 0.0
            || cell.point.x > floating::VIEW.x
            || cell.point.y > floating::VIEW.y;
        let faint = if out && !lit && !chosen { 0.72 } else { 1.0 };
        let (fill, alpha) = if lit {
            (HOVER, 1.0)
        } else if filled {
            (hex(0x15191a), 0.92)
        } else {
            (BODY, 0.79)
        };
        p.rect(x, y, CELL, CELL, fill, alpha * faint);
        let edge = if chosen || need {
            AMBER
        } else if lit {
            PRIMARY
        } else {
            hex(0x424847)
        };
        p.outline(x, y, CELL, CELL, edge, faint);
        if chosen {
            p.rect(x + 1.0, y + 1.0, 2.0, CELL - 2.0, AMBER, 1.0);
        }
        let thumb = cell
            .picture
            .as_ref()
            .and_then(|spec| thumbs.of_parts(view.defs, spec));
        if let Some(thumb) = thumb {
            let place = contain([x + 4.0, y + 4.0, 54.0, 54.0], thumb.aspect);
            p.picture(place, thumb.image.clone(), 0, faint);
        }

        // The label, upright, on the side of the cell away from the
        // weapon.
        let label = cell.label.to_uppercase();
        let ink = if chosen {
            AMBER
        } else if lit {
            PRIMARY
        } else if filled {
            TEXT
        } else {
            SECOND
        };
        let wide = text_width(&label, 12.0).max(if need {
            text_width("Required", 12.0) * MIXED
        } else {
            0.0
        }) + 8.0;
        let tall = if need { 31.0 } else { 18.0 };
        let top = if cell.at.y < cell.point.y {
            y - 3.0 - tall
        } else {
            y + CELL + 3.0
        };
        p.rect(at.x - wide * 0.5, top, wide, tall, MODEL, 0.9 * faint);
        p.middle(at.x, top + 13.0, label, 12.0, ink.with_alpha(faint));
        if need {
            p.light_middle(at.x, top + 26.0, "Required", 12.0, AMBER);
        }
    }

    /// The open list: the slot's name, and a row for what can be done
    /// with what is on it and for every part that fits.
    fn paint_list(&self, p: &mut Painter, view: &View, thumbs: &Thumbs) {
        let (Some(list), Some([x, y, w, h])) = (&self.list, self.list_rect()) else {
            return;
        };
        p.rect(x - 3.0, y + 6.0, w + 6.0, h + 6.0, hex(0x000000), 0.6);
        p.rect(x, y, w, h, hex(0x151919), 1.0);
        if list.rows.is_empty() {
            p.light(
                x + 12.0,
                y + LIST_ROW + 28.0,
                "No parts for this slot within reach.",
                13.0,
                SECOND,
            );
        }
        p.clip(x + 1.0, y + LIST_ROW, w - 2.0, h - LIST_ROW - 1.0);
        for (index, row) in list.rows.iter().enumerate() {
            let top = y + LIST_ROW * (1 + index) as f32 - list.scroll;
            p.rect(x + 1.0, top, w - 2.0, 1.0, HOVER, 1.0);
            let here = list.lit == Some(index);
            if here {
                p.rect(x + 1.0, top + 1.0, w - 2.0, LIST_ROW - 1.0, HOVER, 1.0);
                p.rect(x + 1.0, top + 1.0, 2.0, LIST_ROW - 1.0, AMBER, 1.0);
            }
            let denied = row.refused.is_some();
            if let Some(thumb) = self.thumb(view, thumbs, &row.picture) {
                let place = contain([x + 10.0, top + 4.0, 38.0, 38.0], thumb.aspect);
                let alpha = if denied { 0.55 } else { 1.0 };
                p.picture(place, thumb.image.clone(), 0, alpha);
            }
            let ink = if denied {
                hex(0x929b98)
            } else if row.kind == RowKind::Remove {
                RUST
            } else {
                PRIMARY
            };
            let name = x + 56.0;
            if row.from.is_empty() {
                p.text(name, top + 28.0, row.label.clone(), 15.0, ink);
            } else {
                p.text(name, top + 20.0, row.label.clone(), 15.0, ink);
                p.light(name, top + 36.0, row.from.clone(), 13.0, SECOND);
            }
            let end = x + w - 11.0;
            if let Some(reason) = &row.refused {
                // Up to 92 pixels wide: a long reason takes two lines.
                let lines = menu::wrap(reason, 13.0, 92.0);
                let first = if lines.len() > 1 { 20.0 } else { 28.0 };
                for (line, text) in lines.iter().take(2).enumerate() {
                    p.light_end(
                        end,
                        top + first + 16.0 * line as f32,
                        text.clone(),
                        13.0,
                        hex(0xb2b9b5),
                    );
                }
            } else if let Some((kg, cells)) = row.delta {
                // Rounded as it is shown, so nothing is "-0.00".
                let kg = (kg * 100.0).round() / 100.0;
                let kg = if kg == 0.0 { 0.0 } else { kg };
                p.light_end(
                    end,
                    top + 20.0,
                    format!("{kg:+.2} kg"),
                    13.0,
                    better_or_worse(kg),
                );
                p.light_end(
                    end,
                    top + 36.0,
                    format!("{cells:+} cells"),
                    13.0,
                    better_or_worse(cells as f32),
                );
            }
        }
        p.unclip();
        // The heading stays where it is over the rows.
        p.rect(x + 1.0, y + 1.0, w - 2.0, LIST_ROW - 1.0, HEAD, 1.0);
        p.text(x + 12.0, y + 28.0, list.title.to_uppercase(), 13.0, PRIMARY);
        p.outline(x, y, w, h, hex(0x565c59), 1.0);
    }
}
