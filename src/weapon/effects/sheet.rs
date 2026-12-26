/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sheets of frames the weapon effects are drawn from (handoff W5).
//! A sheet is a grid of [`GRID`] by [`GRID`] cells, and the tables below
//! say which cells are what. The sheets that are drawn come from files
//! ([`super::file`], handoff W6b); what is made here is the stand-in for
//! a sheet whose file is not there: soft-edged and irregular, no two
//! cells alike, so that nothing is a plain shape.
//!
//! Three sheets: [`Sheet::Glow`] is drawn added to what is behind it
//! (flash, jets, sparks), [`Sheet::Dust`] over it and lit (smoke, dust,
//! clods, splinters, chips, shards), [`Sheet::Mark`] on surfaces (the
//! holes bullets leave).

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// Cells along a side of a sheet.
pub const GRID: u32 = 8;
/// Texels along a side of a cell of a stand-in. A sheet from a file has
/// cells of its own size (`file::Loaded`).
pub const CELL: u32 = 128;

/// A run of cells of one kind: any of them will do for a start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    pub first: u8,
    pub count: u8,
}

/// The glow sheet.
pub mod glow {
    use super::Cells;
    /// The ball of an open muzzle.
    pub const BALL: Cells = Cells { first: 0, count: 8 };
    /// A jet, from its root at the left of the cell.
    pub const JET: Cells = Cells { first: 8, count: 8 };
    /// A spark, lying along the cell.
    pub const SPARK: Cells = Cells {
        first: 16,
        count: 8,
    };
}

/// The dust sheet.
pub mod dust {
    use super::Cells;
    /// Smoke: four wisps of four frames each, thinning.
    pub const SMOKE: Cells = Cells {
        first: 0,
        count: 16,
    };
    pub const SMOKE_FRAMES: u8 = 4;
    /// A puff of dust.
    pub const PUFF: Cells = Cells {
        first: 16,
        count: 8,
    };
    /// Thrown earth.
    pub const CLOD: Cells = Cells {
        first: 24,
        count: 8,
    };
    pub const SPLINTER: Cells = Cells {
        first: 32,
        count: 8,
    };
    /// A chip of brick or concrete.
    pub const CHIP: Cells = Cells {
        first: 40,
        count: 8,
    };
    /// A fragment of glass.
    pub const SHARD: Cells = Cells {
        first: 48,
        count: 8,
    };
    /// What a bullet throws up out of water: the whole of it, standing
    /// on the bottom of its cell.
    pub const SPRAY: Cells = Cells {
        first: 56,
        count: 8,
    };
}

