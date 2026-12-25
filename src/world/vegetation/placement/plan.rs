/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where every plant stands: the same list for the same seed.
//!
//! Each kind of stand is scattered in turn, big plants first, over a
//! jittered grid that covers the whole map: a grid cell holds at most one
//! candidate, placed and judged by hashes of that cell, the layer and the
//! seed, and kept with a chance that follows the stand's density there. A
//! candidate is dropped at once if its place will not have it (off the
//! map, on a path, at the spawn point, on land that does not grow it).
//!
//! The map is planned in 64 m cells, any one of them alone
//! ([`plan_cell`]). What keeps two plants out of each other's space is
//! therefore decided from the candidates and not from what was planted
//! before: a candidate gives way to every candidate before it in the
//! order (layer by layer, then row by row) that stands in its space,
//! whether or not that one was kept itself. That needs only the
//! candidates within a few metres, so a cell is planned from itself and a
//! margin, and two cells always agree about the plants along their seam.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::land::{CopseKind, Land};
use crate::world::{
    grass::generation::hash::{pcg3d, unit},
    map::LandClass,
    vegetation::species::SpeciesTable,
};

/// Seed of the vegetation: change it and every plant moves.
pub const VEGETATION_SEED: u32 = 0x0b1e_55ed;

/// Edge of a cell of the plan, metres: the terrain's chunk.
pub const CELL: f32 = 64.0;

/// Trees keep this far from the spawn point, smaller plants a third of it.
const SPAWN_CLEARING: f32 = 15.0;
/// Nothing but weeds grows where the ground is worn more than this.
const PATH: f32 = 0.4;
/// Cell of the grid that finds the candidates near a place, metres.
const SPACE_CELL: f32 = 6.0;
/// A plant's space, as a share of its crown's radius, and its bounds.
const SPACE_SHARE: f32 = 0.42;
const SPACE_RANGE: (f32, f32) = (0.2, 2.8);
/// Wetness of the land over which the ground turns from dry to damp
/// enough for alder and willow, and to wet enough for reed
/// (`Land::wetness`). The generated map's hollows rarely pass 0.5; open
/// ground sits near 0.1.
const DAMP: (f32, f32) = (0.26, 0.36);
const REED: (f32, f32) = (0.36, 0.48);
/// A lone tree has no other tree within this distance, metres.
const LONE_CLEARANCE: f32 = 24.0;
/// Saplings that have seeded themselves on a fallow field, per square
/// metre: the odd one.
const FIELD_SAPLINGS: f32 = 0.0006;
/// How far beyond a cell its plan reads, metres. Small plants: the
/// widest two spaces. Trees: that, and a lone tree's clearance, since a
/// lone tree in the margin stands or not by the trees round it.
const SMALL_MARGIN: f32 = 2.0 * SPACE_RANGE.1 + 0.4;
const TREE_MARGIN: f32 = SMALL_MARGIN + LONE_CLEARANCE;

/// The scatter layers, in the order they are planted: each has its own
/// hashes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Belt = 1,
    Forest,
    Copse,
    Wet,
    Lone,
    Understory,
    Edge,
    Reed,
    Weed,
}

/// One plant in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub species: &'static str,
    pub age: &'static str,
    /// Which grown plant of that species and age (wraps round).
    pub pick: u32,
    /// World XZ of its foot.
    pub xz: Vec2,
    /// Turn about Y, radians.
    pub yaw: f32,
    pub scale: f32,
    /// Radius of its crown, metres, scale included.
    pub crown: f32,
    /// Height, metres, scale included.
    pub height: f32,
    /// Radius of its trunk at the ground, metres, scale included.
    pub trunk: f32,
}

impl Placed {
    /// Whether it is a tree (not a sapling, a shrub or a weed).
    pub fn is_tree(&self) -> bool {
        self.height > 6.0
    }
}

/// A plant's space: no other plant's space may overlap it, metres.
pub fn space_of(plant: &Placed) -> f32 {
    (plant.crown * SPACE_SHARE).clamp(SPACE_RANGE.0, SPACE_RANGE.1)
}

/// Where a candidate comes in the order of planting: its layer, then its
/// place in the layer's scan.
type Order = (Layer, u32, u32);

/// A plant that its place would have, before its neighbours have a say.
struct Candidate {
    placed: Placed,
    space: f32,
    tree: bool,
    order: Order,
}

/// A square of the map, world XZ: `min` inside, `max` outside.
#[derive(Clone, Copy)]
struct Region {
    min: Vec2,
    max: Vec2,
}

