/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The roads of a map: their centre lines (`roads.json`) and the raster of
//! their surfaces (`road_surface.png`), both kept on the CPU.
//!
//! The centre lines answer how far a place is from a road (the plants'
//! clearance), carry the ribbons of ruts and wear, and are drawn on the map
//! sheet. The raster says what the ground is made of on and beside a road:
//! the ground shader, the ground map and the grip all read it, through
//! [`RoadAt`], so what is drawn, what grows and what a tyre holds agree.

use std::{path::Path, sync::Arc};

use bevy::prelude::*;
use serde::Deserialize;

use crate::world::terrain::Surface;

/// A class of road, as `roads.json` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoadClass {
    /// Plant Road, Bridge Street, the bridge: 7 m of asphalt.
    PavedMain,
    /// The town's side streets: 5.5 m of older asphalt.
    PavedStreet,
    /// A dirt track: two wheel strips.
    Track,
    /// The sandy track to the forester's lodge.
    ForestTrack,
    /// A footpath.
    Path,
}

impl RoadClass {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "paved_main" => Self::PavedMain,
            "paved_street" => Self::PavedStreet,
            "track" => Self::Track,
            "forest_track" => Self::ForestTrack,
            "path" => Self::Path,
            _ => return None,
        })
    }

    pub fn paved(self) -> bool {
        matches!(self, Self::PavedMain | Self::PavedStreet)
    }

    /// How far a tree stands clear of the road's outer edge (its shoulder's,
    /// where it has one), metres.
    pub fn tree_clearance(self) -> f32 {
        match self {
            Self::PavedMain | Self::PavedStreet => 2.5,
            Self::Track | Self::ForestTrack => 1.2,
            Self::Path => 0.6,
        }
    }
}

/// One point of a baked centre line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadPoint {
    /// World position; `y` is on the terrain (on the deck, on the bridge).
    pub at: Vec3,
    /// No surface is laid here: the bridge deck, a brook crossing, the ford.
    pub gap: bool,
}

/// A road: its class and its centre line, a point every 2 m.
#[derive(Clone, Debug)]
pub struct Road {
    pub name: String,
    pub class: RoadClass,
    /// Width of the carriageway, metres.
    pub width: f32,
    /// Width of the shoulder on either side, metres.
    pub shoulder: f32,
    pub points: Vec<RoadPoint>,
}

impl Road {
    /// From the centre line to the outer edge of the shoulder, metres.
    pub fn half_reach(&self) -> f32 {
        0.5 * self.width + self.shoulder
    }

    /// The runs of points with no surface, as index ranges (inclusive).
    pub fn gaps(&self) -> Vec<(usize, usize)> {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for (index, point) in self.points.iter().enumerate() {
            if !point.gap {
                continue;
            }
            match runs.last_mut() {
                Some(run) if run.1 + 1 == index => run.1 = index,
                _ => runs.push((index, index)),
            }
        }
        runs
    }
}

/// Edge of a cell of the segment grid, metres.
const GRID_CELL: f32 = 16.0;
/// How far from a centre line the grid still finds it, metres: more than
/// the widest road's half reach and the largest clearance together.
pub const GRID_REACH: f32 = 10.0;

/// The centre lines of a map, with a grid over them to find the ones near
/// a point. Cheap to clone.
#[derive(Clone, Debug, Default)]
pub struct Roads {
    roads: Arc<[Road]>,
    /// Per cell: the segments within [`GRID_REACH`] of it, as (road,
    /// index of the segment's first point).
    cells: Arc<[Vec<(u16, u16)>]>,
    origin: Vec2,
    side: usize,
}

/// `roads.json`, as far as the game reads it.
mod file {
    use serde::Deserialize;

    #[derive(Deserialize)]
    pub struct Roads {
        pub roads: Vec<Road>,
    }

    #[derive(Deserialize)]
    pub struct Road {
        pub name: String,
        pub class: String,
        pub width: f32,
        pub shoulder: f32,
        /// `[x, y, z, gap]`.
        pub points: Vec<[f32; 4]>,
    }
}

