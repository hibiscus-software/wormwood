/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The water's surface as meshes, cut into the terrain's 64 m cells so
//! that they cull with it.
//!
//! - The Tysna is a flat sheet at its level over everything within
//!   [`RIVER_MARGIN`] of the water's edge, so it always runs under the bank.
//!   It lies on a grid in world space, a square of the grid wherever a
//!   corner is inside that band. Each cell has two meshes: a fine one for
//!   near the camera, whose vertices the shader moves, and a coarse one.
//! - Beyond the map's edge the sheet runs on over the apron, which carries
//!   the river's bed straight outward.
//! - The brook is a ribbon along its centre line at the height the data
//!   gives every point, level across, [`BROOK_MARGIN`] wider than the water
//!   on either side. Where it has come down to the river's level it lies
//!   a centimetre under the river's sheet, which hides it.
//!
//! Every vertex carries what the shader needs of the water under it
//! ([`ATTRIBUTE_WATER`]): the surface velocity, how broken the water is
//! (shallow and fast: riffles), and the depth.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, MeshVertexAttribute, PrimitiveTopology},
    prelude::*,
};

use super::data::{BROOK_MARGIN, Brook, RIVER_MARGIN, River, Water};
use crate::world::terrain::{CHUNK_CELLS, Heightmap};

/// The water under a vertex, in the mesh's colour attribute: R and G the
/// surface velocity along world X and Z, m/s; B how broken the water is, 0
/// (smooth) to 1 (riffles); A its depth, metres.
pub const ATTRIBUTE_WATER: MeshVertexAttribute = Mesh::ATTRIBUTE_COLOR;

/// The brook's ribbon lies this far under the river's sheet where the two
/// overlap, metres.
const UNDERLAP: f32 = 0.01;
/// Gravity, m/s².
const GRAVITY: f32 = 9.81;
/// Water runs smooth below the first Froude number (speed over the speed
/// of a wave in water that deep) and is all riffles from the second.
const RIFFLE_FROUDE: (f32, f32) = (0.3, 0.6);
/// Water shallower than this counts as this deep for the riffles, metres:
/// the last hand's breadth at the edge is not white water.
const RIFFLE_MIN_DEPTH: f32 = 0.08;

/// Something that stands in the river and breaks the water behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    pub at: Vec2,
    /// From its middle to its downstream end, metres.
    pub reach: f32,
    /// Half its width across the flow, metres.
    pub half_width: f32,
}

/// What breaks the river's water besides its own speed over its bed.
#[derive(Clone, Debug, Default)]
pub struct Breaks {
    pub obstacles: Vec<Obstacle>,
    /// Where the brook runs in.
    pub mouth: Option<Vec2>,
}

/// The water is broken this far downstream of an obstacle, metres.
const WAKE_LENGTH: f32 = 14.0;
/// And within this distance of the brook's mouth, fading from the first.
const MOUTH_REACH: (f32, f32) = (2.0, 7.0);

impl Breaks {
    /// How broken the water at `p` is from what stands in it, 0 to 1,
    /// where it runs along `flow`.
    fn at(&self, p: Vec2, flow: Vec2) -> f32 {
        let along = flow.normalize_or_zero();
        let mut broken: f32 = 0.0;
        for obstacle in &self.obstacles {
            let from_end = p - (obstacle.at + along * obstacle.reach);
            let (down, across) = (from_end.dot(along), from_end.perp_dot(along).abs());
            // A wake that widens and dies out downstream.
            let wake = smoothstep(-0.5, 0.5, down)
                * (1.0 - smoothstep(0.3 * WAKE_LENGTH, WAKE_LENGTH, down))
                * (1.0
                    - smoothstep(
                        obstacle.half_width,
                        obstacle.half_width + 0.8 + 0.1 * down.max(0.0),
                        across,
                    ));
            broken = broken.max(0.85 * wake);
        }
        if let Some(mouth) = self.mouth {
            broken = broken
                .max(0.7 * (1.0 - smoothstep(MOUTH_REACH.0, MOUTH_REACH.1, p.distance(mouth))));
        }
        broken
    }
}