impl Region {
    fn grown(self, by: f32) -> Self {
        Self {
            min: self.min - by,
            max: self.max + by,
        }
    }

    fn contains(self, p: Vec2) -> bool {
        p.cmpge(self.min).all() && p.cmplt(self.max).all()
    }
}

/// Finds the candidates near a place.
struct Near {
    min: Vec2,
    side: usize,
    cells: Vec<Vec<usize>>,
}

impl Near {
    fn new(region: Region) -> Self {
        let side = ((region.max.x - region.min.x) / SPACE_CELL).ceil() as usize + 1;
        Self {
            min: region.min,
            side,
            cells: vec![Vec::new(); side * side],
        }
    }

    fn cell(&self, p: Vec2) -> (usize, usize) {
        let at = |v: f32| ((v / SPACE_CELL).max(0.0) as usize).min(self.side - 1);
        (at(p.x - self.min.x), at(p.y - self.min.y))
    }

    fn add(&mut self, p: Vec2, index: usize) {
        let (c, r) = self.cell(p);
        self.cells[r * self.side + c].push(index);
    }

    /// The candidates within `reach` metres of a point, and some beyond.
    fn near(&self, p: Vec2, reach: f32) -> impl Iterator<Item = usize> + '_ {
        let (c0, r0) = self.cell(p - reach);
        let (c1, r1) = self.cell(p + reach);
        (r0..=r1)
            .flat_map(move |r| (c0..=c1).map(move |c| r * self.side + c))
            .flat_map(|i| self.cells[i].iter().copied())
    }
}

/// Gathers the candidates of a part of the map.
struct Planter<'a> {
    land: &'a Land,
    table: &'a SpeciesTable,
    seed: u32,
    candidates: Vec<Candidate>,
    near: Near,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Picks from weighted choices with a unit random number.
fn weighted<T: Copy>(choices: &[(T, f32)], u: f32) -> T {
    let total: f32 = choices.iter().map(|c| c.1.max(0.0)).sum();
    let mut left = u * total;
    for (choice, weight) in choices {
        left -= weight.max(0.0);
        if left < 0.0 {
            return *choice;
        }
    }
    choices[choices.len() - 1].0
}

type Kind = (&'static str, &'static str);

