/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where the water is: the [`Water`] resource, built from a map's
//! `water.json`, its `river_flow.png` and its heights.
//!
//! The Tysna's surface is flat at its level; there is water wherever the
//! ground lies below that within [`RIVER_MARGIN`] of the river's edge, which
//! is as far as the surface's mesh reaches. The brook's surface follows its
//! centre line down, and there is water wherever the ground lies below it
//! within [`BROOK_MARGIN`] of its edge. Depth is the surface less the
//! ground (`Heightmap::height_at`), so the collider, the mesh and this
//! agree. The flow raster's own depth channel is coarser and is not read.

use std::{path::Path, sync::Arc};

use bevy::prelude::*;
use serde::Deserialize;

use crate::world::terrain::Heightmap;

/// The river's surface reaches this far beyond its edge, metres, so that
/// it always runs under the bank.
pub const RIVER_MARGIN: f32 = 6.0;
/// The river's line is found this much further out than the margin, for
/// the mesh, which asks about points a little outside its sheet.
const BAND_SLACK: f32 = 12.0;
/// And the brook's this far.
pub const BROOK_MARGIN: f32 = 1.0;
/// The shore's wet reaches this far beyond where the water can lie,
/// metres, and a line is found from this much further still (so the shore
/// map knows the surface's height in the texels round the last wet one).
pub const SHORE_FADE: f32 = 4.0;
const SHORE_SLACK: f32 = 4.0;
/// The flow raster's velocities span this either way, m/s.
const FLOW_RANGE: f32 = 1.5;
/// The brook runs between these speeds, m/s: the slower where it is
/// nearly level, the faster from the second slope (rise over run) up.
const BROOK_SPEED: (f32, f32) = (0.4, 0.8);
const BROOK_SLOPE: (f32, f32) = (0.002, 0.012);
/// The brook's slope is read over this many points either way (2 m apart).
const BROOK_SLOPE_REACH: usize = 6;

/// Which water a place is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaterBody {
    River,
    Brook,
}

/// The water at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterAt {
    pub body: WaterBody,
    /// Height of the surface, metres.
    pub surface: f32,
    /// From the surface down to the ground, metres; more than zero.
    pub depth: f32,
    /// Velocity of the surface, world XZ, m/s.
    pub flow: Vec2,
}

/// The water beside a place, whether or not the ground there is under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shore {
    pub body: WaterBody,
    /// Height of that water's surface, metres.
    pub surface: f32,
    /// 1 where the water can lie, falling to 0 over [`SHORE_FADE`] beyond.
    pub presence: f32,
    /// The water's speed, m/s.
    pub speed: f32,
}

/// The nearest point of a line to a place.
#[derive(Clone, Copy, Debug)]
pub struct Nearest {
    /// The segment, by the index of its first point, and how far along it.
    pub segment: usize,
    pub t: f32,
    pub distance: f32,
}

/// A centre line with a grid over it, to find its nearest stretch within
/// `reach` of a point.
#[derive(Clone, Debug)]
pub struct Line {
    points: Vec<Vec2>,
    cells: Vec<Vec<u32>>,
    origin: Vec2,
    cols: usize,
    rows: usize,
    cell: f32,
    reach: f32,
}

