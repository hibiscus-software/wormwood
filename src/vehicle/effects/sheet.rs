/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vehicles' sheets of frames (handoff V10). They are stand-ins made
//! when the game starts, as the weapons' are: the glow and the dust
//! sheet have the weapons' cells (smoke, puffs, clods, chips, sparks)
//! and, in cells the weapons leave empty, what only a vehicle needs; the
//! mark sheet is the vehicles' own. Real flipbooks are to take their
//! places (the list is in the decision record).

use bevy::prelude::*;

use crate::effects::sheet::{self as shared, Cells, Sheet};

/// The glow sheet's own cells.
pub mod glow {
    use super::Cells;
    /// The soft round glow of a lamp.
    pub const HALO: Cells = Cells {
        first: 24,
        count: 1,
    };
    /// White all over: the side of a beam, shaded by its corners.
    pub const SOLID: Cells = Cells {
        first: 26,
        count: 1,
    };
}

/// The dust sheet's own cells.
pub mod dust {
    use super::Cells;
    /// A drop of water: on glass, falling, in spray.
    pub const DROP: Cells = Cells {
        first: 56,
        count: 4,
    };
}

/// The mark sheet.
pub mod mark {
    use super::Cells;
    /// What a drip leaves on the ground: white, tinted by what dripped.
    pub const STAIN: Cells = Cells { first: 0, count: 4 };
    /// A length of tyre mark: the same all along, soft at its sides.
    pub const SKID: Cells = Cells {
        first: 16,
        count: 1,
    };
}

fn within(cells: Cells, cell: u8) -> bool {
    (cells.first..cells.first + cells.count).contains(&cell)
}

fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x85EB_CA6B)
        .wrapping_add((y as u32).wrapping_mul(0xC2B2_AE35))
        .wrapping_add(seed.wrapping_mul(0x27D4_EB2F));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise round a circle: how far out an uneven outline is.
fn outline(p: Vec2, lobes: f32, seed: u32) -> f32 {
    let turn = p.y.atan2(p.x) / std::f32::consts::TAU + 0.5;
    let at = turn * lobes;
    let (cell, f) = (at.floor(), at.fract());
    let s = f * f * (3.0 - 2.0 * f);
    let a = hash(cell as i32 % lobes as i32, 0, seed);
    let b = hash((cell as i32 + 1) % lobes as i32, 0, seed);
    a + (b - a) * s
}

/// What is in a cell of one of the vehicles' sheets at `p` (-1 to 1
/// either way): linear colour, and how much of it shows.
pub fn texel(sheet: Sheet, cell: u8, p: Vec2) -> [f32; 4] {
    let r = p.length();
    let seed = u32::from(cell) * 613 + 29;
    match sheet {
        Sheet::Glow if within(glow::HALO, cell) => {
            // A bright middle and a wide soft skirt.
            let core = (-r * r * 18.0).exp();
            let skirt = (1.0 - r).clamp(0.0, 1.0).powi(3) * 0.45;
            [1.0, 1.0, 1.0, (core + skirt).min(1.0) * step(1.0, 0.85, r)]
        }
        Sheet::Glow if within(glow::SOLID, cell) => [1.0; 4],
        Sheet::Glow => shared::texel(Sheet::Glow, cell, p),
        Sheet::Dust if within(dust::DROP, cell) => {
            // Not quite round, bright at its rim on one side.
            let out = 0.55 + 0.3 * outline(p, 5.0, seed);
            let body = step(out, out * 0.8, r);
            let rim = step(out * 0.45, out * 0.9, r) * (0.6 + 0.4 * (p.x * 0.7 + p.y * 0.7));
            let shade = 0.55 + 0.45 * rim.clamp(0.0, 1.0);
            [
                shade,
                shade,
                shade,
                body * (0.55 + 0.45 * rim.clamp(0.0, 1.0)),
            ]
        }
        Sheet::Dust => shared::texel(Sheet::Dust, cell, p),
        Sheet::Mark if within(mark::STAIN, cell) => {
            let out = 0.5 + 0.4 * outline(p, 7.0, seed);
            // Darkest in the middle, a thin dark ring where it dried.
            let body = step(out, out * 0.55, r);
            let ring = step(out, out * 0.9, r) * step(out * 0.7, out * 0.9, r) * 0.35;
            [
                1.0,
                1.0,
                1.0,
                (body * 0.8 + ring).min(1.0) * step(0.98, 0.85, r),
            ]
        }
        Sheet::Mark if within(mark::SKID, cell) => {
            // Two bands, as a tread's shoulders leave.
            let across = p.y.abs();
            let band = step(0.9, 0.7, across) * (0.6 + 0.4 * step(0.15, 0.45, across));
            [1.0, 1.0, 1.0, band]
        }
        Sheet::Mark => [0.0; 4],
    }
}

/// A sheet as a texture.
pub fn image(sheet: Sheet) -> Image {
    shared::image_from(|cell, p| texel(sheet, cell, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The vehicles' cells are in places the weapons' sheets leave
    /// empty, so that both are on one sheet; each has something in it;
    /// and a weapon's cell is as the weapons made it.
    #[test]
    fn the_cells_are_beside_the_weapons() {
        for (sheet, cells) in [
            (Sheet::Glow, glow::HALO),
            (Sheet::Glow, glow::SOLID),
            (Sheet::Dust, dust::DROP),
        ] {
            for cell in cells.first..cells.first + cells.count {
                assert_eq!(shared::texel(sheet, cell, Vec2::ZERO), [0.0; 4], "{cell}");
                assert!(texel(sheet, cell, Vec2::ZERO)[3] > 0.4, "{sheet:?} {cell}");
            }
        }
        for cells in [mark::STAIN, mark::SKID] {
            for cell in cells.first..cells.first + cells.count {
                assert!(texel(Sheet::Mark, cell, Vec2::new(0.0, 0.5))[3] > 0.2);
            }
        }
        let p = Vec2::new(0.1, -0.2);
        assert_eq!(texel(Sheet::Dust, 3, p), shared::texel(Sheet::Dust, 3, p));
        // A halo is round and soft: nothing at its edge, most in the
        // middle, the same all round.
        let halo = |p: Vec2| texel(Sheet::Glow, glow::HALO.first, p)[3];
        assert!(halo(Vec2::ZERO) > 0.95 && halo(Vec2::new(0.99, 0.0)) < 0.01);
        assert!((halo(Vec2::new(0.4, 0.0)) - halo(Vec2::new(0.0, -0.4))).abs() < 1e-5);
        // A skid mark is the same all along.
        let skid = |p: Vec2| texel(Sheet::Mark, mark::SKID.first, p)[3];
        assert_eq!(skid(Vec2::new(-1.0, 0.5)), skid(Vec2::new(1.0, 0.5)));
        assert!(skid(Vec2::new(0.0, 0.95)) < 0.05);
    }
}