impl Planter<'_> {
    fn salt(&self, layer: Layer) -> u32 {
        self.seed ^ (layer as u32).wrapping_mul(0x9e37_79b9)
    }

    /// Makes a plant at `p` a candidate if its place will have it.
    /// `words` are its hashes; `planted` is a shelterbelt's own tree.
    fn offer(&mut self, (species, age): Kind, p: Vec2, words: [u32; 3], order: Order) {
        let Some(kind) = self.table.get(species) else {
            return;
        };
        let (Some(height), Some(crown), Some(trunk)) = (
            kind.height(age),
            kind.crown_radius(age),
            kind.trunk_radius(age),
        ) else {
            return;
        };
        let r = pcg3d(words).map(unit);
        let scale = 0.85 + 0.3 * r[0];
        let placed = Placed {
            species,
            age,
            pick: words[0] >> 8,
            xz: p,
            yaw: TAU * r[1],
            scale,
            crown: crown * scale,
            height: height * scale,
            trunk: trunk * scale,
        };
        let tree = placed.is_tree();
        let weed = species == "dead_weed";
        let clearing = if tree {
            SPAWN_CLEARING
        } else {
            SPAWN_CLEARING / 3.0
        };
        let land = self.land;
        if !land.inside(p)
            || p.distance(land.spawn()) < clearing
            || (!weed && land.trampled(p) > PATH)
            || (weed && land.trampled(p) > 0.8)
            || !land.allows(p, species, age, order.0 == Layer::Belt)
        {
            return;
        }
        self.near.add(p, self.candidates.len());
        self.candidates.push(Candidate {
            placed,
            space: space_of(&placed),
            tree,
            order,
        });
    }

    /// Whether a tree of the layers gathered so far would stand within
    /// `reach` metres of a point.
    fn tree_within(&self, p: Vec2, reach: f32) -> bool {
        self.near.near(p, reach).any(|i| {
            let other = &self.candidates[i];
            other.tree && p.distance(other.placed.xz) < reach
        })
    }

    /// The cells of a layer's grid of `cell` metres that reach into a
    /// region, with each one's hashes and its candidate's place there.
    fn grid(
        &self,
        layer: Layer,
        cell: f32,
        region: Region,
    ) -> impl Iterator<Item = ((u32, u32), [u32; 3], Vec2)> + use<> {
        let (min, salt) = (self.land.min(), self.salt(layer));
        let cells = (self.land.size() / cell).ceil() as u32;
        let range = |from: f32, to: f32| {
            let at = |v: f32| ((v / cell).floor().max(0.0) as u32).min(cells.saturating_sub(1));
            at(from)..=at(to)
        };
        let columns = range(region.min.x - min.x, region.max.x - min.x);
        range(region.min.y - min.y, region.max.y - min.y)
            .flat_map(move |cz| columns.clone().map(move |cx| (cx, cz)))
            .filter_map(move |(cx, cz)| {
                let h = pcg3d([cx, cz, salt]);
                let p = Vec2::new(cx as f32 + unit(h[0]), cz as f32 + unit(h[1])) * cell + min;
                region.contains(p).then_some(((cx, cz), h, p))
            })
    }

    /// Scatters one layer over a region: a candidate per `cell`-metre
    /// cell, offered with the chance `rule` gives for its place (plants
    /// per square metre and what to plant, from two unit random numbers).
    fn scatter(
        &mut self,
        layer: Layer,
        cell: f32,
        region: Region,
        rule: impl Fn(&Land, Vec2, f32, f32) -> Option<(f32, Kind)>,
    ) {
        let land = self.land;
        for ((cx, cz), h, p) in self.grid(layer, cell, region) {
            let k = pcg3d(h);
            let Some((density, kind)) = rule(land, p, unit(k[0]), unit(k[1])) else {
                continue;
            };
            if unit(h[2]) < density * cell * cell {
                self.offer(kind, p, k, (layer, cz, cx));
            }
        }
    }

    /// The shelterbelts: two rows of trees 3.6 m apart, planted in blocks
    /// of one species, with the gaps forty years leave.
    fn belts(&mut self, region: Region) {
        const ROWS: f32 = 3.6;
        const STEP: f32 = 3.4;
        const BLOCK: f32 = 42.0;
        let land = self.land;
        let salt = self.salt(Layer::Belt);
        for (index, belt) in land.belts.iter().enumerate() {
            let (along, across) = belt.axes();
            let steps = (belt.length() / STEP) as u32;
            for step in 0..steps {
                for row in 0..2u32 {
                    let h = pcg3d([step, row + 2 * index as u32, salt]);
                    let k = pcg3d(h);
                    // A gap: a tree that died and was not replaced.
                    if unit(h[2]) < 0.16 {
                        continue;
                    }
                    let p = belt.from
                        + along
                            * ((step as f32 + 0.5 * row as f32 + 0.3 * (unit(h[0]) - 0.5)) * STEP)
                        + across * ((row as f32 - 0.5) * ROWS + 0.7 * (unit(h[1]) - 0.5));
                    if !region.contains(p)
                        || land.forest_depth(p) > -6.0
                        || land.wetness(p) > DAMP.1 + 0.15
                    {
                        continue;
                    }
                    let block = (step as f32 * STEP / BLOCK) as u32;
                    let b = pcg3d([block, 77 + index as u32, salt]);
                    let species = weighted(
                        &[
                            ("silver_birch", 0.55),
                            ("pedunculate_oak", 0.25),
                            ("aspen", 0.2),
                        ],
                        unit(b[0]),
                    );
                    let age = if unit(k[0]) < 0.78 { "mature" } else { "young" };
                    let order = (Layer::Belt, index as u32, 2 * step + row);
                    self.offer((species, age), p, k, order);
                }
            }
        }
    }

    /// The trees: belts, forest, copses and wet ground, over `region`.
    fn trees(&mut self, region: Region) {
        self.belts(region);

        // The forest's canopy trees.
        self.scatter(Layer::Forest, 4.2, region, |land, p, u, v| {
            let depth = land.forest_depth(p);
            if depth < -3.0 {
                return None;
            }
            let wet = land.wetness(p);
            let edge = 1.0 - smoothstep(0.0, 18.0, depth);
            let pine = land.pine_share(p) * (1.0 - smoothstep(DAMP.0, DAMP.1, wet));
            let species = weighted(
                &[
                    ("scots_pine", 0.15 + pine),
                    ("silver_birch", 0.35 + 0.5 * edge + 0.3 * (1.0 - pine)),
                    ("aspen", 0.9 * land.aspen_share(p)),
                    ("pedunculate_oak", 0.1 + 0.1 * (1.0 - pine)),
                    ("black_alder", 2.0 * smoothstep(DAMP.0, DAMP.1, wet)),
                ],
                u,
            );
            let age = if v < 0.62 - 0.25 * edge {
                "mature"
            } else {
                "young"
            };
            Some((0.036 * smoothstep(-3.0, 8.0, depth), (species, age)))
        });

        // The copses: thick in the middle, young at the rim.
        self.scatter(Layer::Copse, 4.0, region, |land, p, u, v| {
            let (copse, inside) = land.copse(p)?;
            let species = match copse.kind {
                CopseKind::Birch => weighted(
                    &[
                        ("silver_birch", 0.6),
                        ("aspen", 0.3),
                        ("pedunculate_oak", 0.1),
                    ],
                    u,
                ),
                CopseKind::Oak => weighted(&[("pedunculate_oak", 0.65), ("silver_birch", 0.35)], u),
                CopseKind::Pine => weighted(&[("scots_pine", 0.8), ("silver_birch", 0.2)], u),
            };
            let age = if v < 0.25 + 0.6 * smoothstep(0.1, 0.5, inside) {
                "mature"
            } else {
                "young"
            };
            Some((0.045 * smoothstep(0.0, 0.3, inside), (species, age)))
        });

        // Wet ground: alder where a carr has grown, willow at the fringes.
        // The standing water itself stays open.
        self.scatter(Layer::Wet, 4.0, region, |land, p, u, v| {
            let wet = land.wetness(p);
            let ground = smoothstep(DAMP.0, DAMP.1, wet) * (1.0 - smoothstep(0.8, 0.95, wet));
            if ground <= 0.0 || land.forest_depth(p) > 0.0 {
                return None;
            }
            let carr = land.carr(p);
            let species = weighted(&[("black_alder", 1.6 * carr), ("white_willow", 0.5)], u);
            let age = match v {
                v if v < 0.4 => "mature",
                v if v < 0.8 => "young",
                _ => "sapling",
            };
            Some((ground * (0.012 + 0.03 * carr), (species, age)))
        });
    }

    /// Lone trees in the open: old oaks left when the field was cleared,
    /// a birch or a pine that seeded itself. The trees have to have been
    /// gathered for `LONE_CLEARANCE` round `region`.
    fn lone(&mut self, region: Region) {
        let land = self.land;
        for ((cx, cz), h, p) in self.grid(Layer::Lone, 58.0, region) {
            let k = pcg3d(h);
            if unit(h[2]) > 0.55
                || land.forest_depth(p) > -30.0
                || land.wetness(p) > DAMP.1
                || self.tree_within(p, LONE_CLEARANCE)
            {
                continue;
            }
            let species = weighted(
                &[
                    ("pedunculate_oak", 0.45),
                    ("silver_birch", 0.3),
                    ("scots_pine", 0.25),
                ],
                unit(k[0]),
            );
            self.offer((species, "mature"), p, k, (Layer::Lone, cz, cx));
        }
    }

    /// Everything smaller than a tree, over `region`.
    fn undergrowth(&mut self, region: Region) {
        // Under the trees: hazel, and the saplings waiting for a gap.
        self.scatter(Layer::Understory, 3.0, region, |land, p, u, v| {
            let depth = land.forest_depth(p);
            let (wood, pine) = if depth > 0.0 {
                (1.0, land.pine_share(p))
            } else if let Some((copse, inside)) = land.copse(p) {
                let pine = if copse.kind == CopseKind::Pine {
                    1.0
                } else {
                    0.0
                };
                (smoothstep(0.0, 0.2, inside), pine)
            } else if land.belt_distance(p) < 2.5 {
                (0.7, 0.0)
            } else {
                return None;
            };
            let kind = weighted(
                &[
                    (("hazel", "mature"), 1.2 * (1.0 - pine)),
                    (("hazel", "young"), 0.8 * (1.0 - pine)),
                    (("silver_birch", "sapling"), 0.4),
                    (("scots_pine", "sapling"), 0.5 * pine),
                    (("pedunculate_oak", "sapling"), 0.3 * (1.0 - pine)),
                    (("aspen", "sapling"), 0.6 * land.aspen_share(p)),
                ],
                u,
            );
            Some((wood * (0.006 + 0.012 * (1.0 - pine)) * (0.5 + v), kind))
        });

        // The forest walking out over the old field: saplings and young
        // birch and pine, thinning with distance from the edge. And on a
        // fallow field, the odd sapling that has seeded itself.
        self.scatter(Layer::Edge, 2.6, region, |land, p, u, v| {
            if land.class(p) == Some(LandClass::Field) {
                let kind = weighted(
                    &[
                        (("silver_birch", "sapling"), 1.0),
                        (("scots_pine", "sapling"), 0.5),
                    ],
                    u,
                );
                return Some((FIELD_SAPLINGS * (0.4 + v), kind));
            }
            let depth = land.forest_depth(p);
            if !(-30.0..2.0).contains(&depth) || land.wetness(p) > DAMP.1 + 0.1 {
                return None;
            }
            let near = smoothstep(-30.0, -4.0, depth);
            let pine = land.pine_share(p);
            let kind = weighted(
                &[
                    (("silver_birch", "sapling"), 1.0),
                    (("silver_birch", "young"), 0.35 * near),
                    (("scots_pine", "sapling"), 0.9 * pine),
                    (("scots_pine", "young"), 0.25 * pine * near),
                    (("aspen", "sapling"), 0.8 * land.aspen_share(p)),
                    (("hazel", "young"), 0.3 * near),
                ],
                u,
            );
            Some((0.035 * near * near * (0.4 + v), kind))
        });

        // Reed in the wettest ground, standing in beds.
        self.scatter(Layer::Reed, 1.1, region, |land, p, _, v| {
            let wet = land.wetness(p);
            let bed = smoothstep(REED.0, REED.1, wet);
            (bed > 0.0).then_some((0.45 * bed * (0.3 + v), ("common_reed", "mature")))
        });

        // Tall dead weeds: in patches of the field, along the belts and
        // at the forest's edge, never under closed trees.
        self.scatter(Layer::Weed, 1.3, region, |land, p, _, v| {
            let depth = land.forest_depth(p);
            if depth > 4.0 || land.wetness(p) > REED.1 {
                return None;
            }
            let patch = land.weed_patch(p);
            let fringe = 1.0 - smoothstep(2.0, 7.0, land.belt_distance(p));
            let edge = smoothstep(-12.0, -2.0, depth);
            let density = 0.09 * patch + 0.07 * fringe + 0.03 * edge;
            (density > 0.0).then_some((density * (0.3 + v), ("dead_weed", "mature")))
        });
    }

    /// Whether a candidate stands: no candidate before it in the order
    /// stands in its space.
    fn stands(&self, candidate: &Candidate) -> bool {
        let p = candidate.placed.xz;
        self.near.near(p, candidate.space + SPACE_RANGE.1).all(|i| {
            let other = &self.candidates[i];
            other.order >= candidate.order
                || p.distance(other.placed.xz) >= candidate.space + other.space
        })
    }
}