impl Line {
    fn new(points: Vec<Vec2>, reach: f32, cell: f32) -> Self {
        let (low, high) = points.iter().fold(
            (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
            |(low, high), p| (low.min(*p), high.max(*p)),
        );
        let origin = low - reach;
        let span = ((high + reach - origin) / cell).ceil().max(Vec2::ONE);
        let (cols, rows) = (span.x as usize, span.y as usize);
        let mut cells = vec![Vec::new(); cols * rows];
        let index = |v: f32, origin: f32, count: usize| {
            (((v - origin) / cell).floor().max(0.0) as usize).min(count - 1)
        };
        for (i, pair) in points.windows(2).enumerate() {
            let (low, high) = (pair[0].min(pair[1]) - reach, pair[0].max(pair[1]) + reach);
            for row in index(low.y, origin.y, rows)..=index(high.y, origin.y, rows) {
                for col in index(low.x, origin.x, cols)..=index(high.x, origin.x, cols) {
                    cells[row * cols + col].push(i as u32);
                }
            }
        }
        Self {
            points,
            cells,
            origin,
            cols,
            rows,
            cell,
            reach,
        }
    }

    pub fn points(&self) -> &[Vec2] {
        &self.points
    }

    /// The nearest stretch of the line, if any lies within its reach.
    pub fn nearest(&self, p: Vec2) -> Option<Nearest> {
        let at = ((p - self.origin) / self.cell).floor();
        if at.x < 0.0 || at.y < 0.0 || at.x >= self.cols as f32 || at.y >= self.rows as f32 {
            return None;
        }
        let mut best: Option<Nearest> = None;
        for &segment in &self.cells[at.y as usize * self.cols + at.x as usize] {
            let segment = segment as usize;
            let (a, b) = (self.points[segment], self.points[segment + 1]);
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let distance = p.distance(a + ab * t);
            if distance <= self.reach && best.is_none_or(|best| distance < best.distance) {
                best = Some(Nearest {
                    segment,
                    t,
                    distance,
                });
            }
        }
        best
    }

    /// The nearest stretch of the line however far off it is: every
    /// stretch is tried, so this is for a few places a frame.
    pub fn nearest_anywhere(&self, p: Vec2) -> Option<Nearest> {
        self.points
            .windows(2)
            .enumerate()
            .map(|(segment, pair)| {
                let ab = pair[1] - pair[0];
                let t = ((p - pair[0]).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
                Nearest {
                    segment,
                    t,
                    distance: p.distance(pair[0] + ab * t),
                }
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    /// A value given per point, between the two points of a stretch.
    fn between(values: &[f32], at: Nearest) -> f32 {
        values[at.segment] + (values[at.segment + 1] - values[at.segment]) * at.t
    }

    /// The line's direction on a stretch.
    fn direction(&self, at: Nearest) -> Vec2 {
        (self.points[at.segment + 1] - self.points[at.segment]).normalize_or_zero()
    }
}

/// The river: a flat surface along a centre line.
#[derive(Clone, Debug)]
pub struct River {
    pub level: f32,
    pub line: Line,
    /// Half the water's width at each point of the line, metres.
    pub half: Vec<f32>,
    flow: Flow,
}

impl River {
    /// Half the water's width at the nearest point of the line, metres.
    pub fn half_at(&self, near: Nearest) -> f32 {
        Line::between(&self.half, near)
    }

    /// The surface velocity at world XZ, m/s.
    pub fn flow_at(&self, p: Vec2) -> Vec2 {
        self.flow.at(p)
    }
}

/// The brook: a surface that follows its centre line down.
#[derive(Clone, Debug)]
pub struct Brook {
    pub line: Line,
    /// The surface's height at each point of the line, metres.
    pub surface: Vec<f32>,
    pub half: Vec<f32>,
    /// The water's speed at each point, m/s.
    pub speed: Vec<f32>,
}

/// The river's surface velocity, a sample every few metres.
#[derive(Clone, Debug)]
struct Flow {
    side: usize,
    origin: Vec2,
    texel: f32,
    velocity: Vec<Vec2>,
}

impl Flow {
    /// Sample (col, row) holds the velocity at `origin + (col, row) * texel`:
    /// the generator takes every fourth height sample.
    fn at(&self, p: Vec2) -> Vec2 {
        let last = (self.side - 1) as f32;
        let g = ((p - self.origin) / self.texel).clamp(Vec2::ZERO, Vec2::splat(last));
        let (c0, r0) = (g.x as usize, g.y as usize);
        let (c1, r1) = ((c0 + 1).min(self.side - 1), (r0 + 1).min(self.side - 1));
        let (fx, fz) = (g.x - c0 as f32, g.y - r0 as f32);
        let v = |c: usize, r: usize| self.velocity[r * self.side + c];
        v(c0, r0)
            .lerp(v(c1, r0), fx)
            .lerp(v(c0, r1).lerp(v(c1, r1), fx), fz)
    }
}

#[derive(Clone, Debug)]
struct Data {
    heights: Heightmap,
    river: River,
    brook: Brook,
}

/// The water of the map: for any place, whether there is water there, how
/// high its surface stands, how deep it is and which way it runs. A map
/// with no water (`test512`) answers that there is none anywhere. Cheap to
/// clone.
#[derive(Resource, Clone, Debug, Default)]
pub struct Water {
    data: Option<Arc<Data>>,
}

/// `water.json` and the flow raster's entry in the map's definition.
mod file {
    use serde::Deserialize;

    #[derive(Deserialize)]
    pub struct Water {
        pub river: River,
        pub brook: Brook,
    }

    #[derive(Deserialize)]
    pub struct River {
        pub level: f32,
        /// `[x, z, half width]`.
        pub centre: Vec<[f32; 3]>,
    }

    #[derive(Deserialize)]
    pub struct Brook {
        /// `[x, surface y, z, half width]`.
        pub centre: Vec<[f32; 4]>,
    }

    #[derive(Deserialize)]
    pub struct Map {
        pub origin_xz: [f32; 2],
        pub river_flow: Raster,
    }

    #[derive(Deserialize)]
    pub struct Raster {
        pub file: String,
        pub side: usize,
        pub texel_m: f32,
    }
}

fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
    serde_json::from_str(&text).map_err(|err| format!("{}: {err}", path.display()))
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The brook's speed at each point: faster where it falls more steeply.
fn brook_speeds(points: &[Vec2], surface: &[f32]) -> Vec<f32> {
    let last = points.len() - 1;
    (0..points.len())
        .map(|i| {
            let (a, b) = (
                i.saturating_sub(BROOK_SLOPE_REACH),
                (i + BROOK_SLOPE_REACH).min(last),
            );
            let run: f32 = points[a..=b]
                .windows(2)
                .map(|pair| pair[0].distance(pair[1]))
                .sum();
            let slope = (surface[a] - surface[b]) / run.max(1e-3);
            BROOK_SPEED.0
                + (BROOK_SPEED.1 - BROOK_SPEED.0) * smoothstep(BROOK_SLOPE.0, BROOK_SLOPE.1, slope)
        })
        .collect()
}

impl Water {
    /// Reads the water of the map in `folder`, named `name`, whose ground
    /// is `heightmap`.
    pub fn load(folder: &Path, name: &str, heightmap: &Heightmap) -> Result<Self, String> {
        let map: file::Map = read(&folder.join(format!("{name}.json")))?;
        let water: file::Water = read(&folder.join("water.json"))?;
        // The ground may stand somewhere other than where the files say
        // (`WORMWOOD_WORLD_OFFSET`); the water goes with it.
        let offset = heightmap.origin() - Vec2::from(map.origin_xz);
        if water.river.centre.len() < 2 || water.brook.centre.len() < 2 {
            return Err("water.json: a centre line of fewer than two points".to_owned());
        }

        let raster = &map.river_flow;
        let path = folder.join(&raster.file);
        let image = image::open(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        let image::DynamicImage::ImageRgb8(rgb) = image else {
            return Err(format!("{} is not 8-bit RGB", path.display()));
        };
        if rgb.width() as usize != raster.side || rgb.height() as usize != raster.side {
            return Err(format!(
                "{} is not {} texels square",
                path.display(),
                raster.side
            ));
        }
        let decode = |value: u8| (f32::from(value) - 127.5) / 127.5 * FLOW_RANGE;
        let flow = Flow {
            side: raster.side,
            origin: heightmap.origin(),
            texel: raster.texel_m,
            velocity: rgb
                .pixels()
                .map(|pixel| Vec2::new(decode(pixel[0]), decode(pixel[1])))
                .collect(),
        };

        let half: Vec<f32> = water.river.centre.iter().map(|p| p[2]).collect();
        let widest = half.iter().copied().fold(0.0, f32::max);
        let river = River {
            level: water.river.level,
            line: Line::new(
                water
                    .river
                    .centre
                    .iter()
                    .map(|p| Vec2::new(p[0], p[1]) + offset)
                    .collect(),
                widest + RIVER_MARGIN + BAND_SLACK,
                32.0,
            ),
            half,
            flow,
        };

        let points: Vec<Vec2> = water
            .brook
            .centre
            .iter()
            .map(|p| Vec2::new(p[0], p[2]) + offset)
            .collect();
        let surface: Vec<f32> = water.brook.centre.iter().map(|p| p[1]).collect();
        let half: Vec<f32> = water.brook.centre.iter().map(|p| p[3]).collect();
        let widest = half.iter().copied().fold(0.0, f32::max);
        let brook = Brook {
            speed: brook_speeds(&points, &surface),
            line: Line::new(
                points,
                widest + BROOK_MARGIN + SHORE_FADE + SHORE_SLACK,
                16.0,
            ),
            surface,
            half,
        };

        Ok(Self {
            data: Some(Arc::new(Data {
                heights: heightmap.clone(),
                river,
                brook,
            })),
        })
    }

    /// The river, on a map that has one.
    pub fn river(&self) -> Option<&River> {
        self.data.as_deref().map(|data| &data.river)
    }

    /// The brook, on a map that has one.
    pub fn brook(&self) -> Option<&Brook> {
        self.data.as_deref().map(|data| &data.brook)
    }

    /// The water at world XZ, if there is any.
    pub fn at(&self, p: Vec2) -> Option<WaterAt> {
        let data = self.data.as_deref()?;
        let ground = data.heights.height_at(p.x, p.y);

        let river = &data.river;
        if ground < river.level
            && let Some(near) = river.line.nearest(p)
            && near.distance <= Line::between(&river.half, near) + RIVER_MARGIN
        {
            return Some(WaterAt {
                body: WaterBody::River,
                surface: river.level,
                depth: river.level - ground,
                flow: river.flow.at(p),
            });
        }

        let brook = &data.brook;
        let near = brook.line.nearest(p)?;
        let surface = Line::between(&brook.surface, near);
        if ground >= surface || near.distance > Line::between(&brook.half, near) + BROOK_MARGIN {
            return None;
        }
        Some(WaterAt {
            body: WaterBody::Brook,
            surface,
            depth: surface - ground,
            flow: brook.line.direction(near) * Line::between(&brook.speed, near),
        })
    }

    /// The water beside world XZ: the river's if it is as near as the
    /// brook's, and none far from both.
    pub fn shore(&self, p: Vec2) -> Option<Shore> {
        let data = self.data.as_deref()?;
        let presence = |beyond: f32| {
            let t = (beyond / SHORE_FADE).clamp(0.0, 1.0);
            1.0 - t * t * (3.0 - 2.0 * t)
        };
        let river = &data.river;
        let by_river = river.line.nearest(p).map(|near| Shore {
            body: WaterBody::River,
            surface: river.level,
            presence: presence(near.distance - Line::between(&river.half, near) - RIVER_MARGIN),
            speed: river.flow.at(p).length(),
        });
        let brook = &data.brook;
        let by_brook = brook.line.nearest(p).map(|near| Shore {
            body: WaterBody::Brook,
            surface: Line::between(&brook.surface, near),
            presence: presence(near.distance - Line::between(&brook.half, near) - BROOK_MARGIN),
            speed: Line::between(&brook.speed, near),
        });
        match (by_river, by_brook) {
            (Some(river), Some(brook)) if brook.presence > river.presence => Some(brook),
            (Some(river), _) => Some(river),
            (None, brook) => brook,
        }
    }

    /// How deep the water is at world XZ, metres; zero where there is none.
    pub fn depth_at(&self, p: Vec2) -> f32 {
        self.at(p).map_or(0.0, |water| water.depth)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::OnceLock;

    use super::*;
    use crate::world::map::{
        self,
        tests::{place, slice01},
    };

    /// The first slice's water, read once.
    pub fn slice01_water() -> &'static Water {
        static WATER: OnceLock<Water> = OnceLock::new();
        WATER.get_or_init(|| {
            let (_, heightmap) = slice01();
            Water::load(&map::folder("slice01"), "slice01", heightmap).expect("the water loads")
        })
    }

    /// The river's centre nearest to a given X, and the way across it there.
    fn river_at(water: &Water, x: f32) -> (Vec2, Vec2, f32) {
        let river = water.river().unwrap();
        let points = river.line.points();
        let i = (1..points.len() - 1)
            .min_by(|a, b| {
                (points[*a].x - x)
                    .abs()
                    .total_cmp(&(points[*b].x - x).abs())
            })
            .unwrap();
        let along = (points[i + 1] - points[i - 1]).normalize();
        (points[i], along.perp(), river.half[i])
    }

    #[test]
    fn a_map_without_water_has_none() {
        let water = Water::default();
        assert_eq!(water.at(Vec2::new(300.0, -530.0)), None);
        assert_eq!(water.depth_at(Vec2::ZERO), 0.0);
        assert!(water.river().is_none() && water.brook().is_none());
    }

    /// Handoff M3: a surface at ten points on the river, none on the banks
    /// 3 m back from the edge.
    #[test]
    fn the_river_has_a_surface_and_the_banks_have_none() {
        let water = slice01_water();
        for step in 0..10 {
            let x = -900.0 + step as f32 * 200.0;
            let (centre, across, half) = river_at(water, place(x, 0.0).x);
            let at = water
                .at(centre)
                .unwrap_or_else(|| panic!("no water at {centre}"));
            assert_eq!(at.body, WaterBody::River);
            assert_eq!(at.surface, 0.0);
            assert!(at.depth > 0.3 && at.depth < 8.0, "{centre}: {at:?}");
            // Wet most of the way across, too.
            for share in [-0.8, -0.4, 0.4, 0.8] {
                assert!(water.at(centre + across * (half * share)).is_some());
            }
            // The edge is where the water stops, going outward; 3 m back
            // from it the bank is dry.
            for side in [-1.0, 1.0] {
                let reach = half + RIVER_MARGIN + 4.0;
                let edge = (0..(reach * 4.0) as usize)
                    .map(|i| i as f32 * 0.25)
                    .filter(|d| water.at(centre + across * (side * d)).is_some())
                    .fold(0.0, f32::max);
                assert!(
                    (edge - half).abs() < RIVER_MARGIN + 0.5,
                    "{centre}: the edge is {edge} m out, the data says {half} m"
                );
                let bank = centre + across * (side * (edge + 3.0));
                assert_eq!(water.at(bank), None, "water on the bank at {bank}");
            }
        }
    }

    /// Handoff M3: the old ford is never more than 0.65 m deep along the
    /// path that crosses it.
    #[test]
    fn the_ford_can_be_waded() {
        let (map, _) = slice01();
        let water = slice01_water();
        let ford = map.roads.named("ford_crossing").unwrap();
        let (mut wet, mut deepest) = (0, 0.0f32);
        for pair in ford.points.windows(2) {
            for i in 0..8 {
                let p = pair[0].at.xz().lerp(pair[1].at.xz(), i as f32 / 8.0);
                if let Some(at) = water.at(p) {
                    wet += 1;
                    deepest = deepest.max(at.depth);
                }
            }
        }
        // Some 100 m of water, a sample every quarter metre.
        assert!(wet > 300, "{wet} wet samples");
        assert!(deepest <= 0.65, "the ford is {deepest} m deep");
        assert!(deepest > 0.3, "the ford is only {deepest} m deep");
    }

    /// Handoff M3: under the bridge the river runs east, and faster than
    /// 300 m upstream.
    #[test]
    fn the_river_runs_east_and_fastest_through_the_narrows() {
        let water = slice01_water();
        let x = |x: f32| place(x, 0.0).x;
        let (bridge, ..) = river_at(water, x(300.0));
        let (upstream, ..) = river_at(water, x(0.0));
        let (ford, ..) = river_at(water, x(-300.0));
        let flow = |p: Vec2| water.at(p).unwrap().flow;
        let under = flow(bridge);
        assert!(
            under.x > 0.4 && under.y.abs() < 0.3 * under.x,
            "under the bridge the flow is {under}"
        );
        assert!(under.length() > flow(upstream).length() + 0.1);
        assert!(flow(ford).length() > under.length());
        // Slow along the banks.
        let (centre, across, half) = river_at(water, x(0.0));
        let side = flow(centre + across * (half * 0.9));
        assert!(side.length() < 0.6 * flow(centre).length(), "{side}");
        for p in [bridge, upstream, ford] {
            let speed = flow(p).length();
            assert!((0.2..=1.4).contains(&speed), "{speed} m/s at {p}");
        }
    }

    /// The brook stands in its bed at the height the data gives, about
    /// 0.3 m deep, and runs down its valley to the river.
    #[test]
    fn the_brook_runs_down_to_the_river() {
        let water = slice01_water();
        let brook = water.brook().unwrap();
        let points = brook.line.points();
        let (mut wet, mut fast, mut slow) = (0, 0, 0);
        for i in (10..points.len() - 30).step_by(7) {
            let Some(at) = water.at(points[i]) else {
                continue;
            };
            wet += 1;
            assert_eq!(at.body, WaterBody::Brook);
            assert!((at.surface - brook.surface[i]).abs() < 0.02);
            assert!(at.depth > 0.05 && at.depth < 0.6, "{}: {at:?}", points[i]);
            // Downstream is the way the points run.
            let along = (points[i + 1] - points[i - 1]).normalize();
            assert!(at.flow.normalize().dot(along) > 0.9);
            let speed = at.flow.length();
            assert!((0.3999..=0.8001).contains(&speed), "{speed} m/s");
            fast += usize::from(speed > 0.6);
            slow += usize::from(speed < 0.5);
            // Dry 3 m out from the water's edge on either side.
            for side in [-1.0, 1.0] {
                let bank = points[i] + along.perp() * (side * (brook.half[i] + 3.0));
                assert_eq!(water.at(bank), None, "water beside the brook at {bank}");
            }
        }
        assert!(wet > 100, "{wet} wet points on the brook");
        assert!(fast > 5 && slow > 5, "{fast} fast, {slow} slow");
        // At its mouth it is the river.
        let mouth = points[points.len() - 3];
        assert_eq!(water.at(mouth).map(|at| at.body), Some(WaterBody::River));
        // Dry land is dry.
        assert_eq!(water.at(place(300.0, 12.0)), None);
    }
}
