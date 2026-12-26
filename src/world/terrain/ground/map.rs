/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground map: one RGBA texture over the whole terrain that decides what
//! grows where. The ground material and the grass both read it, so bare
//! patches in the grass line up with soil and mud underneath.
//!
//! Channels, all in [0, 1]:
//! - R, **coverage**: grass density, from full cover to bare ground.
//! - G, **wetness**: standing damp in hollows; mud where high.
//! - B, **trampled**: worn paths and flattened spots; blades lie down there.
//! - A, **dead**: share of dead blades, varying over tens of metres.
//!
//! Everything is deterministic from the seed, the heightmap and, on a map
//! made from data, its land use. The generated map (`test512`) has noise
//! alone decide; a data map has the land use decide what each place is and
//! noise only vary it (handoff M1's table, `class_cell`).

use std::sync::Arc;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use super::drifts::Drifts;

use super::super::{
    heightmap::Heightmap,
    surface::{self, Surface},
};
use crate::world::{
    grass::generation::hash::{pcg3d, unit},
    map::{LandClass, LandUse, MapDef, RoadAt, RoadKind, RoadSurface},
};

/// Ground map texels per metre.
pub const TEXELS_PER_METRE: f32 = 2.0;

/// What the ground map says about one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundCell {
    pub coverage: f32,
    pub wetness: f32,
    pub trampled: f32,
    pub dead: f32,
}

/// The generated map, kept on the CPU for placement and tests. Cheap to
/// clone: the texels are shared.
#[derive(Resource, Clone, Debug)]
pub struct GroundMap {
    /// Texels per side.
    side: usize,
    /// World XZ of the map's (0, 0) corner.
    origin: Vec2,
    /// Metres per texel.
    texel: f32,
    texels: Arc<[[u8; 4]]>,
    /// The map's roads, which say what the ground is where they run; none
    /// on the generated map.
    roads: Option<RoadSurface>,
}

/// Seed offsets of the noise layers, so each layer is independent.
mod layer {
    pub const PATCHES: u32 = 101;
    pub const FINE: u32 = 102;
    pub const PATHS: u32 = 103;
    pub const SPOTS: u32 = 104;
    pub const DEAD: u32 = 105;
    pub const DAMP: u32 = 106;
    pub const WARP: u32 = 107;
    pub const STRIPS: u32 = 108;
}

/// Width of a field's strips of fallow and stubble, metres. They run
/// along X.
const STRIP_WIDTH: f32 = 12.0;
/// Under a drift of tall seeding grass the dead share goes this far of
/// the way (`DRIFT_LEAN`) to `DRIFT_DEAD`.
const DRIFT_DEAD: f32 = 0.9;
const DRIFT_LEAN: f32 = 0.7;
/// How far the noise moves the boundary between two kinds of land, and
/// how far to either side of it they blend, metres: together a band of 2
/// to 4 m with no straight line in it.
const WARP_REACH: f32 = 2.2;
const BLEND_REACH: f32 = 1.4;
/// The grass stops this far short of water, metres: a blade standing in
/// the texel next to the river reads half of the river's cover.
const WATER_MARGIN: f32 = 0.75;

/// The noise layers of a map, and what they say at one place.
pub(super) struct Layers {
    patches: Fbm<Perlin>,
    fine: Fbm<Perlin>,
    paths: Perlin,
    spots: Fbm<Perlin>,
    dead: Fbm<Perlin>,
    damp: Fbm<Perlin>,
    warp: Perlin,
    drifts: Drifts,
    seed: u32,
}

/// What does not depend on the kind of land at one place.
struct Place {
    /// World XZ.
    at: Vec2,
    patches: f32,
    fine: f32,
    spots: f32,
    dead: f32,
    damp: f32,
    /// How much of a drift of tall seeding grass the place is, 0 to 1.
    drift: f32,
    /// Depth below the surrounding ground, metres.
    hollow: f32,
    /// 1 less the normal's Y.
    slope: f32,
    /// Height above the river's surface, metres.
    height: f32,
}

impl Layers {
    pub(super) fn new(seed: u32) -> Self {
        Self {
            patches: Fbm::<Perlin>::new(seed + layer::PATCHES)
                .set_octaves(4)
                .set_frequency(1.0 / 28.0)
                .set_persistence(0.5),
            fine: Fbm::<Perlin>::new(seed + layer::FINE)
                .set_octaves(3)
                .set_frequency(1.0 / 5.0)
                .set_persistence(0.55),
            paths: Perlin::new(seed + layer::PATHS),
            spots: Fbm::<Perlin>::new(seed + layer::SPOTS)
                .set_octaves(3)
                .set_frequency(1.0 / 9.0),
            dead: Fbm::<Perlin>::new(seed + layer::DEAD)
                .set_octaves(3)
                .set_frequency(1.0 / 45.0),
            damp: Fbm::<Perlin>::new(seed + layer::DAMP)
                .set_octaves(3)
                .set_frequency(1.0 / 12.0),
            warp: Perlin::new(seed + layer::WARP),
            drifts: Drifts::default(),
            seed,
        }
    }