/// Triangles of a piece of the surface, in world space, facing up.
#[derive(Clone, Debug, Default)]
pub struct SurfaceGeometry {
    pub positions: Vec<[f32; 3]>,
    pub water: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl SurfaceGeometry {
    fn vertex(&mut self, position: Vec3, water: [f32; 4]) -> u32 {
        self.positions.push(position.to_array());
        self.water.push(water);
        (self.positions.len() - 1) as u32
    }

    /// Two triangles on four corners given row by row (-X -Z, +X -Z,
    /// -X +Z, +X +Z), wound to face up.
    fn quad(&mut self, [a, b, c, d]: [u32; 4]) {
        self.indices.extend([a, c, b, b, c, d]);
    }

    /// A triangle, wound whichever way faces up.
    fn triangle_up(&mut self, triangle: [u32; 3]) {
        let [a, b, c] = triangle.map(|v| Vec3::from(self.positions[v as usize]));
        if (b - a).cross(c - a).y >= 0.0 {
            self.indices.extend(triangle);
        } else {
            self.indices.extend([triangle[0], triangle[2], triangle[1]]);
        }
    }

    pub fn into_mesh(self) -> Mesh {
        let normals = vec![[0.0, 1.0, 0.0]; self.positions.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(ATTRIBUTE_WATER, self.water)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How broken water of this speed and depth is, 0 to 1.
pub fn riffle(speed: f32, depth: f32) -> f32 {
    let froude = speed / (GRAVITY * depth.max(RIFFLE_MIN_DEPTH)).sqrt();
    smoothstep(RIFFLE_FROUDE.0, RIFFLE_FROUDE.1, froude)
}

/// What a vertex of the river's sheet carries.
fn river_vertex(river: &River, heightmap: &Heightmap, breaks: &Breaks, p: Vec2) -> [f32; 4] {
    let flow = river.flow_at(p);
    let depth = (river.level - heightmap.height_at(p.x, p.y)).max(0.0);
    let broken = riffle(flow.length(), depth).max(breaks.at(p, flow));
    [flow.x, flow.y, broken, depth]
}

/// Where the brook runs into the river: the first point of its line that
/// has come down to the river's level.
pub fn brook_mouth(brook: &Brook, river_level: f32) -> Option<Vec2> {
    let i = brook
        .surface
        .iter()
        .position(|surface| *surface <= river_level + UNDERLAP)?;
    Some(brook.line.points()[i])
}

/// Whether a point is under the river's sheet: within the margin of the
/// water's edge.
fn in_band(river: &River, p: Vec2, slack: f32) -> bool {
    river
        .line
        .nearest(p)
        .is_some_and(|near| near.distance <= river.half_at(near) + RIVER_MARGIN + slack)
}

/// The river's sheet inside the map, by the terrain's cell, on a grid of
/// `step` metres (a divisor of the cell's edge).
pub fn river_cells(
    river: &River,
    heightmap: &Heightmap,
    breaks: &Breaks,
    step: f32,
) -> HashMap<IVec2, SurfaceGeometry> {
    let cell = CHUNK_CELLS as f32 * heightmap.spacing();
    let cells = (heightmap.size() / cell).round() as i32;
    let across = (cell / step).round() as usize;
    let origin = heightmap.origin();
    let mut out = HashMap::new();
    for cz in 0..cells {
        for cx in 0..cells {
            let corner = origin + Vec2::new(cx as f32, cz as f32) * cell;
            // A lattice over the cell, close enough that no part of the
            // band inside it is further than 12 m from a point of it.
            let touched = (0..=4).any(|j| {
                (0..=4).any(|i| {
                    let p = corner + Vec2::new(i as f32, j as f32) * (cell / 4.0);
                    in_band(river, p, 12.0)
                })
            });
            if !touched {
                continue;
            }
            let side = across + 1;
            let inside: Vec<bool> = (0..side * side)
                .map(|i| {
                    let p = corner + Vec2::new((i % side) as f32, (i / side) as f32) * step;
                    in_band(river, p, 0.0)
                })
                .collect();
            let mut geometry = SurfaceGeometry::default();
            let mut index = vec![u32::MAX; side * side];
            for row in 0..across {
                for col in 0..across {
                    let corners = [
                        row * side + col,
                        row * side + col + 1,
                        (row + 1) * side + col,
                        (row + 1) * side + col + 1,
                    ];
                    if !corners.iter().any(|i| inside[*i]) {
                        continue;
                    }
                    let quad = corners.map(|i| {
                        if index[i] == u32::MAX {
                            let p = corner + Vec2::new((i % side) as f32, (i / side) as f32) * step;
                            index[i] = geometry.vertex(
                                Vec3::new(p.x, river.level, p.y),
                                river_vertex(river, heightmap, breaks, p),
                            );
                        }
                        index[i]
                    });
                    geometry.quad(quad);
                }
            }
            if !geometry.indices.is_empty() {
                out.insert(IVec2::new(cx, cz), geometry);
            }
        }
    }
    out
}

/// The river's sheet beyond the map's edges: wherever the river's bed
/// meets an edge, a strip from there outward for `reach` metres, as wide
/// as the water at the edge and the margin. The apron carries the bed out
/// the same way.
pub fn river_beyond(
    water: &Water,
    river: &River,
    heightmap: &Heightmap,
    reach: f32,
) -> SurfaceGeometry {
    let last = heightmap.side() - 1;
    let spacing = heightmap.spacing();
    let mut geometry = SurfaceGeometry::default();
    // Each edge: its samples in order, the way along it and the way out.
    type Edge<'a> = (&'a dyn Fn(usize) -> (usize, usize), Vec2, Vec2);
    let edges: [Edge; 4] = [
        (&|i| (i, 0), Vec2::X, Vec2::NEG_Y),
        (&|i| (last, i), Vec2::Y, Vec2::X),
        (&|i| (i, last), Vec2::X, Vec2::Y),
        (&|i| (0, i), Vec2::Y, Vec2::NEG_X),
    ];
    for (sample, along, out) in edges {
        let at = |i: usize| {
            let (col, row) = sample(i);
            heightmap.sample_position(col, row).xz()
        };
        let wet = |i: usize| {
            water
                .at(at(i))
                .is_some_and(|at| at.body == super::data::WaterBody::River)
        };
        let mut i = 0;
        while i <= last {
            if !wet(i) {
                i += 1;
                continue;
            }
            let start = i;
            while i < last && wet(i + 1) {
                i += 1;
            }
            let margin = RIVER_MARGIN + spacing;
            let (a, b) = (at(start) - along * margin, at(i) + along * margin);
            let mut corner = |p: Vec2, edge: Vec2| {
                geometry.vertex(
                    Vec3::new(p.x, river.level, p.y),
                    river_vertex(river, heightmap, &Breaks::default(), edge),
                )
            };
            let quad = [
                corner(a, a),
                corner(b, b),
                corner(a + out * reach, a),
                corner(b + out * reach, b),
            ];
            for triangle in [[quad[0], quad[2], quad[1]], [quad[1], quad[2], quad[3]]] {
                geometry.triangle_up(triangle);
            }
            i += 1;
        }
    }
    geometry
}

/// The brook's ribbon, by the terrain's cell its pieces lie in.
pub fn brook_cells(
    brook: &Brook,
    river_level: f32,
    heightmap: &Heightmap,
) -> HashMap<IVec2, SurfaceGeometry> {
    let cell = CHUNK_CELLS as f32 * heightmap.spacing();
    let points = brook.line.points();
    let last = points.len() - 1;
    // A row of three vertices across the brook at every point of its line.
    let row = |i: usize| -> [(Vec3, [f32; 4]); 3] {
        let along = (points[(i + 1).min(last)] - points[i.saturating_sub(1)]).normalize_or_zero();
        let flow = along * brook.speed[i];
        let reach = brook.half[i] + BROOK_MARGIN;
        let surface = brook.surface[i];
        // Under the river's sheet where it has come down to the river.
        let y = if surface <= river_level + UNDERLAP {
            surface - UNDERLAP
        } else {
            surface
        };
        [-1.0, 0.0, 1.0].map(|side| {
            let p = points[i] + along.perp() * (side * reach);
            let depth = (surface - heightmap.height_at(p.x, p.y)).max(0.0);
            (
                Vec3::new(p.x, y, p.y),
                [flow.x, flow.y, riffle(brook.speed[i], depth), depth],
            )
        })
    };
    let mut out: HashMap<IVec2, SurfaceGeometry> = HashMap::new();
    for i in 0..last {
        let middle = 0.5 * (points[i] + points[i + 1]);
        let key = ((middle - heightmap.origin()) / cell).floor().as_ivec2();
        let geometry = out.entry(key).or_default();
        let (near, far) = (row(i), row(i + 1));
        let mut add = |(position, water): (Vec3, [f32; 4])| geometry.vertex(position, water);
        let near = near.map(&mut add);
        let far = far.map(&mut add);
        for j in 0..2 {
            // The line may run any way: each triangle is wound to face up.
            geometry.triangle_up([near[j], near[j + 1], far[j]]);
            geometry.triangle_up([near[j + 1], far[j + 1], far[j]]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        map::tests::{place, slice01},
        water::data::{WaterBody, tests::slice01_water},
    };

    fn faces_up(geometry: &SurfaceGeometry) -> bool {
        geometry.indices.chunks_exact(3).all(|triangle| {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(geometry.positions[triangle[i] as usize]));
            (b - a).cross(c - a).y > 0.0
        })
    }

    /// The sheet is flat at the river's level, faces up, stays in its
    /// cells and lies over all the river's water: a metre grid over the
    /// map finds no river water without a square of the sheet over it.
    #[test]
    fn the_sheet_covers_the_river() {
        let (_, heightmap) = slice01();
        let water = slice01_water();
        let river = water.river().unwrap();
        for step in [1.0, 8.0] {
            let cells = river_cells(river, heightmap, &Breaks::default(), step);
            assert!(
                cells.len() > 60 && cells.len() < 200,
                "{} cells",
                cells.len()
            );
            let cell = CHUNK_CELLS as f32;
            let mut covered = std::collections::HashSet::new();
            for (at, geometry) in &cells {
                assert!(faces_up(geometry));
                for (p, w) in geometry.positions.iter().zip(&geometry.water) {
                    assert_eq!(p[1], river.level);
                    let local = (Vec2::new(p[0], p[2]) - heightmap.origin()) / cell - at.as_vec2();
                    assert!(local.min_element() >= 0.0 && local.max_element() <= 1.0);
                    assert!(w[2] >= 0.0 && w[2] <= 1.0 && w[3] >= 0.0 && w[3] < 8.0);
                }
                for triangle in geometry.indices.chunks_exact(6) {
                    let low = triangle
                        .iter()
                        .map(|i| Vec3::from(geometry.positions[*i as usize]).xz())
                        .fold(Vec2::splat(f32::MAX), Vec2::min);
                    covered.insert(((low - heightmap.origin()) / step).round().as_ivec2());
                }
            }
            let mut wet = 0;
            for z in (0..2048).step_by(3) {
                for x in (0..2048).step_by(3) {
                    let p = heightmap.origin() + Vec2::new(x as f32 + 0.5, z as f32 + 0.5);
                    if water.at(p).is_some_and(|at| at.body == WaterBody::River) {
                        wet += 1;
                        let square = ((p - heightmap.origin()) / step).floor().as_ivec2();
                        assert!(covered.contains(&square), "no sheet over the water at {p}");
                    }
                }
            }
            assert!(wet > 15_000, "{wet} wet samples");
        }
    }

    /// Riffles at the ford and nowhere in the deep reaches.
    #[test]
    fn the_ford_is_broken_water_and_the_pools_are_smooth() {
        let (_, heightmap) = slice01();
        let river = slice01_water().river().unwrap();
        let none = Breaks::default();
        let at = |x: f32, z: f32| river_vertex(river, heightmap, &none, place(x, z));
        assert!(at(-303.0, -484.0)[2] > 0.8, "{:?}", at(-303.0, -484.0));
        assert!(at(-0.6, -526.0)[2] < 0.05);
        assert!(at(299.2, -530.0)[2] < 0.05);
        // The flow is the data's.
        assert!(at(-303.0, -484.0)[0] > 1.0);

        // Behind a pier and at the brook's mouth the water breaks too.
        let (map, _) = slice01();
        let water = slice01_water();
        let breaks = Breaks {
            obstacles: crate::world::crossings::bridge_piers(map)
                .into_iter()
                .map(|(at, reach, half_width)| Obstacle {
                    at,
                    reach,
                    half_width,
                })
                .collect(),
            mouth: brook_mouth(water.brook().unwrap(), river.level),
        };
        assert_eq!(breaks.obstacles.len(), 4);
        let pier = breaks.obstacles[1];
        let broken = |p: Vec2| river_vertex(river, heightmap, &breaks, p)[2];
        // 3 m downstream (east) of its end, on its line; then beside it,
        // upstream of it and far downstream.
        let end = pier.at + Vec2::X * pier.reach;
        assert!(broken(end + Vec2::X * 3.0) > 0.7);
        assert!(broken(end + Vec2::new(3.0, 5.0)) < 0.05);
        assert!(broken(pier.at - Vec2::X * (pier.reach + 3.0)) < 0.05);
        assert!(broken(end + Vec2::X * 20.0) < 0.05);
        let mouth = breaks.mouth.unwrap();
        assert!(mouth.distance(place(-23.5, -474.0)) < 3.0, "{mouth}");
        assert!(broken(mouth) > 0.6);
    }

    /// Two strips run out over the apron, west and east, from the edge.
    #[test]
    fn the_river_runs_on_beyond_the_map() {
        let (_, heightmap) = slice01();
        let water = slice01_water();
        let river = water.river().unwrap();
        let beyond = river_beyond(water, river, heightmap, 1000.0);
        assert_eq!(beyond.indices.len(), 12, "two strips");
        assert!(faces_up(&beyond));
        let (low, high) = beyond.positions.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(low, high), p| (low.min(Vec3::from(*p)), high.max(Vec3::from(*p))),
        );
        let (west, east) = (place(-2000.0, 0.0).x, place(2048.0, 0.0).x);
        assert_eq!((low.x, high.x), (west, east));
        assert_eq!((low.y, high.y), (0.0, 0.0));
        // As wide as the river and its margins, no wider than 120 m.
        for x in [west, east] {
            let (z0, z1) = beyond
                .positions
                .iter()
                .filter(|p| p[0] == x)
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[2]), b.max(p[2])));
            assert!(z1 - z0 > 80.0 && z1 - z0 < 120.0, "{} m wide", z1 - z0);
        }
    }

