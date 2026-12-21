/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Leaf atlases for the generated plants (`tools/gen_trees`).
//!
//! A leaf scan holds a handful of leaves lying any way up. This finds each
//! leaf in the scan's opacity map, stands it upright with its midrib on the
//! centre line, and lays the leaves out in the grid of cells the species
//! file names (`leaves.atlas`), each cell `leaves.span` blade lengths wide
//! and one long, less a border of `CELL_INSET`. The generator's leaf blades
//! address the cells with the same numbers.
//!
//! With `reoutline`, the leaf is also reshaped to the species' outline
//! (`leaves.profile`): every row across the blade is stretched so that the
//! scan's own edge, smoothed, lands on the profile. Veins, surface and the
//! teeth of the margin come from the scan; the outline is the species'.
//! This is how species with no scan of their own get their leaves.
//!
//! Where the species file asks for a `spray`, a cell holds not one leaf but
//! a twig of them: a stem up the middle of the cell with the leaves set
//! alternately along it on their stalks, each one of the scan's leaves
//! turned and scaled, and one at the tip. A crown is far too many leaves
//! to draw one by one; the generator hangs these sprays on its twigs.

use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::Deserialize;

use crate::filter::LinearImage;

/// Border of a cell left empty, as a share of the cell, on every side.
/// `tools/gen_trees` (`mesh::CELL_INSET`) uses the same number.
pub const CELL_INSET: f32 = 0.04;

/// Which way the leaves' tips point in the scan.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Tip {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Leaves {
    /// The scan's opacity map (white is leaf).
    pub opacity: PathBuf,
    /// The species file: grid, cell width and outline are read from it.
    pub species: PathBuf,
    pub tip: Tip,
    /// Source rectangles `(x, y, width, height)`, one leaf each. Without
    /// them the leaves are found as the large islands of the opacity map.
    #[serde(default)]
    pub regions: Option<Vec<(usize, usize, usize, usize)>>,
    /// Tip direction per region, where the regions do not all lie as `tip`.
    #[serde(default)]
    pub tips: Option<Vec<Tip>>,
    /// Height of one cell at the largest tier, pixels.
    pub cell_height: usize,
    /// Reshape the leaves to the species' outline.
    #[serde(default)]
    pub reoutline: bool,
    /// Spread the leaf's colour into the empty part of the cell, so that
    /// mips and filtering never pull in a background. For colour and normal
    /// maps; not for a pack that carries the opacity itself.
    #[serde(default)]
    pub fill: bool,
    /// What this map holds on the stem and the leaf stalks of a spray
    /// (ignored for normal maps, which get the stem's rounding). Without
    /// it the stem is left out.
    #[serde(default)]
    pub stem: Option<(f32, f32, f32)>,
    /// How much the leaves of a spray differ in brightness, 0 to 1 (for
    /// colour maps).
    #[serde(default)]
    pub shade: f32,
}

/// A twig of leaves in one cell, see the species files.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Spray {
    /// Leaves on the twig, the one at the tip included.
    pub count: usize,
    /// Length of a leaf over the length of the spray.
    pub leaf: f32,
    /// Angle between a leaf and the stem, degrees.
    pub angle: f32,
    /// Half width of the stem at its base over the length of the spray.
    pub stem: f32,
    /// Length of a leaf's stalk over the leaf's.
    pub stalk: f32,
}

#[derive(Deserialize)]
struct SpeciesFile {
    leaves: SpeciesLeaves,
}

#[derive(Deserialize)]
struct SpeciesLeaves {
    profile: Vec<(f32, f32)>,
    atlas: (usize, usize),
    #[serde(default = "square")]
    span: f32,
    #[serde(default)]
    spray: Option<Spray>,
}

fn square() -> f32 {
    1.0
}

/// The grid a job fills.
#[derive(Clone, Debug)]
pub struct Layout {
    pub columns: usize,
    pub rows: usize,
    pub cell_width: usize,
    pub cell_height: usize,
    span: f32,
    profile: Vec<(f32, f32)>,
    spray: Option<Spray>,
}

/// One leaf of a spray, in the cell's frame: `x` across in spray lengths
/// from the centre line, `t` along from 0 to 1.
struct Placed {
    /// Where its stalk leaves the stem and where its blade starts.
    attach: (f32, f32),
    base: (f32, f32),
    /// Unit direction from blade base to tip.
    dir: (f32, f32),
    length: f32,
    /// Which of the scan's leaves it is.
    blade: usize,
    /// Lean of its surface, added to its normals.
    tilt: (f32, f32),
    /// Its brightness against the scan's, -1 to 1.
    shade: f32,
}

/// The twig of one cell.
struct Twig {
    /// Where the stem ends (the last leaf starts there).
    end: f32,
    /// How far the stem's end lies off the centre line.
    bend: f32,
    half_width: f32,
    leaves: Vec<Placed>,
}