    fn place(&self, heightmap: &Heightmap, hollows: &Hollows, x: f32, z: f32) -> Place {
        let p = [f64::from(x), f64::from(z)];
        Place {
            at: Vec2::new(x, z),
            patches: self.patches.get(p) as f32,
            fine: self.fine.get(p) as f32,
            spots: self.spots.get(p) as f32,
            dead: self.dead.get(p) as f32,
            damp: self.damp.get(p) as f32,
            drift: self.drifts.at(Vec2::new(x, z)),
            hollow: hollows.depth_at(heightmap, x, z),
            slope: 1.0 - heightmap.normal_at(x, z).y,
            height: heightmap.height_at(x, z),
        }
    }

    /// The generated map's texel: noise decides everything, winding
    /// desire paths included. Nothing here may change: `test512` is the
    /// ground the test scenes and the films were made on.
    fn generated(&self, place: &Place) -> [f32; 4] {
        let p = [f64::from(place.at.x), f64::from(place.at.y)];
        // Damp ground collects in hollows deeper than ~15 cm below
        // the surrounding 25 m; noise breaks up the edges.
        let wetness =
            (smoothstep(0.15, 0.9, place.hollow) + 0.35 * place.damp + 0.1).clamp(0.0, 1.0);

        // Winding desire paths along a noise contour, 0.5 to 2 m wide
        // with soft, uneven edges, plus scattered trampled spots.
        let contour = self.paths.get([p[0] / 70.0, p[1] / 70.0]).abs() as f32;
        let width = 0.008 + 0.012 * (0.5 + 0.5 * self.fine.get([p[0] * 0.3, p[1] * 0.3]) as f32);
        let path = 1.0 - smoothstep(width, width + 0.03, contour);
        let spot = smoothstep(0.45, 0.7, place.spots);
        let trampled = path.max(0.6 * spot);

        let cover = 0.85 + 1.5 * place.patches + 0.25 * place.fine
            - 1.3 * smoothstep(0.45, 0.95, wetness)
            - 0.4 * path
            - 4.0 * place.slope;
        let dead = (0.5 + 0.55 * place.dead + 0.2 * trampled).clamp(0.12, 0.92);
        [cover.clamp(0.0, 1.0), wetness, trampled, dead]
    }

    /// What one kind of land is at a place: coverage, wetness, trampled
    /// and dead share, each 0 to 1 (handoff M1's table).
    fn class_cell(&self, class: LandClass, place: &Place) -> [f32; 4] {
        // The noises as shares, 0 to 1.
        let share = |noise: f32, gain: f32| (0.5 + gain * noise).clamp(0.0, 1.0);
        let lerp = |range: (f32, f32), t: f32| range.0 + (range.1 - range.0) * t;
        let patch = share(place.patches, 0.9);
        let low = 0.08 + 0.1 * share(place.damp, 0.8);
        let hollows =
            (smoothstep(0.15, 0.9, place.hollow) + 0.35 * place.damp + 0.1).clamp(0.0, 1.0);
        let dead = (0.5 + 0.55 * place.dead).clamp(0.12, 0.92);
        // Under a drift of tall seeding grass the sward is straw: the
        // dead share leans to `DRIFT_DEAD`, by as much as the land has
        // of the tall grass (handoff M4).
        let straw = |dead: f32, share: f32| {
            dead + (DRIFT_DEAD - dead).max(0.0) * DRIFT_LEAN * share * place.drift
        };
        // How near the water's level the ground lies, 1 at it.
        let lowness = |over: f32| 1.0 - smoothstep(0.0, over, place.height);
        match class {
            // Abandoned pasture, as the generated map has it, less its
            // invented paths: only scattered trodden spots.
            LandClass::Meadow => {
                let trampled = 0.6 * smoothstep(0.45, 0.7, place.spots);
                let cover = 0.85 + 1.5 * place.patches + 0.25 * place.fine
                    - 1.3 * smoothstep(0.45, 0.95, hollows)
                    - 4.0 * place.slope;
                [
                    cover.clamp(0.0, 1.0),
                    hollows,
                    trampled,
                    straw(dead + 0.2 * trampled, 1.0),
                ]
            }
            // Needle litter: thin grass even before the crowns' shade.
            LandClass::PineForest => [lerp((0.25, 0.5), patch), low, 0.0, dead + 0.1],
            // Leaf litter.
            LandClass::MixedForest => [lerp((0.4, 0.7), patch), hollows, 0.0, dead],
            // Fallow and stubble in strips, mostly dead.
            LandClass::Field => {
                let strip = (place.at.y / STRIP_WIDTH).floor() as i32 as u32;
                let lot = unit(pcg3d([strip, layer::STRIPS, self.seed])[0]);
                let cover = (lerp((0.5, 0.8), lot) + 0.05 * place.fine).clamp(0.5, 0.8);
                [cover, low, 0.0, (0.8 + 0.12 * place.dead).clamp(0.65, 0.92)]
            }
            // Yards and verges, worn between the houses.
            LandClass::Town | LandClass::Village => {
                let cover = lerp((0.3, 0.7), share(place.patches + 0.5 * place.fine, 0.8));
                [cover, low, lerp((0.3, 0.8), share(place.spots, 1.2)), dead]
            }
            // Sedge ground, mud where it lies lowest.
            LandClass::WetMeadow => {
                let deep = lowness(1.6).max(smoothstep(0.1, 0.6, place.hollow));
                let wet = lerp((0.5, 0.85), (deep + 0.3 * place.damp).clamp(0.0, 1.0));
                [
                    0.9 - 0.75 * smoothstep(0.76, 0.84, wet),
                    wet,
                    0.0,
                    straw(dead, 0.5),
                ]
            }
            // The banks: reed, willow, alder.
            LandClass::Riparian => {
                let wet = lerp(
                    (0.6, 0.9),
                    (lowness(1.0) + 0.3 * place.damp).clamp(0.0, 1.0),
                );
                [0.6, wet, 0.0, straw(dead, 0.6)]
            }
            // The bed.
            LandClass::River | LandClass::Brook => [0.0, 1.0, 0.0, 0.5],
            // Bare sand, wet at the water.
            LandClass::Sandbar => [
                0.1 * patch,
                lerp((0.5, 0.1), smoothstep(0.0, 0.6, place.height)),
                0.0,
                dead,
            ],
            // Worn hard ground.
            LandClass::Yard => [0.2 * patch, low, 0.9, dead],
        }
    }