/// The sheet of bullet holes.
pub mod mark {
    use super::Cells;
    pub const SOIL: Cells = Cells { first: 0, count: 4 };
    pub const WOOD: Cells = Cells { first: 8, count: 4 };
    pub const MASONRY: Cells = Cells {
        first: 16,
        count: 4,
    };
    pub const STEEL: Cells = Cells {
        first: 24,
        count: 4,
    };
    pub const GLASS: Cells = Cells {
        first: 32,
        count: 4,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sheet {
    Glow,
    Dust,
    Mark,
}

/// The corners of a cell on its sheet: the least and the most of u, v.
pub fn cell_uv(cell: u8) -> (Vec2, Vec2) {
    let grid = GRID as f32;
    let at = Vec2::new(
        (u32::from(cell) % GRID) as f32,
        (u32::from(cell) / GRID) as f32,
    );
    (at / grid, (at + Vec2::ONE) / grid)
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x85EB_CA6B)
        .wrapping_add((y as u32).wrapping_mul(0xC2B2_AE35))
        .wrapping_add(seed.wrapping_mul(0x27D4_EB2F));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise, 0 to 1.
fn noise(p: Vec2, seed: u32) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let s = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (cell.x as i32, cell.y as i32);
    let a = hash(x, y, seed);
    let b = hash(x + 1, y, seed);
    let c = hash(x, y + 1, seed);
    let d = hash(x + 1, y + 1, seed);
    a + (b - a) * s.x + (c - a) * s.y + (a - b - c + d) * s.x * s.y
}

/// Noise of four sizes together, 0 to 1.
fn cloud(p: Vec2, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut weight = 0.5;
    let mut at = p;
    for octave in 0..4 {
        sum += noise(at, seed.wrapping_add(octave * 131)) * weight;
        at *= 2.03;
        weight *= 0.5;
    }
    sum / 0.9375
}

fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Noise round a circle: how far out an irregular outline is at an
/// angle, as a share more or less of one.
fn outline(p: Vec2, lobes: f32, seed: u32) -> f32 {
    let way = p.normalize_or_zero();
    cloud(way * lobes + Vec2::splat(7.3), seed)
}

fn within(cells: Cells, cell: u8) -> bool {
    (cells.first..cells.first + cells.count).contains(&cell)
}

/// Whether a cell of a sheet from a file has its colour in it (a flash
/// its orange, wood its tan, glass its green, water its white), so that
/// a tint is to change how bright it is and no more. The other cells are
/// grey and take the colour of their tint.
pub fn own_colour(sheet: Sheet, cell: u8) -> bool {
    match sheet {
        Sheet::Glow | Sheet::Mark => true,
        Sheet::Dust => [dust::SPLINTER, dust::SHARD, dust::SPRAY]
            .into_iter()
            .any(|cells| within(cells, cell)),
    }
}

/// Nothing reaches the side of its cell: how much is left at `p`.
fn side(p: Vec2) -> f32 {
    step(0.96, 0.8, p.x.abs().max(p.y.abs()))
}

/// The stand-in for water thrown up: a ragged fan of drops from the
/// middle of the cell's bottom.
fn spray(cell: u8, p: Vec2) -> [f32; 4] {
    let seed = u32::from(cell) * 977 + 13;
    let from = p - Vec2::new(0.0, -0.85);
    let up = from.y / 1.6;
    if !(0.0..=1.0).contains(&up) {
        return [0.0; 4];
    }
    let lean = 0.5 * (hash(1, 3, seed) - 0.5);
    let half = 0.08 + 0.6 * up * (0.5 + noise(Vec2::new(up * 4.0, 1.5), seed));
    let across = (from.x - lean * from.y).abs() / half;
    let body = step(1.0, 0.25, across) * (1.0 - up).powf(0.6);
    let drops = step(0.42, 0.56, cloud(p * 8.0 + Vec2::splat(3.0), seed));
    let mist = cloud(p * 3.0 + Vec2::splat(11.0), seed + 7);
    let shown = (body * (0.45 * mist + 0.75 * drops)).min(1.0);
    [1.0, 1.0, 1.0, shown * side(p)]
}

/// What a stand-in sheet has at a place in a cell: [`texel`], and the
/// spray, which is on the weapons' own sheet only (the vehicles lay
/// cells of theirs over that part of the grid).
pub fn stand_in(sheet: Sheet, cell: u8, p: Vec2) -> [f32; 4] {
    if sheet == Sheet::Dust && within(dust::SPRAY, cell) {
        spray(cell, p)
    } else {
        texel(sheet, cell, p)
    }
}

/// The colour and how much of it shows at a place in a cell, `p` from
/// -1 to 1 either way. Nothing where the sheet has no such cell.
pub fn texel(sheet: Sheet, cell: u8, p: Vec2) -> [f32; 4] {
    let seed = u32::from(cell) * 977 + 13;
    let r = p.length();
    let white = |a: f32| [1.0, 1.0, 1.0, a];
    let within = |cells: Cells| within(cells, cell);
    let shade = |rgb: [f32; 3], by: f32, a: f32| [rgb[0] * by, rgb[1] * by, rgb[2] * by, a];
    let made = match sheet {
        Sheet::Glow if within(glow::BALL) => {
            let out = 0.42 + 0.45 * outline(p, 1.6, seed);
            let lobes = (1.0 - r / out).clamp(0.0, 1.0).powf(1.3);
            white(lobes.max((-r * r * 14.0).exp() * 0.9))
        }
        Sheet::Glow if within(glow::JET) => {
            let along = (p.x + 0.9) / 1.8;
            if !(0.0..=1.0).contains(&along) {
                white(0.0)
            } else {
                let ragged = 0.6 + 0.8 * noise(Vec2::new(along * 5.0, 0.5), seed);
                let half = 0.34 * (along * std::f32::consts::PI).sin().powf(0.6) * ragged;
                let middle = 0.14 * (noise(Vec2::new(along * 3.0, 9.5), seed) - 0.5);
                let across = (1.0 - (p.y - middle).abs() / half.max(1e-3)).clamp(0.0, 1.0);
                white(across.powf(0.8) * (1.0 - along).sqrt() * (along * 8.0).min(1.0))
            }
        }
        Sheet::Glow if within(glow::SPARK) => {
            let thick = 0.05 + 0.08 * noise(Vec2::new(p.x * 3.0, 2.5), seed);
            let bend = 0.06 * (noise(Vec2::new(p.x * 2.0, 6.5), seed) - 0.5);
            let across = (-((p.y - bend) / thick).powi(2)).exp();
            // Brightest at its head, the tail drawn out.
            let along = step(-0.85, 0.5, p.x) * step(0.85, 0.6, p.x);
            white(across * along)
        }
        Sheet::Dust if within(dust::SMOKE) => {
            let wisp = (cell - dust::SMOKE.first) / dust::SMOKE_FRAMES;
            let frame = (cell - dust::SMOKE.first) % dust::SMOKE_FRAMES;
            let seed = u32::from(wisp) * 613 + 5;
            // Each frame the wisp has drifted a little and thinned.
            let drift = Vec2::new(0.13, 0.21) * f32::from(frame);
            let body = cloud(p * 2.1 + drift + Vec2::splat(3.0), seed);
            let fall = (1.0 - r / 0.92).clamp(0.0, 1.0);
            let thin = 0.22 + 0.07 * f32::from(frame);
            white(step(thin, thin + 0.4, body * fall * 2.0) * 0.9)
        }
        Sheet::Dust if within(dust::PUFF) => {
            let body = cloud(p * 3.4 + Vec2::splat(11.0), seed);
            let fall = (1.0 - r / 0.9).clamp(0.0, 1.0);
            white(step(0.2, 0.55, body * fall * 2.0))
        }
        Sheet::Dust if within(dust::CLOD) => {
            let crumbs = cloud(p * 4.6 + Vec2::splat(5.0), seed);
            let fall = (1.15 - r).clamp(0.0, 1.0);
            let shown = step(0.5, 0.56, crumbs * fall.sqrt());
            let dark = 0.55 + 0.45 * noise(p * 9.0, seed + 3);
            shade([1.0, 1.0, 1.0], dark, shown)
        }
        Sheet::Dust if within(dust::SPLINTER) => {
            let long = 0.62 + 0.22 * noise(Vec2::new(1.5, 4.5), seed);
            let along = p.x / long;
            if along.abs() >= 1.0 {
                white(0.0)
            } else {
                let ragged = 0.45 + 0.9 * noise(Vec2::new(p.x * 7.0, 1.5), seed);
                let half = 0.11 * (1.0 - along * along).sqrt() * ragged;
                let bend = 0.07 * (p.x * 3.0 + seed as f32).sin();
                let shown = step(half, half * 0.6, (p.y - bend).abs());
                // The grain, along it.
                let grain = 0.7 + 0.3 * noise(Vec2::new(p.x * 2.0, p.y * 40.0), seed + 9);
                shade([1.0, 1.0, 1.0], grain, shown)
            }
        }
        Sheet::Dust if within(dust::CHIP) => {
            // A few flat sides: the outline in coarse steps.
            let out = 0.3 + 0.38 * outline(p, 2.6, seed);
            let facet = 0.65 + 0.35 * noise(p * 3.0 + Vec2::splat(2.0), seed + 1);
            shade([1.0, 1.0, 1.0], facet, step(out, out - 0.05, r))
        }
        Sheet::Dust if within(dust::SHARD) => {
            // What three cuts leave.
            let turn = hash(1, 2, seed) * std::f32::consts::TAU;
            let mut inside = f32::MAX;
            for cut in 0..3 {
                let at = turn + cut as f32 * 2.094 + (hash(cut, 5, seed) - 0.5) * 0.9;
                let far = 0.18 + 0.3 * hash(cut, 8, seed);
                inside = inside.min(far - p.dot(Vec2::from_angle(at)));
            }
            let body = step(0.0, 0.03, inside);
            let rim = body * step(0.09, 0.0, inside);
            shade([0.92, 0.97, 1.0], 1.0, body * 0.45 + rim * 0.45)
        }
        Sheet::Mark if within(mark::SOIL) => {
            let out = 0.45 + 0.4 * outline(p, 2.2, seed);
            let crumb = 0.6 + 0.8 * noise(p * 11.0, seed + 2);
            shade([0.13, 0.11, 0.09], crumb, step(out, out * 0.35, r) * 0.9)
        }
        Sheet::Mark if within(mark::WOOD) => {
            // A small hole, and the pale wood torn out along the grain.
            let hole = step(0.2, 0.13, r * (0.8 + 0.4 * outline(p, 2.0, seed)));
            let torn = Vec2::new(p.x / 0.8, p.y / 0.3).length();
            let streak = noise(Vec2::new(p.x * 2.5, p.y * 26.0), seed + 4);
            let pale = step(1.0, 0.5, torn) * step(0.42, 0.6, streak);
            let a = hole.max(pale * 0.85);
            let by = 1.0 - hole;
            [0.05 + 0.73 * by, 0.04 + 0.60 * by, 0.03 + 0.40 * by, a]
        }
        Sheet::Mark if within(mark::MASONRY) => {
            // A pale crater broken out round a dark middle.
            let out = 0.5 + 0.38 * outline(p, 2.8, seed);
            let crater = step(out, out * 0.82, r) * 0.92;
            let hole = step(0.2, 0.1, r);
            let rough = 0.8 + 0.2 * noise(p * 14.0, seed + 6);
            let by = (1.0 - hole * 0.8) * rough;
            shade([0.74, 0.72, 0.68], by, crater)
        }
        Sheet::Mark if within(mark::STEEL) => {
            // A hole, bare metal round it, the paint scorched beyond.
            let edge = 0.75 + 0.55 * outline(p, 3.0, seed);
            let hole = step(0.22, 0.17, r * edge);
            let bare = step(0.44, 0.36, r * edge) * (1.0 - hole);
            // The scorch is to one side, as the bullet came.
            let aside = Vec2::new(hash(3, 1, seed) - 0.5, hash(4, 1, seed) - 0.5) * 0.45;
            let smudge = 0.5 + 0.9 * noise(p * 4.0 + Vec2::splat(1.5), seed + 5);
            let scorch = step(0.75, 0.25, (p - aside).length())
                * 0.45
                * smudge.min(1.0)
                * (1.0 - bare)
                * (1.0 - hole);
            let by = bare * (0.6 + 0.3 * noise(p * 20.0, seed + 8));
            [
                by + 0.02,
                by + 0.02,
                by * 1.05 + 0.02,
                hole.max(bare * 0.9).max(scorch),
            ]
        }
        Sheet::Mark if within(mark::GLASS) => {
            // A hole, frosted round it, and cracks running out.
            let hole = step(0.13, 0.09, r);
            let frost = step(0.34, 0.1, r) * (0.3 + 0.4 * noise(p * 16.0, seed + 1));
            let angle = p.y.atan2(p.x);
            let mut crack = 0.0_f32;
            for ray in 0..7 {
                let at = ray as f32 * 0.898 + (hash(ray, 3, seed) - 0.5) * 0.7;
                let long = 0.45 + 0.45 * hash(ray, 6, seed);
                let wander = 0.05 * (noise(Vec2::new(r * 6.0, ray as f32), seed) - 0.5);
                let off = (angle - at + wander).sin().abs() * r;
                let ahead = (angle - at).cos() > 0.0;
                if ahead && r < long {
                    crack = crack.max(step(0.016, 0.004, off));
                }
            }
            let a = hole.max(frost).max(crack * 0.8);
            let by = 1.0 - hole * 0.85;
            shade([0.93, 0.96, 0.98], by, a)
        }
        _ => return [0.0; 4],
    };
    [made[0], made[1], made[2], made[3] * side(p)]
}

/// The cells a sheet has anything in.
#[cfg(test)]
pub fn cells(sheet: Sheet) -> Vec<Cells> {
    match sheet {
        Sheet::Glow => vec![glow::BALL, glow::JET, glow::SPARK],
        Sheet::Dust => vec![
            dust::SMOKE,
            dust::PUFF,
            dust::CLOD,
            dust::SPLINTER,
            dust::CHIP,
            dust::SHARD,
            dust::SPRAY,
        ],
        Sheet::Mark => vec![
            mark::SOIL,
            mark::WOOD,
            mark::MASONRY,
            mark::STEEL,
            mark::GLASS,
        ],
    }
}

fn srgb8(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5) as u8
}

