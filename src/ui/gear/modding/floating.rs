/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where the floating cells of the Modding window go
//! (`docs/ui/gear/modding/README.md`, "Attachment projection and
//! placement"; the prototype's `src/floating.js`, ported). All of it is
//! arithmetic in the view's own 978 by 652 plane: a cell is given a place
//! it would like from the point it belongs to and the way the weapon is
//! turned, the cells are pushed clear of the weapon's outline and of each
//! other, and a line is cut from each cell to its point. The points never
//! move: only the cells do.
//!
//! The prototype looks at the weapon's right side and the game at its
//! left, so the offsets and the fan in the data are the prototype's with
//! their horizontal sign turned, and the formula below is its formula
//! seen in a mirror.

use bevy::prelude::*;

/// The view's plane.
pub const VIEW: Vec2 = Vec2::new(978.0, 652.0);
/// Where a cell's middle may be.
const KEEP: (Vec2, Vec2) = (Vec2::new(54.0, 63.0), Vec2::new(924.0, 584.0));
/// How far apart two cells are kept, across and down.
const APART: Vec2 = Vec2::new(94.0, 104.0);
/// The region of a cell that the last pass keeps wholly clear.
const CLEAR: Vec2 = Vec2::new(92.0, 101.0);
/// How far a point may have moved for its cell to remember where it was,
/// and how much of where it was it keeps.
const NEAR: f32 = 135.0;
const KEPT: f32 = 0.58;

/// How the weapon is seen: turned about the vertical and tipped, radians,
/// and how much it is enlarged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Seen {
    pub const HOME: Self = Self {
        yaw: 0.0,
        pitch: 0.0,
        zoom: 1.0,
    };
}

/// A cell to be placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    /// Where its point is drawn.
    pub point: Vec2,
    /// Where it would like to be from its point, side-on.
    pub offset: Vec2,
    /// Its place in the fan the cells open into end-on.
    pub fan: f32,
}

/// A cell that has been placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The middle of the cell.
    pub at: Vec2,
    /// Where its point was when it was placed.
    pub point: Vec2,
}

/// A piece of the weapon's outline: left, top, right, bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    pub min: Vec2,
    pub max: Vec2,
}

fn keep(at: Vec2) -> Vec2 {
    at.clamp(KEEP.0, KEEP.1)
}

struct Cell {
    at: Vec2,
    aim: Vec2,
    side: f32,
}

/// Pushes a cell out of an obstacle the shortest way that stays in view.
fn repel(cell: &mut Cell, obstacle: &Obstacle) {
    let left = cell.at.x - obstacle.min.x + 42.0;
    let right = obstacle.max.x - cell.at.x + 42.0;
    let up = cell.at.y - obstacle.min.y + 53.0;
    let down = obstacle.max.y - cell.at.y + 53.0;
    if left.min(right).min(up).min(down) <= 0.0 {
        return;
    }
    let far = f32::INFINITY;
    let ways = [
        if cell.at.x - left > 53.0 { left } else { far },
        if cell.at.x + right < VIEW.x - 53.0 {
            right
        } else {
            far
        },
        if cell.at.y - up > 62.0 { up } else { far },
        if cell.at.y + down < VIEW.y - 67.0 {
            down
        } else {
            far
        },
    ];
    let least = ways.into_iter().fold(far, f32::min);
    if least == far {
        return;
    }
    if least == ways[0] {
        cell.at.x -= left;
    } else if least == ways[1] {
        cell.at.x += right;
    } else if least == ways[2] {
        cell.at.y -= up;
    } else {
        cell.at.y += down;
    }
}