    /// The kinds of land round a place, as shares that add up to one: the
    /// classes blended over a few metres across a boundary that noise has
    /// bent. A field's edge is left as the data has it, straight.
    pub(super) fn class_weights(&self, land: &LandUse, at: Vec2) -> [f32; LandClass::ALL.len()] {
        let here = land.class_at(at);
        let mut weights = [0.0f32; LandClass::ALL.len()];
        if here == LandClass::Field {
            weights[here as usize] = 1.0;
            return weights;
        }
        let p = [f64::from(at.x) / 9.0, f64::from(at.y) / 9.0];
        let warp = Vec2::new(
            self.warp.get(p) as f32,
            self.warp.get([p[0] + 31.7, p[1] - 17.3]) as f32,
        ) * (2.0 * WARP_REACH);
        // Seldom more than `WARP_REACH`; never much more.
        let warp = warp.clamp(
            Vec2::splat(-1.5 * WARP_REACH),
            Vec2::splat(1.5 * WARP_REACH),
        );
        let centre = at + warp;
        for tap in [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            // Seen from outside, a field ends where the data says.
            let class = match land.class_at(centre + tap * BLEND_REACH) {
                LandClass::Field => here,
                class => class,
            };
            weights[class as usize] += 0.2;
        }
        weights
    }

    /// A data map's texel: the kinds of land round the place, each as
    /// `class_cell` has it, blended by `class_weights`; and no grass
    /// stands in water or within reach of it.
    fn land_cell(&self, land: &LandUse, place: &Place) -> [f32; 4] {
        let here = land.class_at(place.at);
        let weights = self.class_weights(land, place.at);
        let mut cell = [0.0f32; 4];
        for (class, weight) in LandClass::ALL.iter().zip(weights) {
            if weight > 0.0 {
                let of_class = self.class_cell(*class, place);
                for (sum, value) in cell.iter_mut().zip(of_class) {
                    *sum += weight * value;
                }
            }
        }
        let corners = [
            Vec2::ZERO,
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, -1.0),
            Vec2::new(-1.0, 1.0),
            Vec2::new(-1.0, -1.0),
        ];
        if corners
            .iter()
            .any(|corner| land.class_at(place.at + *corner * WATER_MARGIN).is_water())
        {
            cell[0] = 0.0;
        }
        if here.is_water() {
            cell = self.class_cell(here, place);
        }
        cell[3] = cell[3].clamp(0.12, 0.92);
        cell
    }
}

/// The grass of a track's crown, between its wheel strips: thin, at most
/// this coverage.
const CROWN_COVER: f32 = 0.4;
/// The grass is back to what the land gives it this far outside a road's
/// shoulder, metres.
const VERGE: f32 = 1.0;
/// The same beside a track or a footpath, from its own edge.
const TRACK_VERGE: f32 = 0.5;