/// SplitMix64, to 0..1.
fn unit(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

impl Twig {
    /// The same twig for the same cell, whatever map is being built.
    fn grow(spray: &Spray, cell: usize, blades: usize) -> Twig {
        let mut rng = 0x7ee5_u64.wrapping_add(cell as u64 * 0x1_0001);
        let end = (1.0 - 0.95 * spray.leaf).max(0.1);
        let bend = (unit(&mut rng) - 0.5) * 0.1;
        let mut twig = Twig {
            end,
            bend,
            half_width: spray.stem,
            leaves: Vec::new(),
        };
        let side_leaves = spray.count.saturating_sub(1);
        let first_side = if unit(&mut rng) < 0.5 { 1.0 } else { -1.0 };
        for i in 0..side_leaves {
            let f = (i as f32 + 0.2 + 0.6 * unit(&mut rng)) / side_leaves as f32;
            let t = 0.02 + (end - 0.02) * f;
            let side = if i % 2 == 0 { first_side } else { -first_side };
            // Leaves close up towards the tip.
            let angle =
                (spray.angle * (1.0 - 0.35 * f) * (0.8 + 0.4 * unit(&mut rng))).to_radians();
            let length = spray.leaf * (0.72 + 0.36 * unit(&mut rng));
            let dir = (side * angle.sin(), angle.cos());
            let attach = (twig.centre(t), t);
            let stalk = spray.stalk * length;
            twig.leaves.push(Placed {
                attach,
                base: (attach.0 + dir.0 * stalk, attach.1 + dir.1 * stalk),
                dir,
                length,
                blade: (cell + 1 + i) % blades,
                tilt: ((unit(&mut rng) - 0.5) * 0.7, (unit(&mut rng) - 0.5) * 0.7),
                shade: unit(&mut rng) * 2.0 - 1.0,
            });
        }
        let angle = ((unit(&mut rng) - 0.5) * 24.0).to_radians();
        let attach = (twig.centre(end), end);
        twig.leaves.push(Placed {
            attach,
            base: attach,
            dir: (angle.sin(), angle.cos()),
            length: (1.0 - end).min(spray.leaf),
            blade: cell % blades,
            tilt: ((unit(&mut rng) - 0.5) * 0.4, (unit(&mut rng) - 0.5) * 0.4),
            shade: unit(&mut rng) * 2.0 - 1.0,
        });
        twig
    }

    /// The stem's centre line at `t`.
    fn centre(&self, t: f32) -> f32 {
        let s = t / self.end;
        self.bend * s * s
    }

    /// If `(x, t)` is on the stem or a leaf stalk: its place across it,
    /// -1 to 1.
    fn wood_at(&self, x: f32, t: f32) -> Option<f32> {
        if (0.0..=self.end).contains(&t) {
            let half = self.half_width * (1.0 - 0.6 * t / self.end);
            let offset = x - self.centre(t);
            if offset.abs() <= half {
                return Some(offset / half);
            }
        }
        let half = self.half_width * 0.4;
        self.leaves.iter().find_map(|leaf| {
            let (ax, at) = leaf.attach;
            let (dx, dt) = (leaf.base.0 - ax, leaf.base.1 - at);
            let length = (dx * dx + dt * dt).sqrt();
            if length < 1e-6 {
                return None;
            }
            let (ux, ut) = (dx / length, dt / length);
            let along = (x - ax) * ux + (t - at) * ut;
            // A little way into the blade, so no gap shows at its base.
            if !(0.0..=length + 0.1 * leaf.length).contains(&along) {
                return None;
            }
            let offset = (x - ax) * ut - (t - at) * ux;
            (offset.abs() <= half).then_some(offset / half)
        })
    }
}

impl Layout {
    pub fn size(&self) -> (usize, usize) {
        (self.columns * self.cell_width, self.rows * self.cell_height)
    }

    /// Half width over length of the species' outline at `t`: the profile's
    /// straight segments with their corners rounded (the mean over a tenth
    /// of the length), since a leaf's margin is a curve.
    fn half_width(&self, t: f32) -> f32 {
        const TAPS: usize = 9;
        (0..TAPS)
            .map(|i| {
                let offset = (i as f32 / (TAPS - 1) as f32 - 0.5) * 0.1;
                self.corner_profile((t + offset).clamp(0.0, 1.0))
            })
            .sum::<f32>()
            / TAPS as f32
    }

    fn corner_profile(&self, t: f32) -> f32 {
        let p = &self.profile;
        if p.is_empty() {
            return 0.5;
        }
        if t <= p[0].0 {
            return p[0].1;
        }
        for pair in p.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.0 {
                return a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0).max(1e-6);
            }
        }
        p[p.len() - 1].1
    }
}

