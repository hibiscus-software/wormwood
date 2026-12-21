/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where every plant stands: the same list for the same seed.
//!
//! Each kind of stand is scattered in turn, big plants first, over a
//! jittered grid: a cell holds at most one candidate, placed and judged by
//! hashes of the cell, the layer and the seed, and kept with a chance that
//! follows the stand's density there. A plant is dropped if it would stand
//! in another's space, on a path, at the spawn point or off the map.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::land::{BELTS, CopseKind, Land};
use crate::world::{
    grass::generation::hash::{pcg3d, unit},
    vegetation::species::SpeciesTable,
};

/// Seed of the vegetation: change it and every plant moves.
pub const VEGETATION_SEED: u32 = 0x0b1e_55ed;

/// Trees keep this far from the spawn point, smaller plants a third of it.
const SPAWN_CLEARING: f32 = 15.0;
/// Nothing but weeds grows where the ground is worn more than this.
const PATH: f32 = 0.4;
/// Cell of the grid that keeps plants out of each other's space, metres.
const SPACE_CELL: f32 = 6.0;
/// A plant's space, as a share of its crown's radius, and its bounds.
const SPACE_SHARE: f32 = 0.42;
const SPACE_RANGE: (f32, f32) = (0.2, 2.8);
/// Wetness of the ground map over which the ground turns from dry to
/// damp enough for alder and willow, and to wet enough for reed. The map's
/// hollows rarely pass 0.5; open ground sits near 0.1.
const DAMP: (f32, f32) = (0.26, 0.36);
const REED: (f32, f32) = (0.36, 0.48);
/// A lone tree has no other tree within this distance, metres.
const LONE_CLEARANCE: f32 = 24.0;

/// The scatter layers: each has its own hashes.
#[derive(Clone, Copy)]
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

/// Keeps plants out of each other's space.
struct Spacing {
    half: f32,
    side: usize,
    cells: Vec<Vec<(Vec2, f32, bool)>>,
}

impl Spacing {
    fn new(half: f32) -> Self {
        let side = (2.0 * half / SPACE_CELL).ceil() as usize + 1;
        Self {
            half,
            side,
            cells: vec![Vec::new(); side * side],
        }
    }

    fn cell(&self, p: Vec2) -> (usize, usize) {
        let at = |v: f32| (((v + self.half) / SPACE_CELL).max(0.0) as usize).min(self.side - 1);
        (at(p.x), at(p.y))
    }

    /// The plants within `reach` metres of a point.
    fn near(&self, p: Vec2, reach: f32) -> impl Iterator<Item = &(Vec2, f32, bool)> {
        let (c0, r0) = self.cell(p - reach);
        let (c1, r1) = self.cell(p + reach);
        (r0..=r1)
            .flat_map(move |r| (c0..=c1).map(move |c| r * self.side + c))
            .flat_map(|i| self.cells[i].iter())
    }

    fn free(&self, p: Vec2, space: f32) -> bool {
        self.near(p, space + SPACE_RANGE.1)
            .all(|(q, other, _)| p.distance(*q) >= space + other)
    }

    fn tree_within(&self, p: Vec2, reach: f32) -> bool {
        self.near(p, reach)
            .any(|(q, _, tree)| *tree && p.distance(*q) < reach)
    }

    fn add(&mut self, p: Vec2, space: f32, tree: bool) {
        let (c, r) = self.cell(p);
        self.cells[r * self.side + c].push((p, space, tree));
    }
}