/// A texel of the land where a road runs over it or beside it. Nothing
/// grows on asphalt, on a gravel shoulder or in a wheel strip; a track's
/// crown keeps thin grass; and the strips of tracks and footpaths are
/// trodden bare. Wetness and the dead share stay the land's.
fn road_cell(cell: [f32; 4], map: &MapDef, at: Vec2) -> [f32; 4] {
    // Beyond a paved road's shoulder; beyond a track's or a path's own
    // edge, whose margin is grass already.
    let beyond = map.roads.clearance(at, |road| {
        if road.class.paved() {
            0.0
        } else {
            -road.shoulder
        }
    });
    if beyond >= VERGE {
        return cell;
    }
    let road = map.road_surface.at(at);
    let strip = road.strip();
    let on = road.inside > 0.0 || road.shoulder > 0.5;
    let (cover, verge) = match road.kind {
        // Under the deck and where no surface is laid the land is as it was.
        RoadKind::None | RoadKind::Bridge => return cell,
        RoadKind::AsphaltMain | RoadKind::AsphaltStreet => (if on { 0.0 } else { cell[0] }, VERGE),
        RoadKind::Dirt | RoadKind::Sand => {
            let crown = if road.inside > 0.0 {
                cell[0].min(CROWN_COVER) * (1.0 - strip)
            } else {
                cell[0]
            };
            (crown, TRACK_VERGE)
        }
        RoadKind::Footpath => (cell[0] * (1.0 - strip), TRACK_VERGE),
    };
    // Where the road has broken up towards its end the land's grass is
    // back; outside it the verge grows back within a stride or two.
    let cover = cover + (cell[0] - cover) * road.broken;
    let back = smoothstep(0.0, verge, beyond);
    [
        cover * (1.0 - back) + cell[0] * back,
        cell[1],
        cell[2].max(strip),
        cell[3],
    ]
}

/// Fills a square of `side` rows of `side` values, row by row with
/// `fill(row, values)`, the rows shared out over the machine's threads.
/// The caller waits for it; the work is done off its thread.
pub(super) fn fill_rows<T: Send>(
    values: &mut [T],
    side: usize,
    fill: impl Fn(usize, &mut [T]) + Sync,
) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let rows_each = side.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (band, rows) in values.chunks_mut(rows_each * side).enumerate() {
            let fill = &fill;
            scope.spawn(move || {
                for (i, row) in rows.chunks_mut(side).enumerate() {
                    fill(band * rows_each + i, row);
                }
            });
        }
    });
}

impl GroundMap {
    /// Generates the map over the heightmap's square: from noise alone,
    /// or, given a map made from data, from its land use.
    pub fn generate(heightmap: &Heightmap, seed: u32, map: Option<&MapDef>) -> Self {
        let size = heightmap.size();
        let side = (size * TEXELS_PER_METRE) as usize;
        let texel = size / side as f32;
        let origin = heightmap.origin();
        let layers = Layers::new(seed);
        let hollows = Hollows::new(heightmap);

        let mut texels = vec![[0u8; 4]; side * side];
        fill_rows(&mut texels, side, |row, out| {
            let z = origin.y + (row as f32 + 0.5) * texel;
            for (col, out) in out.iter_mut().enumerate() {
                let x = origin.x + (col as f32 + 0.5) * texel;
                let place = layers.place(heightmap, &hollows, x, z);
                let cell = match map {
                    Some(map) => road_cell(
                        layers.land_cell(&map.land_use, &place),
                        map,
                        Vec2::new(x, z),
                    ),
                    None => layers.generated(&place),
                };
                *out = cell.map(unorm8);
            }
        });
        Self {
            side,
            origin,
            texel,
            texels: texels.into(),
            roads: map.map(|map| map.road_surface.clone()),
        }
    }

    /// The same map with a map's roads laid on it (a map read from the
    /// cache has its texels only).
    pub(super) fn with_roads(mut self, map: Option<&MapDef>) -> Self {
        self.roads = map.map(|map| map.road_surface.clone());
        self
    }

    /// What the map's road raster says at world XZ; nothing on the
    /// generated map.
    pub fn road_at(&self, x: f32, z: f32) -> RoadAt {
        self.roads
            .as_ref()
            .map_or_else(RoadAt::default, |roads| roads.at(Vec2::new(x, z)))
    }

    /// What a foot or a tyre is on at world XZ: what the road says where
    /// one runs, and otherwise what the ground map's cell makes it.
    pub fn surface_at(&self, x: f32, z: f32) -> Surface {
        let cell = self.cell_at(x, z);
        self.roads
            .as_ref()
            .and_then(|roads| roads.at(Vec2::new(x, z)).surface(cell.wetness))
            .unwrap_or_else(|| surface::of_cell(cell))
    }

    /// A map from its stored texels (`super::cache`).
    pub(super) fn from_texels(heightmap: &Heightmap, texels: Vec<[u8; 4]>) -> Option<Self> {
        let size = heightmap.size();
        let side = (size * TEXELS_PER_METRE) as usize;
        (texels.len() == side * side).then(|| Self {
            side,
            origin: heightmap.origin(),
            texel: size / side as f32,
            texels: texels.into(),
            roads: None,
        })
    }

    /// The texels, row by row, for storing.
    pub(super) fn texels(&self) -> &[[u8; 4]] {
        &self.texels
    }