    /// The brook's ribbon lies at the data's heights, above its bed in the
    /// middle, faces up, and ducks under the river at its mouth.
    #[test]
    fn the_brook_follows_its_bed_down() {
        let (_, heightmap) = slice01();
        let water = slice01_water();
        let brook = water.brook().unwrap();
        let cells = brook_cells(brook, 0.0, heightmap);
        assert!(cells.len() > 20, "{} cells", cells.len());
        let (mut highest, mut lowest, mut triangles) = (f32::MIN, f32::MAX, 0);
        for geometry in cells.values() {
            assert!(faces_up(geometry));
            triangles += geometry.indices.len() / 3;
            for (p, w) in geometry.positions.iter().zip(&geometry.water) {
                highest = highest.max(p[1]);
                lowest = lowest.min(p[1]);
                // Never deeper than the brook is, give or take its bed,
                // until it is over the river's.
                assert!(w[3] < 0.8 || p[1] < 0.02, "{p:?} {w:?}");
                let speed = Vec2::new(w[0], w[1]).length();
                assert!((0.39..=0.81).contains(&speed));
            }
        }
        assert!((highest - 9.11).abs() < 0.01 && lowest == -UNDERLAP);
        assert_eq!(triangles, (brook.line.points().len() - 1) * 4);
    }
}