/// Cells of the plan along each side of the map.
pub fn cells_per_side(land: &Land) -> i32 {
    (land.size() / CELL).ceil() as i32
}

/// The cell of the plan a place lies in (not clamped to the map).
#[cfg(test)]
pub fn cell_of(land: &Land, p: Vec2) -> IVec2 {
    ((p - land.min()) / CELL).floor().as_ivec2()
}

/// The square of the map a cell covers: its corners, world XZ.
pub fn cell_bounds(land: &Land, cell: IVec2) -> (Vec2, Vec2) {
    let min = land.min() + cell.as_vec2() * CELL;
    (min, min + CELL)
}

/// Every plant of one cell of the map, for a seed: always the same, and
/// never in the space of a plant of the cell next to it.
pub fn plan_cell(land: &Land, table: &SpeciesTable, seed: u32, cell: IVec2) -> Vec<Placed> {
    let (min, max) = cell_bounds(land, cell);
    let own = Region { min, max };
    let mut planter = Planter {
        land,
        table,
        seed,
        candidates: Vec::new(),
        near: Near::new(own.grown(TREE_MARGIN)),
    };
    planter.trees(own.grown(TREE_MARGIN));
    planter.lone(own.grown(SMALL_MARGIN));
    planter.undergrowth(own.grown(SMALL_MARGIN));
    planter
        .candidates
        .iter()
        .filter(|candidate| own.contains(candidate.placed.xz) && planter.stands(candidate))
        .map(|candidate| candidate.placed)
        .collect()
}