    /// Texels per side.
    pub fn side(&self) -> usize {
        self.side
    }

    /// World XZ of the map's (0, 0) corner.
    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    /// Edge length of the covered square, metres.
    pub fn size(&self) -> f32 {
        self.side as f32 * self.texel
    }

    /// The texel containing world XZ (clamped to the map).
    pub fn cell_at(&self, x: f32, z: f32) -> GroundCell {
        let last = self.side as f32 - 1.0;
        let col = ((x - self.origin.x) / self.texel).clamp(0.0, last) as usize;
        let row = ((z - self.origin.y) / self.texel).clamp(0.0, last) as usize;
        let [r, g, b, a] = self.texels[row * self.side + col];
        GroundCell {
            coverage: f32::from(r) / 255.0,
            wetness: f32::from(g) / 255.0,
            trampled: f32::from(b) / 255.0,
            dead: f32::from(a) / 255.0,
        }
    }

    /// Thins the grass under crowns: each is a centre, a radius in metres
    /// and the share of the cover it takes at its middle. Where crowns
    /// overlap the darkest one counts.
    pub fn shade(&mut self, crowns: impl Iterator<Item = (Vec2, f32, f32)>) {
        let mut texels = self.texels.to_vec();
        let mut shade = vec![0.0f32; texels.len()];
        let last = self.side as f32 - 1.0;
        for (centre, radius, strength) in crowns {
            let texel = |v: f32, origin: f32| ((v - origin) / self.texel).clamp(0.0, last) as usize;
            let (c0, c1) = (
                texel(centre.x - radius, self.origin.x),
                texel(centre.x + radius, self.origin.x),
            );
            let (r0, r1) = (
                texel(centre.y - radius, self.origin.y),
                texel(centre.y + radius, self.origin.y),
            );
            for row in r0..=r1 {
                for col in c0..=c1 {
                    let at = self.origin + (Vec2::new(col as f32, row as f32) + 0.5) * self.texel;
                    let under = 1.0 - smoothstep(0.45 * radius, radius, at.distance(centre));
                    let cell = &mut shade[row * self.side + col];
                    *cell = cell.max(strength * under);
                }
            }
        }
        for (texel, shade) in texels.iter_mut().zip(shade) {
            texel[0] = unorm8(f32::from(texel[0]) / 255.0 * (1.0 - shade));
        }
        self.texels = texels.into();
    }

    /// All cells, row by row.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "CPU access for tests; the grass reads the map on the GPU"
        )
    )]
    pub fn cells(&self) -> impl Iterator<Item = GroundCell> + '_ {
        (0..self.texels.len()).map(|i| {
            let [r, g, b, a] = self.texels[i];
            GroundCell {
                coverage: f32::from(r) / 255.0,
                wetness: f32::from(g) / 255.0,
                trampled: f32::from(b) / 255.0,
                dead: f32::from(a) / 255.0,
            }
        })
    }

    /// The map as a linear RGBA8 texture with a box-filtered mip chain,
    /// sampled bilinearly and clamped at the edges.
    pub fn to_image(&self) -> Image {
        map_image(&self.texels, self.side)
    }
}