/// The distance from a point to a segment, and how far along it (0 to 1)
/// the nearest point lies.
fn to_segment(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (p.distance(a + ab * t), t)
}

impl Roads {
    /// Reads `roads.json` of a map covering `size` metres from `origin`,
    /// which stands `offset` metres from where its files say.
    pub fn load(path: &Path, origin: Vec2, size: f32, offset: Vec2) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
        let file: file::Roads =
            serde_json::from_str(&text).map_err(|err| format!("{}: {err}", path.display()))?;
        let roads = file
            .roads
            .into_iter()
            .map(|road| {
                let class = RoadClass::from_name(&road.class)
                    .ok_or(format!("{}: {} is not a road class", road.name, road.class))?;
                if road.points.len() < 2 || road.points.len() > usize::from(u16::MAX) {
                    return Err(format!("{}: {} points", road.name, road.points.len()));
                }
                Ok(Road {
                    name: road.name,
                    class,
                    width: road.width,
                    shoulder: road.shoulder,
                    points: road
                        .points
                        .into_iter()
                        .map(|[x, y, z, gap]| RoadPoint {
                            at: Vec3::new(x + offset.x, y, z + offset.y),
                            gap: gap != 0.0,
                        })
                        .collect(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self::new(roads, origin, size))
    }

    pub fn new(roads: Vec<Road>, origin: Vec2, size: f32) -> Self {
        let side = (size / GRID_CELL).ceil().max(1.0) as usize;
        let mut cells = vec![Vec::new(); side * side];
        let cell = |v: f32, origin: f32| {
            (((v - origin) / GRID_CELL).floor().max(0.0) as usize).min(side - 1)
        };
        for (r, road) in roads.iter().enumerate() {
            for (s, pair) in road.points.windows(2).enumerate() {
                let (a, b) = (pair[0].at.xz(), pair[1].at.xz());
                let (low, high) = (a.min(b) - GRID_REACH, a.max(b) + GRID_REACH);
                for row in cell(low.y, origin.y)..=cell(high.y, origin.y) {
                    for col in cell(low.x, origin.x)..=cell(high.x, origin.x) {
                        cells[row * side + col].push((r as u16, s as u16));
                    }
                }
            }
        }
        Self {
            roads: roads.into(),
            cells: cells.into(),
            origin,
            side,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Road> {
        self.roads.iter()
    }

    pub fn named(&self, name: &str) -> Option<&Road> {
        self.roads.iter().find(|road| road.name == name)
    }

    /// Calls `each` with every stretch of road within [`GRID_REACH`] of a
    /// point: the road and the distance to that stretch's centre line. A
    /// road is passed once for each of its segments near the point.
    pub fn near(&self, p: Vec2, mut each: impl FnMut(&Road, f32)) {
        if self.side == 0 {
            return;
        }
        let at = ((p - self.origin) / GRID_CELL).floor();
        let last = (self.side - 1) as f32;
        if at.x < 0.0 || at.y < 0.0 || at.x > last || at.y > last {
            return;
        }
        for &(r, s) in &self.cells[at.y as usize * self.side + at.x as usize] {
            let road = &self.roads[usize::from(r)];
            let (a, b) = (
                road.points[usize::from(s)].at.xz(),
                road.points[usize::from(s) + 1].at.xz(),
            );
            let (distance, _) = to_segment(p, a, b);
            if distance <= GRID_REACH {
                each(road, distance);
            }
        }
    }

    /// How far a point lies beyond the outer edge (carriageway and
    /// shoulder) of the road that comes nearest to it by `margin(road)`
    /// more: negative when it is inside that. `f32::MAX` far from any
    /// road.
    pub fn clearance(&self, p: Vec2, margin: impl Fn(&Road) -> f32) -> f32 {
        let mut clear = f32::MAX;
        self.near(p, |road, distance| {
            clear = clear.min(distance - road.half_reach() - margin(road));
        });
        clear
    }

    /// Every sample of every line, for hashing.
    pub fn words(&self) -> impl Iterator<Item = u32> + '_ {
        self.roads.iter().flat_map(|road| {
            road.points
                .iter()
                .flat_map(|point| point.at.to_array().map(f32::to_bits))
        })
    }
}

/// What a road's surface is, as the surface raster and the ground shader
/// number them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RoadKind {
    #[default]
    None = 0,
    /// Asphalt of a main road.
    AsphaltMain = 1,
    /// Asphalt of a side street.
    AsphaltStreet = 2,
    Dirt = 3,
    /// The forest track's sand.
    Sand = 4,
    Footpath = 5,
    /// Under the bridge's deck: no surface on the ground itself.
    Bridge = 6,
}

impl RoadKind {
    /// The kind in a texel's first byte: its low three bits. The rest is
    /// the street's share of the asphalt there ([`STREET_STEPS`]).
    fn from_id(id: u8) -> Self {
        match id & KIND_BITS {
            1 => Self::AsphaltMain,
            2 => Self::AsphaltStreet,
            3 => Self::Dirt,
            4 => Self::Sand,
            5 => Self::Footpath,
            6 => Self::Bridge,
            _ => Self::None,
        }
    }

    pub fn asphalt(self) -> bool {
        matches!(self, Self::AsphaltMain | Self::AsphaltStreet)
    }

    /// Half the carriageway of the class that lays this surface, metres.
    /// The shader has the same numbers (`terrain/ground.wesl`).
    pub fn half_width(self) -> f32 {
        match self {
            Self::AsphaltMain | Self::Bridge => 3.5,
            Self::AsphaltStreet => 2.75,
            Self::Dirt => 1.6,
            Self::Sand => 1.5,
            Self::Footpath => 0.45,
            Self::None => 0.0,
        }
    }
}

/// The wheel strips of a track: their centres' distance from the centre
/// line (a 1.45 m track) and where they fade out to either side of their
/// own middle (0.7 m wide), metres.
#[cfg(test)]
pub const WHEEL_OFFSET: f32 = 0.725;
/// The crown between the strips reaches from the centre line to the first
/// distance and has given way to the strip by the second; the strip has
/// given way to the margin between the third and the fourth, metres. (The
/// crown is not measured from the centre line itself: the raster's texels
/// blunt the distance there, which showed as beads along the track.)
pub const CROWN: (f32, f32) = (0.42, 0.55);
pub const STRIP_OUTER: (f32, f32) = (1.0, 1.2);
/// The worn strip of a footpath: bare to the first distance from the
/// centre line, grown over at the second (0.5 m wide), metres.
pub const PATH_STRIP: (f32, f32) = (0.12, 0.38);
/// A side street's asphalt has taken over from the main road's this far
/// outside the main road's carriageway, metres: the one runs into the
/// other over a few strides, with no line between them.
const STREET_JOIN: f32 = 8.0;
/// The low bits of a texel's first byte hold the kind; the bits above hold
/// the street's share of the asphalt, 0 to this.
const KIND_BITS: u8 = 7;
const STREET_STEPS: f32 = 31.0;
/// Where a paved road turns into a track its asphalt is whole this far
/// from its end and gone at the end itself, metres (the second, then the
/// first).
const BREAK_UP: (f32, f32) = (1.0, 14.0);
/// A paved road that simply stops: its asphalt is gone this far from the
/// end and whole that far from it, metres.
const DEAD_END: (f32, f32) = (9.0, 22.0);
/// And nothing of it is left, not the dirt under it either, this near the
/// end; all of the dirt is there from the second distance, metres. The
/// first is more than the round end of the widest carriageway.
const DEAD_END_GONE: (f32, f32) = (5.0, 11.0);
/// A track that ends in the open is whole this far from its end and gone
/// at the end, and a footpath likewise, metres.
const TRACK_END: (f32, f32) = (1.0, 9.0);
const PATH_END: (f32, f32) = (0.5, 5.0);
/// A dirt track is mud where the ground map is wetter than this.
pub const TRACK_MUD: f32 = 0.6;

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What the surface raster says at a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoadAt {
    /// The surface of the nearest road.
    pub kind: RoadKind,
    /// Metres inside its carriageway's edge; negative outside. The raster
    /// holds 2 m either way.
    pub inside: f32,
    /// The gravel shoulder, 0 to 1.
    pub shoulder: f32,
    /// How far the road has broken up towards its end, 0 (whole) to 1
    /// (gone): asphalt that turns into a track, a track or a path that
    /// ends in the open.
    pub broken: f32,
}

impl RoadAt {
    /// Distance from the road's centre line, metres. Right within 2 m of
    /// the carriageway's edge, which is all of a track or a path, but for
    /// the last 0.3 m at the centre line, which the raster's texels blunt.
    pub fn centre_distance(&self) -> f32 {
        self.kind.half_width() - self.inside
    }

    /// Whether this is asphalt: on the carriageway of a paved road.
    pub fn sealed(&self) -> bool {
        self.kind.asphalt() && self.inside > 0.0
    }

    /// How bare the ground is worn here, 0 to 1: the wheel strips of a
    /// track, the middle of a footpath. The shader draws the same strips.
    pub fn strip(&self) -> f32 {
        let on = smoothstep(-0.1, 0.1, self.inside);
        match self.kind {
            RoadKind::Dirt | RoadKind::Sand => {
                let from_centre = self.centre_distance();
                on * (1.0 - self.broken)
                    * smoothstep(CROWN.0, CROWN.1, from_centre)
                    * (1.0 - smoothstep(STRIP_OUTER.0, STRIP_OUTER.1, from_centre))
            }
            RoadKind::Footpath => {
                (1.0 - self.broken)
                    * (1.0 - smoothstep(PATH_STRIP.0, PATH_STRIP.1, self.centre_distance()))
            }
            _ => 0.0,
        }
    }

    /// What a foot or a tyre is on here, where the road decides it;
    /// `wetness` is the ground map's. Nothing where the ground is as the
    /// land has it, and under the bridge, whose deck answers for itself.
    pub fn surface(&self, wetness: f32) -> Option<Surface> {
        let on = self.inside > 0.0;
        match self.kind {
            RoadKind::AsphaltMain | RoadKind::AsphaltStreet if on => Some(Surface::Tarmac),
            RoadKind::Dirt if on && wetness >= TRACK_MUD => Some(Surface::Mud),
            RoadKind::Dirt if on => Some(Surface::Gravel),
            RoadKind::Sand if on => Some(Surface::Sand),
            RoadKind::Footpath if self.strip() > 0.5 => Some(Surface::Gravel),
            RoadKind::None | RoadKind::Bridge => None,
            _ => (self.shoulder > 0.5).then_some(Surface::Gravel),
        }
    }
}

/// The value of the raster's edge channel on the carriageway's edge, and
/// its steps per metre.
const EDGE: f32 = 128.0;
const EDGE_PER_METRE: f32 = 63.5;

/// `road_surface.png`'s surface classes.
mod code {
    pub const ASPHALT: u8 = 1;
    pub const DIRT: u8 = 3;
    pub const SAND: u8 = 4;
    pub const FOOTPATH: u8 = 5;
    pub const BRIDGE: u8 = 6;
}

/// An end at which a road breaks up.
struct End {
    road: *const Road,
    at: Vec2,
    /// Gone at the first distance from the end, whole at the second, metres.
    fade: (f32, f32),
    /// A dead end: nothing left of the road at the first distance, all of
    /// the dirt under it at the second.
    gone: Option<(f32, f32)>,
}

/// The raster of road surfaces: per texel the kind of the nearest road,
/// the signed distance to its carriageway's edge and its gravel shoulder.
/// Cheap to clone.
#[derive(Clone, Debug)]
pub struct RoadSurface {
    side: usize,
    origin: Vec2,
    texel: f32,
    /// `[kind, edge, shoulder, end]`, row by row. The first byte is the
    /// kind with the street's share of the asphalt above it. The last is
    /// how far the road has come to its end: 0 whole, 128 broken up
    /// altogether, and from there to 255 the dirt under a dead end's
    /// asphalt going too.
    texels: Arc<[[u8; 4]]>,
}

impl RoadSurface {
    /// From the raster as the generator writes it (RGB, row by row). Its
    /// asphalt is one class; which road laid it, a main road or a street,
    /// is read from the centre lines.
    pub fn new(
        rgb: &[u8],
        side: usize,
        origin: Vec2,
        texel: f32,
        roads: &Roads,
    ) -> Result<Self, String> {
        if rgb.len() != side * side * 3 {
            return Err(format!("road surface is not {side} x {side} RGB"));
        }
        // The ends at which a road breaks up: a paved road's where it
        // stops or a track carries on, and a track's or a path's where it
        // stops in the open. Each with its road and how far back the break-up reaches.
        let mut ends: Vec<End> = Vec::new();
        for road in roads.iter() {
            for end in [
                road.points[0].at.xz(),
                road.points[road.points.len() - 1].at.xz(),
            ] {
                let (mut paved, mut unpaved) = (false, false);
                roads.near(end, |other, distance| {
                    if std::ptr::eq(other, road) {
                        return;
                    }
                    let reach = 0.5 * other.width + 3.0;
                    if other.class.paved() {
                        paved |= distance < reach;
                    } else {
                        unpaved |= distance < reach;
                    }
                });
                let (fade, gone) = match road.class {
                    RoadClass::PavedMain | RoadClass::PavedStreet if !paved && unpaved => {
                        (BREAK_UP, None)
                    }
                    RoadClass::PavedMain | RoadClass::PavedStreet if !paved => {
                        (DEAD_END, Some(DEAD_END_GONE))
                    }
                    RoadClass::Track | RoadClass::ForestTrack if !unpaved && !paved => {
                        (TRACK_END, None)
                    }
                    RoadClass::Path if !unpaved && !paved => (PATH_END, None),
                    _ => continue,
                };
                // Not where the road runs off the map.
                let inside = (end - origin).min(origin + side as f32 * texel - end);
                if inside.min_element() > 2.0 {
                    ends.push(End {
                        road: std::ptr::from_ref(road),
                        at: end,
                        fade,
                        gone,
                    });
                }
            }
        }
        let mut texels: Vec<[u8; 4]> = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .map(|(index, rgb)| {
                let at = origin
                    + (Vec2::new((index % side) as f32, (index / side) as f32) + 0.5) * texel;
                // How far outside the nearest main road's and the nearest
                // street's carriageway the texel lies, metres.
                let (mut main, mut street) = (f32::MAX, f32::MAX);
                // The road the texel belongs to: the one whose edge it is
                // deepest inside.
                let mut own: (f32, *const Road) = (f32::MAX, std::ptr::null());
                roads.near(at, |road, distance| {
                    let from_edge = distance - 0.5 * road.width;
                    if from_edge < own.0 {
                        own = (from_edge, std::ptr::from_ref(road));
                    }
                    match road.class {
                        RoadClass::PavedMain => main = main.min(from_edge),
                        RoadClass::PavedStreet => street = street.min(from_edge),
                        _ => {}
                    }
                });
                // A street's asphalt begins at the main road's edge and
                // has taken over `STREET_JOIN` metres out from it: the
                // main road runs through a junction unbroken.
                let share = if street == f32::MAX {
                    0.0
                } else if main == f32::MAX {
                    1.0
                } else {
                    smoothstep(0.0, STREET_JOIN, main)
                };
                let kind = match rgb[0] {
                    code::ASPHALT if share < 0.5 => RoadKind::AsphaltMain,
                    code::ASPHALT => RoadKind::AsphaltStreet,
                    code::DIRT => RoadKind::Dirt,
                    code::SAND => RoadKind::Sand,
                    code::FOOTPATH => RoadKind::Footpath,
                    code::BRIDGE => RoadKind::Bridge,
                    _ => RoadKind::None,
                };
                // Half the byte for the break-up, the other half for a
                // dead end going altogether.
                let end = ends
                    .iter()
                    .filter(|end| end.road == own.1)
                    .map(|end| {
                        let d = end.at.distance(at);
                        let gone = end
                            .gone
                            .map_or(0.0, |gone| 1.0 - smoothstep(gone.0, gone.1, d));
                        0.5 * (1.0 - smoothstep(end.fade.0, end.fade.1, d)) + 0.5 * gone
                    })
                    .fold(0.0, f32::max);
                // Asphalt's edge is the edge of all the asphalt there, not
                // of one road: where a street runs into a road neither has
                // an edge, and no shoulder lies across the street's mouth.
                let paved = main.min(street);
                let (edge, shoulder) = if rgb[0] == code::ASPHALT && paved != f32::MAX {
                    (
                        (EDGE - paved * EDGE_PER_METRE).clamp(0.0, 255.0) as u8,
                        if paved < 0.0 { 0 } else { rgb[2] },
                    )
                } else {
                    (rgb[1], rgb[2])
                };
                let street = if kind.asphalt() {
                    ((share * STREET_STEPS + 0.5) as u8) << 3
                } else {
                    0
                };
                [
                    kind as u8 | street,
                    edge,
                    shoulder,
                    (end * 255.0 + 0.5) as u8,
                ]
            })
            .collect();
        // A texel beside a road's takes that road's kind, with its own
        // (empty) edge and shoulder: the shoulder then fades out between
        // texel centres instead of ending at a texel's side.
        let kinds: Vec<u8> = texels.iter().map(|texel| texel[0]).collect();
        for (index, texel) in texels.iter_mut().enumerate() {
            if texel[0] & KIND_BITS != RoadKind::None as u8 {
                continue;
            }
            let (col, row) = ((index % side) as isize, (index / side) as isize);
            texel[0] = (-1..=1)
                .flat_map(|dz| (-1..=1).map(move |dx| (col + dx, row + dz)))
                .filter(|(c, r)| (0..side as isize).contains(c) && (0..side as isize).contains(r))
                .map(|(c, r)| kinds[r as usize * side + c as usize])
                .filter(|kind| {
                    let kind = kind & KIND_BITS;
                    kind != RoadKind::None as u8 && kind != RoadKind::Bridge as u8
                })
                .min_by_key(|kind| kind & KIND_BITS)
                .unwrap_or(RoadKind::None as u8);
        }
        Ok(Self {
            side,
            origin,
            texel,
            texels: texels.into(),
        })
    }

    /// Texels per side.
    pub fn side(&self) -> usize {
        self.side
    }

    /// The texels, `[kind and street share, edge, shoulder, end]` row by row.
    pub fn texels(&self) -> &[[u8; 4]] {
        &self.texels
    }

    /// What the raster says at world XZ: the kind of the texel the point
    /// is in, the edge distance and the shoulder between texel centres.
    pub fn at(&self, p: Vec2) -> RoadAt {
        let last = (self.side - 1) as f32;
        let g = (p - self.origin) / self.texel;
        let nearest = g.floor().clamp(Vec2::ZERO, Vec2::splat(last));
        let kind =
            RoadKind::from_id(self.texels[nearest.y as usize * self.side + nearest.x as usize][0]);
        if kind == RoadKind::None {
            return RoadAt::default();
        }
        // Texel centres lie at half texels.
        let g = (g - 0.5).clamp(Vec2::ZERO, Vec2::splat(last));
        let (c0, r0) = (g.x as usize, g.y as usize);
        let (c1, r1) = ((c0 + 1).min(self.side - 1), (r0 + 1).min(self.side - 1));
        let (fx, fz) = (g.x - c0 as f32, g.y - r0 as f32);
        let lerp = |channel: usize| {
            let value = |c: usize, r: usize| f32::from(self.texels[r * self.side + c][channel]);
            let north = value(c0, r0) + fx * (value(c1, r0) - value(c0, r0));
            let south = value(c0, r1) + fx * (value(c1, r1) - value(c0, r1));
            north + fz * (south - north)
        };
        RoadAt {
            kind,
            inside: (lerp(1) - EDGE) / EDGE_PER_METRE,
            shoulder: lerp(2) / 255.0,
            broken: (lerp(3) / 127.5).min(1.0),
        }
    }
}

/// The raster's entry in a map's definition.
#[derive(Deserialize)]
pub(super) struct RoadSurfaceFile {
    pub file: String,
    pub side: usize,
    pub texel_m: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::tests::{place, slice01};

    #[test]
    fn a_point_finds_the_roads_near_it() {
        let line = |name: &str, class, z: f32| Road {
            name: name.to_owned(),
            class,
            width: 4.0,
            shoulder: 1.0,
            points: (0..=10)
                .map(|i| RoadPoint {
                    at: Vec3::new(i as f32 * 2.0, 0.0, z),
                    gap: (3..=5).contains(&i),
                })
                .collect(),
        };
        let roads = Roads::new(
            vec![
                line("a", RoadClass::Track, 0.0),
                line("b", RoadClass::Path, 40.0),
            ],
            Vec2::splat(-64.0),
            128.0,
        );
        let mut found = Vec::new();
        roads.near(Vec2::new(7.0, 4.0), |road, distance| {
            found.push((road.name.clone(), distance));
        });
        assert!(found.iter().all(|(name, _)| name == "a"));
        let nearest = found.iter().map(|(_, d)| *d).fold(f32::MAX, f32::min);
        assert!((nearest - 4.0).abs() < 1e-4);
        // 4 m from the centre line, 3 m to the shoulder's edge.
        assert!((roads.clearance(Vec2::new(7.0, 4.0), |_| 0.0) - 1.0).abs() < 1e-4);
        assert_eq!(roads.clearance(Vec2::new(7.0, 20.0), |_| 0.0), f32::MAX);
        assert_eq!(roads.named("a").unwrap().gaps(), vec![(3, 5)]);
    }

    /// The first slice's 21 lines, 10.7 km of them, and the raster's
    /// answers on and beside them.
    #[test]
    fn slice01_roads_load_and_the_raster_agrees_with_the_lines() {
        let (map, _) = slice01();
        assert_eq!(map.roads.iter().count(), 21);
        let length: f32 = map
            .roads
            .iter()
            .map(|road| {
                road.points
                    .windows(2)
                    .map(|pair| pair[0].at.xz().distance(pair[1].at.xz()))
                    .sum::<f32>()
            })
            .sum();
        assert!((length - 10_740.0).abs() < 150.0, "{length} m of road");

        // Bridge Street's middle: a main road's asphalt, 3.5 m inside
        // (the raster stops counting at 2 m).
        let on = map.road_surface.at(place(300.0, -200.0));
        assert_eq!(on.kind, RoadKind::AsphaltMain);
        assert!(on.inside > 1.9 && on.sealed());
        // Its edge is where the width says, to a few centimetres.
        let edge = map.road_surface.at(place(303.5, -200.0));
        assert!(edge.inside.abs() < 0.05, "{edge:?}");
        // The shoulder beside it, and open ground beyond.
        let beside = map.road_surface.at(place(304.3, -200.0));
        assert!(!beside.sealed() && beside.shoulder > 0.9, "{beside:?}");
        assert_eq!(map.road_surface.at(place(312.0, -200.0)), RoadAt::default());
        // A side street is a street.
        let street = map.road_surface.at(place(130.0, -200.0));
        assert_eq!(street.kind, RoadKind::AsphaltStreet);

        // Where South Street crosses Bridge Street there is asphalt right
        // across its mouth: no edge and no shoulder along the main road's
        // line, and the street's share of the asphalt grows over metres.
        let share = |x: f32| {
            let texel = map.road_surface.texels()[((-86.0f32 + 1000.0) * 2.0) as usize
                * map.road_surface.side()
                + ((x + 1000.0) * 2.0) as usize];
            f32::from(texel[0] >> 3) / STREET_STEPS
        };
        let mut last = 0.0;
        for step in 0..=24 {
            let x = 300.0 + step as f32 * 0.5;
            let mouth = map.road_surface.at(place(x, -86.0));
            assert!(
                mouth.sealed() && mouth.inside > 1.0 && mouth.shoulder == 0.0,
                "{x}: {mouth:?}"
            );
            let here = share(x);
            assert!(here >= last && here - last < 0.15, "{x}: {last} to {here}");
            last = here;
        }
        assert!(share(300.0) == 0.0 && share(312.0) > 0.95);

        // Central Street stops in the open at (580, -267): by its end the
        // road is gone altogether, and a stretch back it is whole.
        let end = map.road_surface.texels()[((-267.0f32 + 1000.0) * 2.0) as usize
            * map.road_surface.side()
            + ((580.0f32 - 0.5 + 1000.0) * 2.0) as usize];
        assert_eq!(end[3], 255, "{end:?}");
        let road = map.roads.named("central_street").unwrap();
        let back = road.points[road.points.len() - 14].at.xz();
        assert_eq!(map.road_surface.at(back).broken, 0.0);

        // The three lines that leave by the south or the east edge reach it
        // (the square runs to +1048) and are whole there: not dead ends.
        for name in ["plant_road_south", "farm_track_south", "riverbank_path"] {
            let road = map.roads.named(name).unwrap();
            let last = road.points[road.points.len() - 1].at.xz();
            let edge = place(1048.0, 1048.0);
            assert!(
                last.x == edge.x || last.y == edge.y,
                "{name} ends at {last}"
            );
            for point in &road.points[road.points.len() - 12..] {
                let at = map
                    .road_surface
                    .at(point.at.xz().min(place(1047.7, 1047.7)));
                assert_ne!(at.kind, RoadKind::None, "{name} at {}", point.at);
                assert_eq!(at.broken, 0.0, "{name} at {}", point.at);
            }
        }

        // The two town lanes are tracks, joined to their streets with no
        // break-up at the join.
        for (name, join) in [
            ("west_lane", place(40.0, -267.0)),
            ("garden_lane", place(130.0, -176.0)),
        ] {
            let lane = map.roads.named(name).unwrap();
            assert_eq!(lane.class, RoadClass::Track);
            assert_eq!(lane.points[0].at.xz(), join);
            let (a, b) = (lane.points[20].at.xz(), lane.points[21].at.xz());
            let across = (b - a).normalize().perp();
            let strip = map.road_surface.at(a + across * WHEEL_OFFSET);
            assert_eq!(strip.kind, RoadKind::Dirt, "{name}");
            assert!(
                strip.strip() > 0.9 && strip.broken == 0.0,
                "{name}: {strip:?}"
            );
            assert_eq!(strip.surface(0.0), Some(Surface::Gravel));
            let street = map.road_surface.at(join);
            assert!(
                street.sealed() && street.broken == 0.0,
                "{name}: {street:?}"
            );
        }

        // Along the Kalynivka track: bare in the wheel strips, not between.
        let track = map.roads.named("kalynivka_track").unwrap();
        let (a, b) = (track.points[300].at.xz(), track.points[301].at.xz());
        let across = (b - a).normalize().perp();
        let strip = map.road_surface.at(a + across * WHEEL_OFFSET);
        assert_eq!(strip.kind, RoadKind::Dirt);
        assert!(strip.strip() > 0.9, "{strip:?}");
        assert!(map.road_surface.at(a).strip() < 0.1);
        // The raster's half-metre texels blunt the ridge on the centre line.
        assert!((map.road_surface.at(a).centre_distance()).abs() < 0.35);
    }

    /// Handoff M2: the baked lines lie on the ground, within 3 cm, where a
    /// surface is laid.
    #[test]
    fn the_baked_lines_lie_on_the_terrain() {
        let (map, heightmap) = slice01();
        let mut checked = 0;
        for road in map.roads.iter() {
            for point in road.points.iter().filter(|point| !point.gap) {
                let y = heightmap.height_at(point.at.x, point.at.z);
                assert!(
                    (y - point.at.y).abs() <= 0.03,
                    "{} at {}: the ground is at {y} m",
                    road.name,
                    point.at
                );
                checked += 1;
            }
        }
        assert!(checked > 4500, "{checked} points");
    }
}