/// Places the cells, in their order: earlier ones keep their place where
/// two would end on one another. `previous` is where each was last, in
/// the same order, or nothing to start afresh.
pub fn place(
    wanted: &[Wanted],
    seen: Seen,
    obstacles: &[Obstacle],
    previous: Option<&[Option<Placed>]>,
) -> Vec<Placed> {
    let (sin, cos) = seen.yaw.sin_cos();
    let tilt = seen.pitch.sin() * sin;
    let turn = seen.pitch.cos();
    let end = sin.abs();
    // A small fan by depth parts the points that fall together end-on.
    let spread = end * (1.0 - 1.7 * tilt.abs()).max(0.0);
    let factor = seen.zoom.sqrt().clamp(0.82, 1.0);
    let mut cells: Vec<Cell> = wanted
        .iter()
        .enumerate()
        .map(|(index, want)| {
            let (ox, oy) = (want.offset.x, want.offset.y);
            let side = if oy < 0.0 { -1.0 } else { 1.0 };
            let ux = cos * ox
                + tilt * oy * 0.9
                + spread * (want.fan * 0.32 * 238.0 * (cos * 6.0 + 0.2 * sin).tanh() - side * 18.0);
            let uy = -tilt * ox + oy * turn + side * 45.0 * seen.pitch.sin().abs() * (1.0 - end);
            let length = Vec2::new(ux, uy).length().max(1e-6);
            let mut aim = want.point + Vec2::new(ux, uy) * factor;
            if length < 105.0 {
                aim = want.point + Vec2::new(ux, uy) * (104.0 / length);
            }
            let aim = keep(aim);
            let last = previous
                .and_then(|previous| previous.get(index).copied().flatten())
                .filter(|last| {
                    (last.point.x - want.point.x).abs() + (last.point.y - want.point.y).abs() < NEAR
                });
            let at = match last {
                Some(last) => aim * (1.0 - KEPT) + last.at * KEPT,
                None => aim,
            };
            Cell { at, aim, side }
        })
        .collect();

    // Only the cells move, each as much as the one it is pushed from.
    for pass in 0..24 {
        for cell in &mut cells {
            if pass < 9 {
                cell.at += (cell.aim - cell.at) * 0.18;
            }
            if pass < 15 {
                for obstacle in obstacles {
                    repel(cell, obstacle);
                }
            }
            cell.at = keep(cell.at);
        }
        for first in 0..cells.len() {
            for second in first + 1..cells.len() {
                let between = cells[second].at - cells[first].at;
                let over = APART - between.abs();
                if over.x <= 0.0 || over.y <= 0.0 {
                    continue;
                }
                let same = cells[first].side == cells[second].side;
                let sign = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
                if (over.x < over.y * 1.24 && same) || over.x < over.y * 0.72 {
                    let by = sign(between.x) * (over.x * 0.5 + 0.15);
                    cells[first].at.x -= by;
                    cells[second].at.x += by;
                } else {
                    let by = sign(between.y) * (over.y * 0.5 + 0.15);
                    cells[first].at.y -= by;
                    cells[second].at.y += by;
                }
                cells[first].at = keep(cells[first].at);
                cells[second].at = keep(cells[second].at);
            }
        }
    }

    // No two whole cells on one another, even at three times the size
    // with most of the weapon out of view.
    let mut settled: Vec<Vec2> = Vec::with_capacity(cells.len());
    for cell in &cells {
        let mut at = cell.at.round();
        let conflict = |settled: &[Vec2], at: Vec2| {
            settled
                .iter()
                .any(|other| (other.x - at.x).abs() < CLEAR.x && (other.y - at.y).abs() < CLEAR.y)
        };
        if conflict(&settled, at) {
            let mut best = (f32::INFINITY, at);
            let mut x = KEEP.0.x;
            while x <= KEEP.1.x {
                let mut y = KEEP.0.y;
                while y <= KEEP.1.y {
                    let here = Vec2::new(x, y);
                    let mut cost = here.distance_squared(at);
                    if cost < best.0 && !conflict(&settled, here) {
                        let covered = obstacles.iter().any(|o| {
                            x > o.min.x - 40.0
                                && x < o.max.x + 40.0
                                && y > o.min.y - 51.0
                                && y < o.max.y + 51.0
                        });
                        if covered {
                            cost += 30000.0;
                        }
                        if cost < best.0 {
                            best = (cost, here);
                        }
                    }
                    y += 10.0;
                }
                x += 10.0;
            }
            at = best.1;
        }
        settled.push(at);
    }
    settled
        .into_iter()
        .zip(wanted)
        .map(|(at, want)| Placed {
            at,
            point: want.point,
        })
        .collect()
}