/// Every plant of the map, for a seed, cell by cell (row by row from the
/// north-west), planned over the machine's threads.
pub fn plan_cells(land: &Land, table: &SpeciesTable, seed: u32) -> Vec<Vec<Placed>> {
    let side = cells_per_side(land);
    let cells: Vec<IVec2> = (0..side)
        .flat_map(|z| (0..side).map(move |x| IVec2::new(x, z)))
        .collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let each = cells.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let bands: Vec<_> = cells
            .chunks(each)
            .map(|band| {
                scope.spawn(move || {
                    band.iter()
                        .map(|cell| plan_cell(land, table, seed, *cell))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        bands
            .into_iter()
            .flat_map(|band| band.join().expect("a planning thread panicked"))
            .collect()
    })
}

/// Every plant of the map, for a seed, in the order of its cells.
#[cfg(test)]
pub fn plan(land: &Land, table: &SpeciesTable, seed: u32) -> Vec<Placed> {
    plan_cells(land, table, seed)
        .into_iter()
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        map::tests::slice01,
        terrain::{
            Heightmap,
            ground::{GROUND_SEED, GroundMap, tests::slice01_ground},
        },
        vegetation::species,
    };

    fn planned(seed: u32) -> (GroundMap, Vec<Placed>) {
        let heightmap = Heightmap::test512();
        let ground = GroundMap::generate(&heightmap, GROUND_SEED, None);
        let table = species::load();
        let plants = plan(&Land::new(&heightmap, &ground, None, seed), &table, seed);
        (ground, plants)
    }

    /// The first slice's land and every plant on it, planned once.
    fn slice01_planned() -> &'static (Land, Vec<Placed>) {
        static PLAN: std::sync::OnceLock<(Land, Vec<Placed>)> = std::sync::OnceLock::new();
        PLAN.get_or_init(|| {
            let (map, heightmap) = slice01();
            let seed = super::super::seed_of(Some(map));
            let land = Land::new(heightmap, slice01_ground(), Some(map), seed);
            let start = std::time::Instant::now();
            let plants = plan(&land, &species::load(), seed);
            println!(
                "slice01: {} plants in {} cells planned in {:?}",
                plants.len(),
                cells_per_side(&land).pow(2),
                start.elapsed()
            );
            (land, plants)
        })
    }

    fn count(plants: &[Placed], f: impl Fn(&Placed) -> bool) -> usize {
        plants.iter().filter(|p| f(p)).count()
    }

    #[test]
    fn same_seed_same_plants() {
        let (_, a) = planned(VEGETATION_SEED);
        let (_, b) = planned(VEGETATION_SEED);
        assert_eq!(a, b);
        let (_, c) = planned(VEGETATION_SEED + 1);
        assert_ne!(a, c);
    }

    #[test]
    fn counts_are_a_landscape() {
        let (_, plants) = planned(VEGETATION_SEED);
        let trees = count(&plants, Placed::is_tree);
        let by = |name: &str| count(&plants, |p| p.species == name);
        println!(
            "{} plants, {trees} trees: pine {}, birch {}, oak {}, aspen {}, alder {}, willow {}, \
             hazel {}, reed {}, weed {}",
            plants.len(),
            by("scots_pine"),
            by("silver_birch"),
            by("pedunculate_oak"),
            by("aspen"),
            by("black_alder"),
            by("white_willow"),
            by("hazel"),
            by("common_reed"),
            by("dead_weed"),
        );
        assert!((1200..4500).contains(&trees), "{trees} trees");
        assert!(plants.len() < 16_000, "{} plants", plants.len());
        for name in [
            "scots_pine",
            "silver_birch",
            "pedunculate_oak",
            "aspen",
            "black_alder",
            "white_willow",
            "hazel",
            "common_reed",
            "dead_weed",
        ] {
            assert!(by(name) >= 12, "{name}: {}", by(name));
        }
    }

    #[test]
    fn trunks_keep_apart_and_off_the_paths() {
        let (ground, plants) = planned(VEGETATION_SEED);
        let trees: Vec<&Placed> = plants.iter().filter(|p| p.is_tree()).collect();
        for (i, a) in trees.iter().enumerate() {
            for b in &trees[i + 1..] {
                let d = a.xz.distance(b.xz);
                assert!(d > 0.8, "{} and {} are {d} m apart", a.species, b.species);
            }
            assert!(a.xz.length() >= SPAWN_CLEARING);
            assert!(ground.cell_at(a.xz.x, a.xz.y).trampled <= PATH);
            assert!(a.xz.abs().max_element() < 253.0);
        }
    }

    #[test]
    fn alder_and_reed_stand_on_wet_ground() {
        let (ground, plants) = planned(VEGETATION_SEED);
        let wet = |name: &str| {
            let of: Vec<f32> = plants
                .iter()
                .filter(|p| p.species == name)
                .map(|p| ground.cell_at(p.xz.x, p.xz.y).wetness)
                .collect();
            of.iter().sum::<f32>() / of.len() as f32
        };
        assert!(wet("black_alder") > 0.3, "alder {}", wet("black_alder"));
        assert!(wet("common_reed") > 0.38, "reed {}", wet("common_reed"));
        assert!(wet("scots_pine") < 0.2, "pine {}", wet("scots_pine"));
    }

    #[test]
    fn the_forest_closes_the_north_and_the_fields_are_open() {
        let (_, plants) = planned(VEGETATION_SEED);
        let in_box = |min: Vec2, max: Vec2| {
            count(&plants, |p| {
                p.is_tree() && p.xz.cmpge(min).all() && p.xz.cmple(max).all()
            })
        };
        // A hectare of forest holds hundreds of trees; a hectare of field
        // south-east of the spawn point a handful.
        let forest = in_box(Vec2::new(-100.0, -250.0), Vec2::new(0.0, -200.0)) * 2;
        assert!((150..500).contains(&forest), "{forest} trees per hectare");
        let field = in_box(Vec2::new(20.0, -60.0), Vec2::new(120.0, 40.0));
        assert!(field < 60, "{field} trees in the field");
    }

    /// Handoff M1's rules for what grows where on the first slice.
    /// Handoff M2: no tree's trunk stands within its road's clearance of
    /// the shoulder, and nothing at all stands on a road.
    #[test]
    fn slice01_trees_stand_clear_of_the_roads() {
        let (_, plants) = slice01_planned();
        let (map, _) = slice01();
        let mut trees = 0;
        for plant in plants {
            let what = format!("{} {} at {}", plant.species, plant.age, plant.xz);
            let on = map.roads.clearance(plant.xz, |_| 0.0);
            assert!(on > 0.0, "{what} stands on a road ({on} m)");
            if plant.is_tree() {
                trees += 1;
                let clear = map
                    .roads
                    .clearance(plant.xz, |road| road.class.tree_clearance());
                assert!(clear > 0.0, "{what} is {clear} m inside a road's clearance");
            }
        }
        assert!(trees > 1000, "{trees} trees");
    }

    #[test]
    fn slice01_plants_keep_to_their_land() {
        let (land, plants) = slice01_planned();
        let (map, heightmap) = slice01();
        let by = |name: &str| count(plants, |p| p.species == name);
        println!(
            "slice01: {} plants, {} trees: pine {}, birch {}, oak {}, aspen {}, alder {}, \
             willow {}, hazel {}, reed {}, weed {}; {} copses",
            plants.len(),
            count(plants, Placed::is_tree),
            by("scots_pine"),
            by("silver_birch"),
            by("pedunculate_oak"),
            by("aspen"),
            by("black_alder"),
            by("white_willow"),
            by("hazel"),
            by("common_reed"),
            by("dead_weed"),
            land.copses.len(),
        );
        let (mut in_water, mut on_banks, mut bank_kinds, mut on_fields) = (0, 0, 0, 0);
        for plant in plants {
            let at = plant.xz;
            let what = format!("{} {} at {at}", plant.species, plant.age);
            assert!(!map.town.contains(at), "{what} is in the town");
            assert!(!map.village.contains(at), "{what} is in the village");
            match map.land_use.class_at(at) {
                LandClass::River | LandClass::Brook => {
                    in_water += 1;
                    assert_eq!(plant.species, "common_reed", "{what} is in the water");
                    let depth = -heightmap.height_at(at.x, at.y);
                    assert!(depth < 0.4, "{what} stands in {depth} m of water");
                    // Handoff M3: along a bank of reed ground only, so
                    // not below the town, nor where the ford comes down.
                    let banked = (0..16).any(|i| {
                        let d = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 16.0);
                        map.land_use.class_at(at + d * 3.5) == LandClass::Riparian
                    });
                    assert!(banked, "{what} stands off a bank that is not reed ground");
                    let ford = &map.roads.named("ford_crossing").unwrap().points;
                    let from_ford = ford
                        .windows(2)
                        .map(|pair| {
                            let (a, b) = (pair[0].at.xz(), pair[1].at.xz());
                            let t =
                                ((at - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                            at.distance(a + (b - a) * t)
                        })
                        .fold(f32::MAX, f32::min);
                    assert!(from_ford > 1.5, "{what} stands in the ford");
                }
                class @ (LandClass::Yard
                | LandClass::Sandbar
                | LandClass::Town
                | LandClass::Village) => panic!("{what} is on {class:?}"),
                LandClass::Field => {
                    on_fields += 1;
                    assert!(
                        plant.species == "dead_weed"
                            || plant.age == "sapling"
                            || land.belt_distance(at) < 3.0,
                        "{what} is on a field"
                    );
                }
                LandClass::Riparian => {
                    on_banks += 1;
                    let kinds = ["black_alder", "white_willow", "common_reed"];
                    bank_kinds += usize::from(kinds.contains(&plant.species));
                }
                _ => {}
            }
        }
        println!(
            "{in_water} reeds in the shallows, {on_banks} plants on the banks \
             ({bank_kinds} alder, willow or reed), {on_fields} on the fields"
        );
        assert!(in_water > 50, "{in_water} reeds in the shallows");
        assert!(
            bank_kinds * 10 > on_banks * 8,
            "the banks grow other things"
        );
        assert!(on_fields > 500, "the fields are bare");
        // A wood and a town: hundreds of trees a hectare in the pine
        // forest, none on the market square.
        let trees = count(plants, |p| {
            p.is_tree() && map.land_use.class_at(p.xz) == LandClass::PineForest
        });
        let hectares = map
            .land_use
            .classes()
            .iter()
            .filter(|class| **class == LandClass::PineForest)
            .count() as f32
            / 10_000.0;
        let density = trees as f32 / hectares;
        assert!(
            (150.0..500.0).contains(&density),
            "{density} trees a hectare"
        );
        // Pine forest is mostly pine, mixed forest mostly not.
        let pine_in = |class: LandClass| {
            let of = |f: &dyn Fn(&Placed) -> bool| {
                count(plants, |p| {
                    p.is_tree() && map.land_use.class_at(p.xz) == class && f(p)
                }) as f32
            };
            of(&|p| p.species == "scots_pine") / of(&|_| true)
        };
        let (pine, mixed) = (
            pine_in(LandClass::PineForest),
            pine_in(LandClass::MixedForest),
        );
        println!("pine among the trees: {pine:.2} in pine forest, {mixed:.2} in mixed");
        assert!(pine > 0.5 && mixed < 0.4, "{pine} {mixed}");
    }

    /// A cell planned alone comes out the same every time, and as it does
    /// in the plan of the whole map; and no two plants of the map stand in
    /// each other's space, across the seams of the cells as within them.
    #[test]
    fn cells_plan_alone_and_agree_at_their_seams() {
        let (land, plants) = slice01_planned();
        let table = species::load();
        let seed = super::super::seed_of(Some(&slice01().0));
        for cell in [(0, 0), (20, 7), (3, 3), (31, 31), (5, 21), (17, 12)] {
            let cell = IVec2::from(cell);
            let alone = plan_cell(land, &table, seed, cell);
            assert_eq!(alone, plan_cell(land, &table, seed, cell));
            let in_whole: Vec<Placed> = plants
                .iter()
                .filter(|p| cell_of(land, p.xz) == cell)
                .copied()
                .collect();
            assert_eq!(alone, in_whole, "cell {cell}");
        }

        let mut grid = std::collections::HashMap::<(i32, i32), Vec<usize>>::new();
        let key = |p: Vec2| {
            (
                (p.x / SPACE_CELL).floor() as i32,
                (p.y / SPACE_CELL).floor() as i32,
            )
        };
        for (i, plant) in plants.iter().enumerate() {
            grid.entry(key(plant.xz)).or_default().push(i);
        }
        let mut across = 0;
        for (i, plant) in plants.iter().enumerate() {
            let (kx, kz) = key(plant.xz);
            for near in (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (kx + dx, kz + dz))) {
                for &j in grid.get(&near).into_iter().flatten() {
                    if j <= i {
                        continue;
                    }
                    let other = &plants[j];
                    let apart = plant.xz.distance(other.xz);
                    assert!(
                        apart >= space_of(plant) + space_of(other),
                        "{} at {} and {} at {} are {apart} m apart",
                        plant.species,
                        plant.xz,
                        other.species,
                        other.xz
                    );
                    let seam = cell_of(land, plant.xz) != cell_of(land, other.xz);
                    across += usize::from(seam && apart < 2.0 * SPACE_RANGE.1);
                }
            }
        }
        assert!(
            across > 1000,
            "only {across} pairs of plants face each other across a seam"
        );
    }
}