impl Leaves {
    pub fn missing(&self) -> Option<&Path> {
        [&self.opacity, &self.species]
            .into_iter()
            .find(|path| !path.exists())
            .map(PathBuf::as_path)
    }

    pub fn layout(&self) -> Result<Layout, String> {
        let text = std::fs::read_to_string(&self.species)
            .map_err(|e| format!("{}: {e}", self.species.display()))?;
        let file: SpeciesFile =
            ron::from_str(&text).map_err(|e| format!("{}: {e}", self.species.display()))?;
        let leaves = file.leaves;
        if leaves.atlas.0 == 0 || leaves.atlas.1 == 0 || self.cell_height < 8 {
            return Err("leaf atlas needs cells, and cells need a height".into());
        }
        // Whole 4×4 blocks per cell, so cells start on block edges.
        let cell_width =
            ((self.cell_height as f32 * leaves.span / 4.0).round() as usize).max(1) * 4;
        Ok(Layout {
            columns: leaves.atlas.0,
            rows: leaves.atlas.1,
            cell_width,
            cell_height: self.cell_height,
            span: leaves.span,
            profile: leaves.profile,
            spray: leaves.spray.filter(|s| s.count > 0 && s.leaf > 0.0),
        })
    }

    /// Builds the atlas from `source` (any channel count) and the opacity
    /// map, both at the scan's full size. `normal` says the source is a
    /// tangent-space normal map, whose vectors turn with the leaf.
    pub fn assemble(
        &self,
        layout: &Layout,
        source: &LinearImage,
        opacity: &LinearImage,
        normal: bool,
    ) -> Result<LinearImage, String> {
        assert_eq!(opacity.channels, 1);
        assert_eq!(
            (source.width, source.height),
            (opacity.width, opacity.height)
        );
        let regions = match &self.regions {
            Some(regions) => regions.clone(),
            None => find_regions(opacity),
        };
        let leaves: Vec<Blade> = regions
            .iter()
            .enumerate()
            .filter_map(|(index, &(x, y, w, h))| {
                let tip = self
                    .tips
                    .as_ref()
                    .and_then(|tips| tips.get(index).copied())
                    .unwrap_or(self.tip);
                let view = View { x, y, w, h, tip };
                Blade::measure(view, opacity)
            })
            .collect();
        if leaves.is_empty() {
            return Err("no leaves found in the opacity map".into());
        }
        println!(
            "    {} leaves found, {} cells",
            leaves.len(),
            layout.columns * layout.rows
        );

        let twigs: Option<Vec<Twig>> = layout.spray.as_ref().map(|spray| {
            (0..layout.columns * layout.rows)
                .map(|cell| Twig::grow(spray, cell, leaves.len()))
                .collect()
        });

        let (width, height) = layout.size();
        let channels = source.channels;
        let inner = 1.0 - 2.0 * CELL_INSET;
        let turn_normal = normal && channels == 3;
        // A leaf's normal, turned from the scan's frame into the cell's.
        let turned = |texel: &mut [f32], tip: Tip, dir: (f32, f32), tilt: (f32, f32)| {
            let (nx, ny) = (2.0 * texel[0] - 1.0, 2.0 * texel[1] - 1.0);
            let (rx, ry) = match tip {
                Tip::Up => (nx, ny),
                Tip::Down => (-nx, -ny),
                Tip::Right => (-ny, nx),
                Tip::Left => (ny, -nx),
            };
            // `dir` is the leaf's up; its right is `dir` turned a quarter.
            let x = rx * dir.1 + ry * dir.0 + tilt.0;
            let y = -rx * dir.0 + ry * dir.1 + tilt.1;
            let scale = 0.95 / (x * x + y * y).sqrt().max(0.95);
            texel[0] = 0.5 + 0.5 * x * scale;
            texel[1] = 0.5 + 0.5 * y * scale;
        };
        let mut data = vec![0.0f32; width * height * channels];
        let mut cover = vec![0.0f32; width * height];
        data.par_chunks_mut(width * channels)
            .zip(cover.par_chunks_mut(width))
            .enumerate()
            .for_each(|(py, (row, cover_row))| {
                let cell_row = py / layout.cell_height;
                let v = ((py % layout.cell_height) as f32 + 0.5) / layout.cell_height as f32;
                let t = ((1.0 - v) - CELL_INSET) / inner;
                if !(0.0..=1.0).contains(&t) {
                    return;
                }
                let mut texel = vec![0.0f32; channels];
                for px in 0..width {
                    let cell = cell_row * layout.columns + px / layout.cell_width;
                    let u = ((px % layout.cell_width) as f32 + 0.5) / layout.cell_width as f32;
                    let x = (u - 0.5) * layout.span / inner;
                    let out = &mut row[px * channels..(px + 1) * channels];
                    let Some(twigs) = &twigs else {
                        // One leaf to the cell.
                        let blade = &leaves[cell % leaves.len()];
                        let target = self.reoutline.then(|| layout.half_width(t).max(0.004));
                        // Source pixels per atlas pixel, for the sample count.
                        let step = blade.length / (layout.cell_height as f32 * inner);
                        let covered = blade.sample(source, opacity, x, t, target, step, &mut texel);
                        if covered > 0.0 {
                            if turn_normal {
                                turned(&mut texel, blade.view.tip, (0.0, 1.0), (0.0, 0.0));
                            }
                            out.copy_from_slice(&texel);
                            cover_row[px] = covered;
                        }
                        continue;
                    };
                    // A twig: the topmost leaf here (the last grown), else
                    // the wood, else the soft edge of a leaf.
                    let twig = &twigs[cell];
                    let mut edge = 0.0f32;
                    let mut solid = false;
                    for leaf in twig.leaves.iter().rev() {
                        let (dx, dt) = (x - leaf.base.0, t - leaf.base.1);
                        let along = (dx * leaf.dir.0 + dt * leaf.dir.1) / leaf.length;
                        let across = (dx * leaf.dir.1 - dt * leaf.dir.0) / leaf.length;
                        if !(0.0..=1.0).contains(&along) || across.abs() > 0.8 {
                            continue;
                        }
                        let blade = &leaves[leaf.blade];
                        let target = self.reoutline.then(|| layout.half_width(along).max(0.004));
                        let step = blade.length / (leaf.length * layout.cell_height as f32 * inner);
                        let covered =
                            blade.sample(source, opacity, across, along, target, step, &mut texel);
                        if covered <= edge {
                            continue;
                        }
                        if turn_normal {
                            turned(&mut texel, blade.view.tip, leaf.dir, leaf.tilt);
                        } else if self.shade > 0.0 {
                            let gain = 1.0 + 0.5 * self.shade * leaf.shade;
                            texel.iter_mut().for_each(|c| *c = (*c * gain).min(1.0));
                        }
                        out.copy_from_slice(&texel);
                        edge = covered;
                        if covered > 0.5 {
                            solid = true;
                            break;
                        }
                    }
                    cover_row[px] = edge;
                    if solid {
                        continue;
                    }
                    let Some(place) = twig.wood_at(x, t) else {
                        continue;
                    };
                    if turn_normal {
                        out.copy_from_slice(&[0.5 + 0.4 * place, 0.5, 1.0]);
                    } else if let Some((a, b, c)) = self.stem {
                        for (value, wood) in out.iter_mut().zip([a, b, c]) {
                            *value = wood;
                        }
                    } else {
                        continue;
                    }
                    cover_row[px] = 1.0;
                }
            });

        let mut atlas = LinearImage {
            width,
            height,
            channels,
            data,
        };
        if self.fill {
            let flat = if normal { Some([0.5, 0.5, 1.0]) } else { None };
            fill_empty(&mut atlas, &cover, flat);
        }
        Ok(atlas)
    }
}