struct Planter<'a> {
    land: &'a Land<'a>,
    table: &'a SpeciesTable,
    seed: u32,
    spacing: Spacing,
    plants: Vec<Placed>,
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
    /// Stands a plant at `p` if the place is free. `words` are its hashes.
    fn place(&mut self, (species, age): Kind, p: Vec2, words: [u32; 3]) -> bool {
        let Some(kind) = self.table.get(species) else {
            return false;
        };
        let (Some(height), Some(crown), Some(trunk)) = (
            kind.height(age),
            kind.crown_radius(age),
            kind.trunk_radius(age),
        ) else {
            return false;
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
        let space = (placed.crown * SPACE_SHARE).clamp(SPACE_RANGE.0, SPACE_RANGE.1);
        if !self.land.inside(p)
            || p.length() < clearing
            || (!weed && self.land.trampled(p) > PATH)
            || (weed && self.land.trampled(p) > 0.8)
            || !self.spacing.free(p, space)
        {
            return false;
        }
        self.spacing.add(p, space, tree);
        self.plants.push(placed);
        true
    }

    /// Scatters one layer: a candidate per `cell`-metre cell, kept with
    /// the chance `rule` gives for its place (plants per square metre and
    /// what to plant, from two unit random numbers).
    fn scatter(
        &mut self,
        layer: Layer,
        cell: f32,
        rule: impl Fn(&Land, Vec2, f32, f32) -> Option<(f32, Kind)>,
    ) {
        let land = self.land;
        let cells = (2.0 * land.half() / cell).ceil() as u32;
        let salt = self.seed ^ (layer as u32).wrapping_mul(0x9e37_79b9);
        for cz in 0..cells {
            for cx in 0..cells {
                let h = pcg3d([cx, cz, salt]);
                let p =
                    Vec2::new(cx as f32 + unit(h[0]), cz as f32 + unit(h[1])) * cell - land.half();
                let k = pcg3d(h);
                let Some((density, kind)) = rule(land, p, unit(k[0]), unit(k[1])) else {
                    continue;
                };
                if unit(h[2]) < density * cell * cell {
                    self.place(kind, p, k);
                }
            }
        }
    }

    /// The shelterbelts: two rows of trees 3.6 m apart, planted in blocks
    /// of one species, with the gaps forty years leave.
    fn belts(&mut self) {
        const ROWS: f32 = 3.6;
        const STEP: f32 = 3.4;
        const BLOCK: f32 = 42.0;
        for (index, belt) in BELTS.iter().enumerate() {
            let (along, across) = belt.axes();
            let salt = self.seed ^ (Layer::Belt as u32).wrapping_mul(0x9e37_79b9);
            let steps = (belt.length() / STEP) as u32;
            for step in 0..steps {
                for row in 0..2u32 {
                    let h = pcg3d([step, row + 2 * index as u32, salt]);
                    let k = pcg3d(h);
                    // A gap: a tree that died and was not replaced.
                    if unit(h[2]) < 0.16 {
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
                    let p = belt.from
                        + along
                            * ((step as f32 + 0.5 * row as f32 + 0.3 * (unit(h[0]) - 0.5)) * STEP)
                        + across * ((row as f32 - 0.5) * ROWS + 0.7 * (unit(h[1]) - 0.5));
                    if self.land.forest_depth(p) > -6.0 || self.land.wetness(p) > DAMP.1 + 0.15 {
                        continue;
                    }
                    self.place((species, age), p, k);
                }
            }
        }
    }

    fn all(&mut self) {
        self.belts();

        // The forest's canopy trees.
        self.scatter(Layer::Forest, 4.2, |land, p, u, v| {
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
        self.scatter(Layer::Copse, 4.0, |land, p, u, v| {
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
        self.scatter(Layer::Wet, 4.0, |land, p, u, v| {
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

        // Lone trees in the open: old oaks left when the field was
        // cleared, a birch or a pine that seeded itself.
        let land = self.land;
        let salt = self.seed ^ (Layer::Lone as u32).wrapping_mul(0x9e37_79b9);
        let cell = 58.0;
        let cells = (2.0 * land.half() / cell).ceil() as u32;
        for cz in 0..cells {
            for cx in 0..cells {
                let h = pcg3d([cx, cz, salt]);
                let k = pcg3d(h);
                let p =
                    Vec2::new(cx as f32 + unit(h[0]), cz as f32 + unit(h[1])) * cell - land.half();
                if unit(h[2]) > 0.55
                    || land.forest_depth(p) > -30.0
                    || land.wetness(p) > DAMP.1
                    || self.spacing.tree_within(p, LONE_CLEARANCE)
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
                self.place((species, "mature"), p, k);
            }
        }

        // Under the trees: hazel, and the saplings waiting for a gap.
        self.scatter(Layer::Understory, 3.0, |land, p, u, v| {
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
        // birch and pine, thinning with distance from the edge.
        self.scatter(Layer::Edge, 2.6, |land, p, u, v| {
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
        self.scatter(Layer::Reed, 1.1, |land, p, _, v| {
            let wet = land.wetness(p);
            let bed = smoothstep(REED.0, REED.1, wet);
            (bed > 0.0).then_some((0.45 * bed * (0.3 + v), ("common_reed", "mature")))
        });

        // Tall dead weeds: in patches of the field, along the belts and
        // at the forest's edge, never under closed trees.
        self.scatter(Layer::Weed, 1.3, |land, p, _, v| {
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
}

/// Every plant of the world, for a seed.
pub fn plan(land: &Land, table: &SpeciesTable, seed: u32) -> Vec<Placed> {
    let mut planter = Planter {
        land,
        table,
        seed,
        spacing: Spacing::new(land.half()),
        plants: Vec::new(),
    };
    planter.all();
    planter.plants
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        terrain::{
            CELLS, Heightmap, HillParams, SAMPLE_SPACING,
            ground::{GROUND_SEED, GroundMap},
        },
        vegetation::species,
    };

    fn planned(seed: u32) -> (GroundMap, Vec<Placed>) {
        let heightmap = Heightmap::generate(CELLS, SAMPLE_SPACING, HillParams::default());
        let ground = GroundMap::generate(&heightmap, GROUND_SEED);
        let table = species::load();
        let plants = plan(&Land::new(&ground, seed), &table, seed);
        (ground, plants)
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
}