/// The stand-in for a sheet, as a texture.
pub fn image(sheet: Sheet) -> Image {
    image_from(|cell, p| stand_in(sheet, cell, p))
}

/// A sheet as a texture, of whatever `texel` has in each cell (`p`
/// from -1 to 1 either way, up being up; linear colour).
pub fn image_from(texel: impl Fn(u8, Vec2) -> [f32; 4]) -> Image {
    let side = GRID * CELL;
    let mut data = vec![0_u8; (side * side * 4) as usize];
    for cell in 0..(GRID * GRID) as u8 {
        let (col, row) = (u32::from(cell) % GRID, u32::from(cell) / GRID);
        for y in 0..CELL {
            for x in 0..CELL {
                let p = (Vec2::new(x as f32, y as f32) + 0.5) / CELL as f32 * 2.0 - Vec2::ONE;
                // Up in the cell is up on the quad.
                let [r, g, b, a] = texel(cell, Vec2::new(p.x, -p.y));
                let at = (((row * CELL + y) * side + col * CELL + x) * 4) as usize;
                data[at] = srgb8(r);
                data[at + 1] = srgb8(g);
                data[at + 2] = srgb8(b);
                data[at + 3] = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every cell has something in it, nothing of it at its sides (a
    /// soft edge, and no bleeding into the next cell), is not the same
    /// left as right nor up as down (no plain shape), and no two of a
    /// kind are alike.
    #[test]
    fn every_cell_is_soft_edged_and_irregular() {
        const N: i32 = 48;
        let sample = |sheet, cell| -> Vec<f32> {
            let mut all = Vec::new();
            for y in 0..N {
                for x in 0..N {
                    let p = (Vec2::new(x as f32, y as f32) + 0.5) / N as f32 * 2.0 - Vec2::ONE;
                    all.push(stand_in(sheet, cell, p)[3]);
                }
            }
            all
        };
        let at = |all: &[f32], x: i32, y: i32| all[(y * N + x) as usize];
        for sheet in [Sheet::Glow, Sheet::Dust, Sheet::Mark] {
            for run in cells(sheet) {
                let mut before: Option<Vec<f32>> = None;
                for cell in run.first..run.first + run.count {
                    let all = sample(sheet, cell);
                    let most = all.iter().copied().fold(0.0, f32::max);
                    let sum: f32 = all.iter().sum();
                    assert!(most > 0.4, "{sheet:?} {cell}: at most {most}");
                    assert!(
                        sum > 0.004 * (N * N) as f32,
                        "{sheet:?} {cell}: nearly empty"
                    );
                    let (mut mirrored, mut flipped) = (0.0, 0.0);
                    for y in 0..N {
                        for x in 0..N {
                            let here = at(&all, x, y);
                            if x == 0 || y == 0 || x == N - 1 || y == N - 1 {
                                assert!(here < 0.02, "{sheet:?} {cell}: {here} at its side");
                            }
                            mirrored += (here - at(&all, N - 1 - x, y)).abs();
                            flipped += (here - at(&all, x, N - 1 - y)).abs();
                        }
                    }
                    assert!(
                        mirrored > sum * 0.05 && flipped > sum * 0.05,
                        "{sheet:?} {cell}: a plain shape ({mirrored}, {flipped} of {sum})"
                    );
                    if let Some(before) = &before {
                        let apart: f32 = all.iter().zip(before).map(|(a, b)| (a - b).abs()).sum();
                        assert!(apart > sum * 0.05, "{sheet:?} {cell}: as the one before");
                    }
                    before = Some(all);
                }
            }
        }
        // And a cell that is not on its sheet is empty.
        assert_eq!(texel(Sheet::Glow, 40, Vec2::ZERO), [0.0; 4]);
        // The spray is the weapons' own: the shared cells have none.
        assert_eq!(texel(Sheet::Dust, 60, Vec2::new(0.0, -0.4)), [0.0; 4]);
        assert!(own_colour(Sheet::Dust, 60) && own_colour(Sheet::Dust, 33));
        assert!(!own_colour(Sheet::Dust, 3) && !own_colour(Sheet::Dust, 41));
    }

    #[test]
    fn cells_are_where_the_grid_has_them() {
        assert_eq!(cell_uv(0), (Vec2::ZERO, Vec2::splat(0.125)));
        assert_eq!(cell_uv(9), (Vec2::splat(0.125), Vec2::splat(0.25)));
        assert_eq!(cell_uv(63).1, Vec2::ONE);
        let image = image(Sheet::Mark);
        assert_eq!(image.width(), GRID * CELL);
    }
}