/// A region of the scan seen with the leaf upright: `a` runs across the
/// blade and `b` from the stalk end to the tip, both in source pixels.
#[derive(Clone, Copy)]
struct View {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    tip: Tip,
}

impl View {
    fn across(&self) -> usize {
        match self.tip {
            Tip::Up | Tip::Down => self.w,
            Tip::Left | Tip::Right => self.h,
        }
    }

    fn along(&self) -> usize {
        match self.tip {
            Tip::Up | Tip::Down => self.h,
            Tip::Left | Tip::Right => self.w,
        }
    }

    /// Source position of `(a, b)`. All four are turns, never mirrors.
    fn source_at(self, a: f32, b: f32) -> (f32, f32) {
        let (x, y, w, h) = (self.x as f32, self.y as f32, self.w as f32, self.h as f32);
        match self.tip {
            Tip::Up => (x + a, y + h - b),
            Tip::Down => (x + w - a, y + b),
            Tip::Right => (x + b, y + a),
            Tip::Left => (x + w - b, y + h - a),
        }
    }
}

/// One measured leaf.
struct Blade {
    view: View,
    /// Row where the blade starts (above the stalk) and its length, pixels.
    base: f32,
    length: f32,
    /// Midrib line: its `a` at the base and at the tip.
    axis: (f32, f32),
    /// Per row of the blade: the leaf's own edges (`a`), for keeping
    /// neighbours out, and the smoothed distance of each edge from the axis.
    edges: Vec<(f32, f32)>,
    smooth: Vec<(f32, f32)>,
}