/// A square of RGBA8 texels as a linear texture with a box-filtered mip
/// chain, sampled bilinearly and clamped at the edges.
pub(in crate::world::terrain) fn map_image(texels: &[[u8; 4]], side: usize) -> Image {
    let mut data: Vec<u8> = texels.iter().flatten().copied().collect();
    let mut level = texels.to_vec();
    let mut level_side = side;
    let mut levels = 1;
    while level_side > 1 {
        level = downsample(&level, level_side);
        level_side /= 2;
        data.extend(level.iter().flatten());
        levels += 1;
    }
    // `Image::new` takes one level only; the chain follows level 0.
    let mut image = Image::new_uninit(
        Extent3d {
            width: side as u32,
            height: side as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

/// Depth of local depressions: how far the ground lies below the mean height
/// of the surrounding ~25 m, from a box-blurred copy of the heightmap.
struct Hollows {
    blurred: Vec<f32>,
    side: usize,
}

impl Hollows {
    /// Box radius in samples, applied twice (a tent of ~25 m).
    const RADIUS: usize = 6;

    fn new(heightmap: &Heightmap) -> Self {
        let side = heightmap.side();
        let mut heights: Vec<f32> = (0..side * side)
            .map(|i| heightmap.sample(i % side, i / side))
            .collect();
        for _ in 0..2 {
            heights = box_blur(&heights, side, Self::RADIUS);
        }
        Self {
            blurred: heights,
            side,
        }
    }

    fn depth_at(&self, heightmap: &Heightmap, x: f32, z: f32) -> f32 {
        let origin = heightmap.origin();
        let last = (self.side - 1) as f32;
        let gx = ((x - origin.x) / heightmap.spacing()).clamp(0.0, last);
        let gz = ((z - origin.y) / heightmap.spacing()).clamp(0.0, last);
        let (c0, r0) = (gx.floor() as usize, gz.floor() as usize);
        let (c1, r1) = ((c0 + 1).min(self.side - 1), (r0 + 1).min(self.side - 1));
        let (fx, fz) = (gx - c0 as f32, gz - r0 as f32);
        let at = |c: usize, r: usize| self.blurred[r * self.side + c];
        let mean = (at(c0, r0) * (1.0 - fx) + at(c1, r0) * fx) * (1.0 - fz)
            + (at(c0, r1) * (1.0 - fx) + at(c1, r1) * fx) * fz;
        (mean - heightmap.height_at(x, z)).max(0.0)
    }
}

/// Separable box blur with clamped edges.
fn box_blur(values: &[f32], side: usize, radius: usize) -> Vec<f32> {
    let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![0.0; src.len()];
        for line in 0..side {
            for i in 0..side {
                let lo = i.saturating_sub(radius);
                let hi = (i + radius).min(side - 1);
                let sum: f32 = (lo..=hi)
                    .map(|j| {
                        if horizontal {
                            src[line * side + j]
                        } else {
                            src[j * side + line]
                        }
                    })
                    .sum();
                let index = if horizontal {
                    line * side + i
                } else {
                    i * side + line
                };
                out[index] = sum / (hi - lo + 1) as f32;
            }
        }
        out
    };
    pass(&pass(values, true), false)
}

/// Halves a square RGBA8 level with a 2×2 box filter.
fn downsample(level: &[[u8; 4]], side: usize) -> Vec<[u8; 4]> {
    let half = (side / 2).max(1);
    let mut out = Vec::with_capacity(half * half);
    for row in 0..half {
        for col in 0..half {
            let mut sum = [0u32; 4];
            for (dr, dc) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let r = (row * 2 + dr).min(side - 1);
                let c = (col * 2 + dc).min(side - 1);
                for (s, v) in sum.iter_mut().zip(level[r * side + c]) {
                    *s += u32::from(v);
                }
            }
            out.push(sum.map(|s| ((s + 2) / 4) as u8));
        }
    }
    out
}

fn unorm8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::OnceLock;

    use super::*;
    use crate::world::{
        map::{WHEEL_OFFSET, tests::slice01},
        terrain::ground::GROUND_SEED,
    };

    /// The first slice's ground map, generated once for every test that
    /// wants it.
    pub fn slice01_ground() -> &'static GroundMap {
        static MAP: OnceLock<GroundMap> = OnceLock::new();
        MAP.get_or_init(|| {
            let (map, heightmap) = slice01();
            let start = std::time::Instant::now();
            let ground = GroundMap::generate(heightmap, GROUND_SEED, Some(map));
            println!(
                "slice01 ground map ({0} x {0}) generated in {1:?}",
                ground.side,
                start.elapsed()
            );
            ground
        })
    }

    /// Whether a place is beyond the reach of every road: these tests
    /// are about the land as the roads found it.
    fn off_the_roads(map: &MapDef, at: Vec2) -> bool {
        map.roads.clearance(at, |_| 0.0) > VERGE + 1.0
    }

    /// The lowest, the mean and the highest of each channel over the
    /// texels of one kind of land that have nothing else within 8 m, which
    /// is farther than the blend at a boundary reaches (every 7th texel
    /// each way), and no road.
    fn inside(class: LandClass) -> [(f32, f32, f32); 4] {
        let (map, _) = slice01();
        let ground = slice01_ground();
        let mut stats = [(f32::MAX, 0.0f32, f32::MIN); 4];
        let mut count = 0;
        for row in (0..ground.side).step_by(7) {
            for col in (0..ground.side).step_by(7) {
                let at = ground.origin + (Vec2::new(col as f32, row as f32) + 0.5) * ground.texel;
                let alone = (-2..=2).all(|dz| {
                    (-2..=2).all(|dx| {
                        let near = at + Vec2::new(dx as f32, dz as f32) * 4.0;
                        map.land_use.class_at(near) == class
                    })
                });
                if !alone || !off_the_roads(map, at) {
                    continue;
                }
                count += 1;
                let cell = ground.cell_at(at.x, at.y);
                let values = [cell.coverage, cell.wetness, cell.trampled, cell.dead];
                for (stat, value) in stats.iter_mut().zip(values) {
                    *stat = (stat.0.min(value), stat.1 + value, stat.2.max(value));
                }
            }
        }
        assert!(count > 20, "{class:?}: only {count} texels well inside it");
        let stats = stats.map(|(low, sum, high)| (low, sum / count as f32, high));
        println!(
            "{class:?} ({count}): coverage {:.2?}, wetness {:.2?}, trampled {:.2?}, dead {:.2?}",
            stats[0], stats[1], stats[2], stats[3]
        );
        stats
    }

    /// Whether every value of a channel lies in a range, to a texel's
    /// rounding.
    fn within(stat: (f32, f32, f32), low: f32, high: f32) -> bool {
        stat.0 >= low - 0.003 && stat.2 <= high + 0.003
    }

    /// Handoff M1's table, kind by kind.
    #[test]
    fn land_use_decides_the_ground() {
        let [cover, wet, trampled, _] = inside(LandClass::PineForest);
        assert!(within(cover, 0.25, 0.5) && within(wet, 0.0, 0.2) && within(trampled, 0.0, 0.0));
        let [cover, _, trampled, _] = inside(LandClass::MixedForest);
        assert!(within(cover, 0.4, 0.7) && within(trampled, 0.0, 0.0));
        let [cover, wet, trampled, dead] = inside(LandClass::Field);
        assert!(within(cover, 0.5, 0.8) && within(wet, 0.0, 0.2) && within(trampled, 0.0, 0.0));
        assert!(dead.0 >= 0.64, "a field is mostly dead: {dead:?}");
        for class in [LandClass::Town, LandClass::Village] {
            let [cover, wet, trampled, _] = inside(class);
            assert!(within(cover, 0.3, 0.7) && within(wet, 0.0, 0.2));
            assert!(within(trampled, 0.3, 0.8));
        }
        let [cover, wet, trampled, _] = inside(LandClass::WetMeadow);
        assert!(within(cover, 0.0, 0.9) && cover.1 > 0.5, "{cover:?}");
        assert!(within(wet, 0.5, 0.85) && within(trampled, 0.0, 0.0));
        let [cover, wet, trampled, _] = inside(LandClass::River);
        assert!(within(cover, 0.0, 0.0) && within(wet, 1.0, 1.0) && within(trampled, 0.0, 0.0));
        // The sandbars are narrower than the blend at their edges: the
        // kind itself is checked. Bare, and wettest at the water.
        let layers = Layers::new(GROUND_SEED);
        let (_, heightmap) = slice01();
        let hollows = Hollows::new(heightmap);
        let mut place = layers.place(heightmap, &hollows, 0.0, 0.0);
        for (height, wet) in [(0.0, 0.5), (0.3, 0.3), (2.0, 0.1)] {
            place.height = height;
            let [cover, wetness, trampled, _] = layers.class_cell(LandClass::Sandbar, &place);
            assert!((0.0..=0.1).contains(&cover) && trampled == 0.0);
            assert!((wetness - wet).abs() < 1e-4, "{wetness} at {height} m");
        }
        let [cover, _, trampled, _] = inside(LandClass::Yard);
        assert!(within(cover, 0.0, 0.2) && within(trampled, 0.9, 0.9));
        // The open meadow is the generated map's pasture: mostly covered.
        let [cover, _, trampled, _] = inside(LandClass::Meadow);
        assert!(
            cover.1 > 0.6 && trampled.2 <= 0.61,
            "{cover:?} {trampled:?}"
        );
    }

    /// No grass in the river or the brook, nor within reach of the texel
    /// filter beside them; a field's own texels are never
    /// blended with what lies beside it, so its edge stays straight.
    #[test]
    fn no_grass_in_water_and_fields_end_straight() {
        let (map, _) = slice01();
        let ground = slice01_ground();
        let (mut water, mut field) = (0, 0);
        for row in 0..ground.side {
            for col in 0..ground.side {
                let at = ground.origin + (Vec2::new(col as f32, row as f32) + 0.5) * ground.texel;
                let cell = ground.cell_at(at.x, at.y);
                match map.land_use.class_at(at) {
                    LandClass::River | LandClass::Brook => {
                        water += 1;
                        assert_eq!(cell.coverage, 0.0, "grass in the water at {at}");
                        // Nor in the texels a blade at the bank reads.
                        for d in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                            let beside = at + d * ground.texel;
                            assert_eq!(ground.cell_at(beside.x, beside.y).coverage, 0.0);
                        }
                    }
                    LandClass::Field if off_the_roads(map, at) => {
                        field += 1;
                        assert!(
                            (0.497..=0.803).contains(&cell.coverage) && cell.trampled == 0.0,
                            "a field blended at its edge, at {at}"
                        );
                    }
                    _ => {}
                }
            }
        }
        assert!(water > 100_000 && field > 100_000);
    }

    fn map() -> GroundMap {
        let heightmap = Heightmap::test512();
        GroundMap::generate(&heightmap, 7, None)
    }

    #[test]
    fn mostly_covered_with_thin_and_bare_patches() {
        let map = map();
        let n = map.cells().count() as f32;
        let share =
            |f: &dyn Fn(&GroundCell) -> bool| map.cells().filter(|c| f(c)).count() as f32 / n;
        let dense = share(&|c| c.coverage > 0.7);
        let bare = share(&|c| c.coverage < 0.15);
        let thin = 1.0 - dense - bare;
        assert!((0.5..0.8).contains(&dense), "dense {dense}");
        assert!((0.12..0.4).contains(&thin), "thin {thin}");
        assert!((0.04..0.2).contains(&bare), "bare {bare}");
    }

    #[test]
    fn mud_is_bare() {
        let map = map();
        let wet: Vec<_> = map.cells().filter(|c| c.wetness > 0.9).collect();
        assert!(!wet.is_empty(), "no wet ground at all");
        let mean = wet.iter().map(|c| c.coverage).sum::<f32>() / wet.len() as f32;
        assert!(mean < 0.25, "grass in mud: mean coverage {mean}");
    }

    #[test]
    fn paths_exist_and_dead_share_varies() {
        let map = map();
        let n = map.cells().count() as f32;
        let paths = map.cells().filter(|c| c.trampled > 0.8).count() as f32 / n;
        assert!((0.01..0.12).contains(&paths), "paths {paths}");
        let (lo, hi) = map.cells().fold((1.0f32, 0.0f32), |(lo, hi), c| {
            (lo.min(c.dead), hi.max(c.dead))
        });
        assert!(lo < 0.3 && hi > 0.7, "dead share {lo}..{hi}");
    }

    /// Handoff M2: Plant Road is tarmac on its centre line at ten places
    /// and never 6 m to either side of it, where its shoulder has ended.
    #[test]
    fn plant_road_is_tarmac_and_its_verge_is_not() {
        let (map, _) = slice01();
        let ground = slice01_ground();
        let road = map.roads.named("plant_road_south").unwrap();
        let step = road.points.len() / 11;
        let mut places = 0;
        for i in (step..road.points.len() - 1).step_by(step).take(10) {
            let (a, b) = (road.points[i].at.xz(), road.points[i + 1].at.xz());
            assert!(!road.points[i].gap, "{a} is in a gap");
            let across = (b - a).normalize().perp();
            assert_eq!(ground.surface_at(a.x, a.y), Surface::Tarmac, "at {a}");
            for side in [-6.0, 6.0] {
                let beside = a + across * side;
                assert_ne!(
                    ground.surface_at(beside.x, beside.y),
                    Surface::Tarmac,
                    "{beside}, beside {a}"
                );
            }
            places += 1;
        }
        assert_eq!(places, 10);
        // A dirt track is gravel or mud, a footpath's strip gravel.
        let track = map.roads.named("kalynivka_track").unwrap().points[300].at;
        let across = Vec2::new(WHEEL_OFFSET, 0.0);
        assert!(matches!(
            ground.surface_at(track.x + across.x, track.z),
            Surface::Gravel | Surface::Mud
        ));
    }

    /// Handoff M2: nothing grows on asphalt or in a wheel strip, a track's
    /// crown keeps thin grass, the strips are trodden, and the verge is
    /// the land's again a metre outside the shoulder.
    #[test]
    fn the_ground_follows_the_roads() {
        let (map, _) = slice01();
        let ground = slice01_ground();
        let cell = |at: Vec2| ground.cell_at(at.x, at.y);
        // Plant Road south of the town: its asphalt and its shoulder.
        for x in [297.0, 300.0, 303.0, 304.5] {
            assert_eq!(
                cell(map.place(Vec2::new(x, -200.0))).coverage,
                0.0,
                "x = {x}"
            );
        }
        // Along the Kalynivka track.
        let track = map.roads.named("kalynivka_track").unwrap();
        let (mut strips, mut crowns) = (0, 0);
        for pair in track.points.windows(2).step_by(5) {
            if pair[0].gap || pair[1].gap {
                continue;
            }
            let (a, b) = (pair[0].at.xz(), pair[1].at.xz());
            let across = (b - a).normalize().perp();
            // The middle of the texel under the wheel, which is the place
            // the cell was made for: a strip is no wider than a texel.
            let wheel = a + across * WHEEL_OFFSET;
            let wheel = ground.origin
                + (((wheel - ground.origin) / ground.texel).floor() + 0.5) * ground.texel;
            let strip = cell(wheel);
            let crown = cell(a);
            if map.road_surface.at(wheel).strip() > 0.9 {
                strips += 1;
                assert!(
                    strip.coverage < 0.08 && strip.trampled > 0.85,
                    "{a}: {strip:?}"
                );
            }
            if map.road_surface.at(a).kind == RoadKind::Dirt {
                crowns += 1;
                assert!(crown.coverage <= CROWN_COVER + 0.02, "{a}: {crown:?}");
            }
        }
        assert!(
            strips > 50 && crowns > 50,
            "{strips} strips, {crowns} crowns"
        );
    }

    #[test]
    fn deterministic_and_mipmapped() {
        let a = map();
        let b = map();
        assert_eq!(a.texels, b.texels);
        // Rows filled by many threads come out as rows filled by one.
        let image = a.to_image();
        assert_eq!(image.texture_descriptor.mip_level_count, 11);
        let expected: usize = (0..11).map(|l| (1024usize >> l).pow(2) * 4).sum();
        assert_eq!(image.data.as_ref().map(Vec::len), Some(expected));
    }
}