/// The line from a cell to its point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leader {
    /// Where it leaves the cell's square.
    pub from: Vec2,
    /// Where it ends: at the point, or at the edge of the view if the
    /// point is outside it.
    pub to: Vec2,
    /// The point is in view: the line ends on it, with its square.
    pub inside: bool,
}

/// The line is cut at the edge of the view; a point that is out of view
/// is never drawn at the edge as if it were there.
pub fn leader(cell: Vec2, point: Vec2) -> Leader {
    let d = point - cell;
    let along = |from: f32, d: f32, most: f32| {
        if d > 0.0 {
            (most - 2.0 - from) / d
        } else if d < 0.0 {
            (2.0 - from) / d
        } else {
            1.0
        }
    };
    let t = 1.0_f32
        .min(along(cell.x, d.x, VIEW.x))
        .min(along(cell.y, d.y, VIEW.y));
    // Out of the 62 pixel square, along the line.
    let start = t.min(31.0 / d.x.abs().max(d.y.abs()).max(0.001));
    Leader {
        from: cell + d * start,
        // On the point itself, not a rounding away from it.
        to: if t == 1.0 { point } else { cell + d * t },
        inside: t == 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The thirteen cells of the full rifle, about where their points
    /// are side-on, with the data's offsets.
    fn rifle() -> Vec<Wanted> {
        [
            ((800.0, 300.0), (25.0, -142.0), 3.0),
            ((700.0, 310.0), (41.0, -169.0), 2.0),
            ((600.0, 280.0), (37.0, -139.0), 1.0),
            ((520.0, 300.0), (-26.0, -163.0), 0.0),
            ((380.0, 305.0), (26.0, -148.0), -1.0),
            ((300.0, 280.0), (-7.0, -130.0), -2.0),
            ((180.0, 310.0), (-55.0, -111.0), -3.0),
            ((880.0, 340.0), (16.0, 153.0), 3.0),
            ((640.0, 380.0), (55.0, 150.0), 1.5),
            ((540.0, 400.0), (8.0, 166.0), 0.5),
            ((400.0, 350.0), (-31.0, 190.0), -0.5),
            ((330.0, 315.0), (17.0, 201.0), -1.5),
            ((120.0, 312.0), (-18.0, 112.0), -3.0),
        ]
        .into_iter()
        .map(|(point, offset, fan)| Wanted {
            point: Vec2::from(point),
            offset: Vec2::from(offset),
            fan,
        })
        .collect()
    }

    fn outline() -> Vec<Obstacle> {
        (0..16)
            .map(|slice| Obstacle {
                min: Vec2::new(100.0 + slice as f32 * 50.0, 270.0),
                max: Vec2::new(150.0 + slice as f32 * 50.0, 350.0),
            })
            .collect()
    }

    fn check(placed: &[Placed], wanted: &[Wanted], what: &str) {
        for (index, cell) in placed.iter().enumerate() {
            assert!(
                cell.at.x >= 54.0 && cell.at.x <= 924.0 && cell.at.y >= 63.0 && cell.at.y <= 584.0,
                "{what}: cell {index} at {} is out of the view",
                cell.at
            );
            assert_eq!(cell.point, wanted[index].point, "{what}: a point moved");
            for (other_index, other) in placed.iter().enumerate().skip(index + 1) {
                let apart = (cell.at - other.at).abs();
                assert!(
                    apart.x >= 92.0 || apart.y >= 101.0,
                    "{what}: cells {index} and {other_index} overlap ({} and {})",
                    cell.at,
                    other.at
                );
            }
        }
    }

    /// Side-on, end-on, from behind and steeply, small, as it is and
    /// large: every cell is in the view, no two overlap and no point is
    /// moved.
    #[test]
    fn cells_stay_in_view_and_apart() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let wanted = rifle();
        let outline = outline();
        let views: [(&str, f32, f32); 6] = [
            ("side", 0.0, 0.0),
            ("three-quarter", 0.7, 0.2),
            ("end-on", FRAC_PI_2, 0.0),
            ("reverse", PI, 0.0),
            ("steep", 0.4, 1.2),
            ("steep end-on", FRAC_PI_2, -1.1),
        ];
        for (name, yaw, pitch) in views {
            for zoom in [0.5, 1.0, 3.0] {
                // The points as such a view would draw them: turned
                // about the middle and scaled.
                let middle = VIEW * 0.5;
                let seen: Vec<Wanted> = wanted
                    .iter()
                    .map(|want| {
                        let from = want.point - middle;
                        Wanted {
                            point: middle
                                + Vec2::new(from.x * yaw.cos(), from.y * pitch.cos()) * zoom,
                            ..*want
                        }
                    })
                    .collect();
                let pose = Seen { yaw, pitch, zoom };
                let placed = place(&seen, pose, &outline, None);
                check(&placed, &seen, &format!("{name} at {zoom}"));
                // And again from where they were: still sound.
                let previous: Vec<Option<Placed>> = placed.iter().copied().map(Some).collect();
                let again = place(&seen, pose, &outline, Some(&previous));
                check(&again, &seen, &format!("{name} at {zoom}, again"));
            }
        }
    }

    /// Side-on the cells above the weapon are above it and those below
    /// are below, and the stock's cell is to the right of the muzzle's:
    /// the muzzle points left.
    #[test]
    fn side_on_the_cells_are_where_the_data_says() {
        let wanted = rifle();
        let placed = place(&wanted, Seen::HOME, &outline(), None);
        for (cell, want) in placed.iter().zip(&wanted) {
            assert_eq!(
                cell.at.y < want.point.y,
                want.offset.y < 0.0,
                "{} for a point at {}",
                cell.at,
                want.point
            );
        }
        assert!(placed[0].at.x > placed[6].at.x, "stock right of muzzle");
        assert!(placed[7].at.x > placed[12].at.x, "pad right of suppressor");
    }

    /// The line ends on its point while the point is in view, and is cut
    /// at the edge of the view when it is not.
    #[test]
    fn the_line_ends_on_its_point() {
        let cell = Vec2::new(400.0, 150.0);
        for point in [
            Vec2::new(380.0, 320.0),
            Vec2::new(20.0, 20.0),
            Vec2::new(960.0, 640.0),
            Vec2::new(400.0, 300.0),
        ] {
            let line = leader(cell, point);
            assert!(line.inside);
            assert_eq!(line.to, point);
            // It begins on the edge of the 62 pixel square.
            let from = (line.from - cell).abs();
            assert!((from.x.max(from.y) - 31.0).abs() < 1e-3, "{from}");
        }
        for point in [
            Vec2::new(-200.0, 320.0),
            Vec2::new(1400.0, 900.0),
            Vec2::new(400.0, -50.0),
        ] {
            let line = leader(cell, point);
            assert!(!line.inside);
            assert!(
                line.to.x >= 2.0 - 1e-3
                    && line.to.x <= VIEW.x - 2.0 + 1e-3
                    && line.to.y >= 2.0 - 1e-3
                    && line.to.y <= VIEW.y - 2.0 + 1e-3,
                "{}",
                line.to
            );
            // Still on the way to the point.
            let (a, b) = ((line.to - cell).normalize(), (point - cell).normalize());
            assert!(a.dot(b) > 0.9999);
        }
    }
}