impl Blade {
    fn measure(view: View, opacity: &LinearImage) -> Option<Blade> {
        let (across, along) = (view.across(), view.along());
        let opaque = |a: usize, b: usize| {
            let (x, y) = view.source_at(a as f32 + 0.5, b as f32 + 0.5);
            let (x, y) = (x as usize, y as usize);
            x < opacity.width && y < opacity.height && opacity.data[y * opacity.width + x] > 0.5
        };
        // The leaf is the island of opacity that holds the longest run of
        // the middle rows. Its extent per row is its outline: holes, and the
        // gaps between lobes or needles, stay inside it, and neighbours
        // that reach into the region stay out.
        let grid: Vec<bool> = (0..along)
            .flat_map(|b| (0..across).map(move |a| (a, b)))
            .map(|(a, b)| opaque(a, b))
            .collect();
        let mut seed: Option<(usize, usize, usize)> = None;
        for b in along * 2 / 5..(along * 3 / 5).max(along * 2 / 5 + 1) {
            let mut start = None;
            for a in 0..=across {
                let on = a < across && grid[b * across + a];
                match (on, start) {
                    (true, None) => start = Some(a),
                    (false, Some(s)) => {
                        if seed.is_none_or(|x| a - s > x.2) {
                            seed = Some(((s + a) / 2, b, a - s));
                        }
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        let (seed_a, seed_b, _) = seed?;
        let mut runs: Vec<Option<(f32, f32)>> = vec![None; along];
        let mut seen = vec![false; across * along];
        let mut stack = vec![(seed_a, seed_b)];
        seen[seed_b * across + seed_a] = true;
        while let Some((a, b)) = stack.pop() {
            let (l, r) = runs[b].unwrap_or((a as f32, a as f32 + 1.0));
            runs[b] = Some((l.min(a as f32), r.max(a as f32 + 1.0)));
            let mut visit = |na: usize, nb: usize| {
                let at = nb * across + na;
                if grid[at] && !seen[at] {
                    seen[at] = true;
                    stack.push((na, nb));
                }
            };
            if a > 0 {
                visit(a - 1, b);
            }
            if a + 1 < across {
                visit(a + 1, b);
            }
            if b > 0 {
                visit(a, b - 1);
            }
            if b + 1 < along {
                visit(a, b + 1);
            }
        }
        drop((grid, seen));
        let width = |b: usize| runs[b].map_or(0.0, |(l, r)| r - l);
        let widest = (0..along).map(width).fold(0.0, f32::max);
        if widest < 4.0 {
            return None;
        }
        let tip = (0..along).rev().find(|&b| width(b) >= 1.0)?;
        // The blade starts where the leaf stays wider than a stalk.
        let hold = (along / 50).max(1);
        let base =
            (0..tip).find(|&b| (b..(b + hold).min(tip)).all(|k| width(k) >= 0.12 * widest))?;
        let length = (tip + 1 - base) as f32;
        if length < 8.0 {
            return None;
        }
        let centre = |from: usize, to: usize| {
            let centres: Vec<f32> = (from..to)
                .filter_map(|b| runs[b].map(|(l, r)| (l + r) * 0.5))
                .collect();
            centres.iter().sum::<f32>() / centres.len().max(1) as f32
        };
        let span = (length * 0.04).ceil() as usize;
        let axis = (centre(base, base + span), centre(tip + 1 - span, tip + 1));

        let rows = tip + 1 - base;
        let axis_at = |i: usize| axis.0 + (axis.1 - axis.0) * (i as f32 + 0.5) / rows as f32;
        let edges: Vec<(f32, f32)> = (0..rows)
            .map(|i| runs[base + i].unwrap_or((axis_at(i), axis_at(i))))
            .collect();
        let reach: Vec<(f32, f32)> = edges
            .iter()
            .enumerate()
            .map(|(i, &(l, r))| ((axis_at(i) - l).max(0.0), (r - axis_at(i)).max(0.0)))
            .collect();
        // Smooth over 3 % of the length: the outline without its teeth.
        let radius = ((length * 0.015) as usize).max(2);
        let smooth = (0..rows)
            .map(|i| {
                let window = &reach[i.saturating_sub(radius)..(i + radius + 1).min(rows)];
                let n = window.len() as f32;
                (
                    window.iter().map(|e| e.0).sum::<f32>() / n,
                    window.iter().map(|e| e.1).sum::<f32>() / n,
                )
            })
            .collect();
        Some(Blade {
            view,
            base: base as f32,
            length,
            axis,
            edges,
            smooth,
        })
    }

    /// Samples the leaf at `x` (blade lengths from the midrib) and `t`
    /// (0 base, 1 tip) into `texel`; returns the opacity there. `target` is
    /// the outline's half width at `t` when reshaping.
    #[allow(clippy::too_many_arguments)]
    fn sample(
        &self,
        source: &LinearImage,
        opacity: &LinearImage,
        x: f32,
        t: f32,
        target: Option<f32>,
        step: f32,
        texel: &mut [f32],
    ) -> f32 {
        let rows = self.edges.len();
        let i = ((t * self.length) as usize).min(rows - 1);
        let axis = self.axis.0 + (self.axis.1 - self.axis.0) * t;
        let offset = match target {
            Some(half) => {
                let (left, right) = self.smooth[i];
                x / half * if x < 0.0 { left } else { right }
            }
            None => x * self.length,
        };
        let a = axis + offset;
        let (left, right) = self.edges[i];
        if a < left - 2.0 || a > right + 2.0 {
            return 0.0;
        }
        let b = self.base + t * self.length;
        let n = (step.ceil() as usize).clamp(1, 4);
        texel.fill(0.0);
        let mut covered = 0.0;
        for j in 0..n {
            for k in 0..n {
                let da = ((k as f32 + 0.5) / n as f32 - 0.5) * step;
                let db = ((j as f32 + 0.5) / n as f32 - 0.5) * step;
                let (sx, sy) = self.view.source_at(a + da, b + db);
                covered += bilinear(opacity, sx, sy, &mut [0.0]);
                let mut tap = [0.0f32; 4];
                bilinear(source, sx, sy, &mut tap[..source.channels]);
                for (sum, value) in texel.iter_mut().zip(tap) {
                    *sum += value;
                }
            }
        }
        let scale = 1.0 / (n * n) as f32;
        texel.iter_mut().for_each(|c| *c *= scale);
        covered * scale
    }
}

/// Bilinear fetch at a continuous position (pixel centres at +0.5), edges
/// clamped. Writes the channels to `out` and returns channel 0.
fn bilinear(image: &LinearImage, x: f32, y: f32, out: &mut [f32]) -> f32 {
    let fx = (x - 0.5).clamp(0.0, (image.width - 1) as f32);
    let fy = (y - 0.5).clamp(0.0, (image.height - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = (
        (x0 + 1).min(image.width - 1),
        (y0 + 1).min(image.height - 1),
    );
    let (kx, ky) = (fx - x0 as f32, fy - y0 as f32);
    let c = image.channels;
    for (channel, value) in out.iter_mut().enumerate().take(c) {
        let at = |x: usize, y: usize| image.data[(y * image.width + x) * c + channel];
        let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * kx;
        let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * kx;
        *value = top + (bottom - top) * ky;
    }
    out[0]
}

/// The leaves of a scan: bounding boxes of the large islands of its opacity
/// map, in reading order.
fn find_regions(opacity: &LinearImage) -> Vec<(usize, usize, usize, usize)> {
    let factor = opacity.width.div_ceil(1024).max(1);
    let (w, h) = (opacity.width / factor, opacity.height / factor);
    let on = |x: usize, y: usize| opacity.data[(y * factor) * opacity.width + x * factor] > 0.5;
    let mut seen = vec![false; w * h];
    // (area, min x, min y, max x, max y)
    let mut islands: Vec<(usize, usize, usize, usize, usize)> = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        let (sx, sy) = (start % w, start / w);
        if seen[start] || !on(sx, sy) {
            continue;
        }
        let mut island = (0, sx, sy, sx, sy);
        seen[start] = true;
        stack.push((sx, sy));
        while let Some((x, y)) = stack.pop() {
            island.0 += 1;
            island.1 = island.1.min(x);
            island.2 = island.2.min(y);
            island.3 = island.3.max(x);
            island.4 = island.4.max(y);
            let mut visit = |nx: usize, ny: usize| {
                if !seen[ny * w + nx] && on(nx, ny) {
                    seen[ny * w + nx] = true;
                    stack.push((nx, ny));
                }
            };
            if x > 0 {
                visit(x - 1, y);
            }
            if x + 1 < w {
                visit(x + 1, y);
            }
            if y > 0 {
                visit(x, y - 1);
            }
            if y + 1 < h {
                visit(x, y + 1);
            }
        }
        islands.push(island);
    }
    let largest = islands.iter().map(|i| i.0).max().unwrap_or(0);
    islands.retain(|i| i.0 * 5 >= largest);

    // Reading order: bands of leaves top to bottom, left to right in each.
    islands.sort_by_key(|i| i.2 + i.4);
    let mut heights: Vec<usize> = islands.iter().map(|i| i.4 - i.2).collect();
    heights.sort_unstable();
    let typical = heights.get(heights.len() / 2).copied().unwrap_or(0);
    let mut ordered = Vec::new();
    let mut band: Vec<(usize, usize, usize, usize, usize)> = Vec::new();
    for island in islands {
        if band
            .first()
            .is_some_and(|first| island.2 + island.4 > first.2 + first.4 + typical)
        {
            band.sort_by_key(|i| i.1);
            ordered.append(&mut band);
        }
        band.push(island);
    }
    band.sort_by_key(|i| i.1);
    ordered.append(&mut band);

    ordered
        .into_iter()
        .map(|(_, x0, y0, x1, y1)| {
            let x = x0.saturating_sub(2) * factor;
            let y = y0.saturating_sub(2) * factor;
            let right = ((x1 + 3) * factor).min(opacity.width);
            let bottom = ((y1 + 3) * factor).min(opacity.height);
            (x, y, right - x, bottom - y)
        })
        .collect()
}

/// Fills the texels with no leaf from the leaf around them (push-pull):
/// each empty texel takes the average of the nearest covered ones. `flat`
/// is used where nothing is covered at all.
fn fill_empty(image: &mut LinearImage, cover: &[f32], flat: Option<[f32; 3]>) {
    let c = image.channels;
    struct Level {
        w: usize,
        h: usize,
        /// Colour sums, then the weight, per texel.
        data: Vec<f32>,
    }
    let mut levels = vec![Level {
        w: image.width,
        h: image.height,
        data: {
            let mut data = vec![0.0f32; image.width * image.height * (c + 1)];
            for (i, texel) in data.chunks_mut(c + 1).enumerate() {
                if cover[i] > 0.5 {
                    texel[..c].copy_from_slice(&image.data[i * c..(i + 1) * c]);
                    texel[c] = 1.0;
                }
            }
            data
        },
    }];
    while levels.last().is_some_and(|l| l.w > 1 || l.h > 1) {
        let prev = levels.last().expect("non-empty");
        let (w, h) = (prev.w.div_ceil(2), prev.h.div_ceil(2));
        let mut data = vec![0.0f32; w * h * (c + 1)];
        for y in 0..prev.h {
            for x in 0..prev.w {
                let from = (y * prev.w + x) * (c + 1);
                let to = ((y / 2) * w + x / 2) * (c + 1);
                for k in 0..=c {
                    data[to + k] += prev.data[from + k];
                }
            }
        }
        levels.push(Level { w, h, data });
    }
    // Pull: an empty texel takes its parent's mean.
    for index in (0..levels.len() - 1).rev() {
        let (fine, coarse) = levels.split_at_mut(index + 1);
        let (fine, coarse) = (&mut fine[index], &coarse[0]);
        for y in 0..fine.h {
            for x in 0..fine.w {
                let at = (y * fine.w + x) * (c + 1);
                if fine.data[at + c] > 0.0 {
                    continue;
                }
                let parent = ((y / 2) * coarse.w + x / 2) * (c + 1);
                let weight = coarse.data[parent + c];
                if weight > 0.0 {
                    for k in 0..c {
                        fine.data[at + k] = coarse.data[parent + k] / weight;
                    }
                    fine.data[at + c] = 1.0;
                }
            }
        }
    }
    let base = &levels[0];
    for i in 0..image.width * image.height {
        if cover[i] > 0.5 {
            continue;
        }
        let weight = base.data[i * (c + 1) + c];
        for k in 0..c {
            image.data[i * c + k] = if weight > 0.0 {
                base.data[i * (c + 1) + k] / weight
            } else {
                flat.map_or(0.0, |f| f[k.min(2)])
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two elliptical leaves side by side, tips up, each with its own
    /// colour; the left one 60 px wide, the right one 30.
    fn scan() -> (LinearImage, LinearImage) {
        let (w, h) = (200, 120);
        let mut colour = vec![0.0f32; w * h * 3];
        let mut opacity = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                for (cx, half, value) in [(50.0, 30.0, 0.25), (150.0, 15.0, 0.75)] {
                    let dx = (x as f32 + 0.5 - cx) / half;
                    let dy = (y as f32 + 0.5 - 60.0) / 50.0;
                    if dx * dx + dy * dy < 1.0 {
                        opacity[y * w + x] = 1.0;
                        colour[(y * w + x) * 3..][..3].fill(value);
                    }
                }
            }
        }
        (
            LinearImage {
                width: w,
                height: h,
                channels: 3,
                data: colour,
            },
            LinearImage {
                width: w,
                height: h,
                channels: 1,
                data: opacity,
            },
        )
    }

    fn layout(profile: Vec<(f32, f32)>) -> Layout {
        Layout {
            columns: 2,
            rows: 1,
            cell_width: 64,
            cell_height: 64,
            span: 1.0,
            profile,
            spray: None,
        }
    }

    fn job(reoutline: bool, fill: bool) -> Leaves {
        Leaves {
            opacity: PathBuf::new(),
            species: PathBuf::new(),
            tip: Tip::Up,
            regions: None,
            tips: None,
            cell_height: 64,
            reoutline,
            fill,
            stem: None,
            shade: 0.0,
        }
    }

    #[test]
    fn islands_are_found_in_reading_order() {
        let (_, opacity) = scan();
        let regions = find_regions(&opacity);
        assert_eq!(regions.len(), 2);
        assert!(regions[0].0 < regions[1].0);
        assert!(regions[0].2 > regions[1].2, "the left leaf is the wide one");
    }

    #[test]
    fn leaves_fill_their_cells_upright() {
        let (colour, opacity) = scan();
        let atlas = job(false, false)
            .assemble(&layout(Vec::new()), &colour, &opacity, false)
            .unwrap();
        assert_eq!((atlas.width, atlas.height), (128, 64));
        let at = |x: usize, y: usize| atlas.data[(y * 128 + x) * 3];
        // Cell centres carry each leaf's colour; the inset border is empty.
        assert!((at(32, 32) - 0.25).abs() < 0.02);
        assert!((at(96, 32) - 0.75).abs() < 0.02);
        assert_eq!(at(32, 0), 0.0);
        assert_eq!(at(32, 63), 0.0);
        // The wide leaf is 0.6 of its length across: about 35 of 64 px.
        let across = (0..64).filter(|&x| at(x, 32) > 0.1).count();
        assert!((33..=38).contains(&across), "{across}");
    }

    #[test]
    fn reoutlining_gives_both_leaves_the_species_width() {
        let (colour, opacity) = scan();
        // A blade 0.2 of its length wide at the middle.
        let profile = vec![(0.0, 0.02), (0.5, 0.1), (1.0, 0.02)];
        let atlas = job(true, false)
            .assemble(&layout(profile), &colour, &opacity, false)
            .unwrap();
        let at = |x: usize, y: usize| atlas.data[(y * 128 + x) * 3];
        for cell in 0..2 {
            let across = (0..64).filter(|&x| at(cell * 64 + x, 32) > 0.1).count();
            assert!((10..=14).contains(&across), "cell {cell}: {across}");
        }
    }

    #[test]
    fn filling_spreads_colour_and_keeps_the_leaf() {
        let (colour, opacity) = scan();
        let atlas = job(false, true)
            .assemble(&layout(Vec::new()), &colour, &opacity, false)
            .unwrap();
        let at = |x: usize, y: usize| atlas.data[(y * 128 + x) * 3];
        assert!((at(32, 32) - 0.25).abs() < 0.02);
        // Corners of each cell take the nearer leaf's colour, not black.
        assert!(at(0, 0) > 0.2 && at(0, 0) < 0.3, "{}", at(0, 0));
        assert!(at(127, 63) > 0.6, "{}", at(127, 63));
    }

    #[test]
    fn sideways_leaves_stand_up_and_their_normals_turn() {
        // One leaf lying with its tip to the right, 100 long and 40 wide,
        // its normals leaning towards the tip (+x in the scan).
        let (w, h) = (120, 60);
        let mut normal = vec![0.5f32; w * h * 3];
        let mut opacity = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let dx = (x as f32 + 0.5 - 60.0) / 50.0;
                let dy = (y as f32 + 0.5 - 30.0) / 20.0;
                if dx * dx + dy * dy < 1.0 {
                    opacity[y * w + x] = 1.0;
                    normal[(y * w + x) * 3] = 0.8;
                }
            }
        }
        let leaves = Leaves {
            tip: Tip::Right,
            ..job(false, false)
        };
        let layout = Layout {
            columns: 1,
            rows: 1,
            ..layout(Vec::new())
        };
        let atlas = leaves
            .assemble(
                &layout,
                &LinearImage {
                    width: w,
                    height: h,
                    channels: 3,
                    data: normal,
                },
                &LinearImage {
                    width: w,
                    height: h,
                    channels: 1,
                    data: opacity,
                },
                true,
            )
            .unwrap();
        let at = |x: usize, y: usize, k: usize| atlas.data[(y * 64 + x) * 3 + k];
        // Upright now: taller than wide, and leaning up (+y), not right.
        let across = (0..64).filter(|&x| at(x, 32, 2) > 0.1).count();
        let along = (0..64).filter(|&y| at(32, y, 2) > 0.1).count();
        assert!(along > 2 * across, "{along} by {across}");
        assert!((at(32, 32, 0) - 0.5).abs() < 0.02);
        assert!((at(32, 32, 1) - 0.8).abs() < 0.02);
    }

    #[test]
    fn repo_species_files_give_layouts() {
        for species in ["silver_birch", "white_willow", "scots_pine", "black_alder"] {
            let leaves = Leaves {
                species: PathBuf::from(format!(
                    "{}/../../assets/models/vegetation/species/{species}.ron",
                    env!("CARGO_MANIFEST_DIR")
                )),
                cell_height: 2048,
                ..job(true, true)
            };
            let layout = leaves.layout().unwrap();
            assert_eq!(layout.cell_width % 4, 0);
            assert!(layout.half_width(0.5) > 0.0);
        }
    }
}
