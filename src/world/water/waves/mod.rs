/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The river's surface as moving water, round the camera: a window of
//! shallow water ([`solver`]) that the river's own current runs through
//! and that whatever wades, drives or falls into the river disturbs.
//!
//! The window is [`SIDE`] cells of [`CELL`] metres, laid over the river's
//! bed where the camera is and moved with it in steps of [`SNAP`] cells,
//! what is still inside it kept. It sleeps while the camera is away from
//! the river. The brook is too small for it and is left as it was.
//!
//! What the surface is drawn from is the [`WaveMap`]: for every cell how
//! far the water stands over where it has stood of late (so the slow
//! heave the current gives a window on an uneven bed is not drawn, only
//! what moves), its slope, and its foam. `surface.wesl` lifts the near
//! mesh by it, tilts the light by it and whitens the foam.

pub mod solver;

use avian3d::prelude::{ColliderAabb, ColliderOf, LinearVelocity};
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use self::solver::{DRY, Grid, WALL};
use super::{
    data::{Water, WaterBody},
    shore::half,
    surface::{WaterMaterial, WaterMaterialHandle},
    under::WaterSound,
};
use crate::render::MainCamera;

/// Cells along an edge of the window, and the edge of a cell, metres.
pub const SIDE: usize = 128;
pub const CELL: f32 = 0.3;
/// The window moves in steps of this many cells.
const SNAP: i32 = 8;
/// The solver's step, seconds, and the most steps taken in a frame.
const STEP: f32 = 1.0 / 60.0;
const MOST_STEPS: u32 = 2;
/// The window wakes when the river's bank is this near the camera, metres.
const WAKE: f32 = 25.0;
/// How long the surface takes to forget where it stood, seconds.
const FORGET: f32 = 4.0;
/// How firmly a body drags the water round it along, 1/s, and how much
/// of its speed down a body falling into the water throws outward.
const GRIP: f32 = 8.0;
const SPLASH: f32 = 0.12;

/// The texture the surface is drawn from (R height, G foam, BA slope).
#[derive(Resource, Clone, Debug)]
pub struct WaveMap(pub Handle<Image>);

/// The window of moving water.
#[derive(Resource)]
pub struct Waves {
    grid: Grid,
    /// The window's corner, in cells of the world.
    origin: IVec2,
    /// Where each cell's surface has stood of late, metres.
    slow: Vec<f32>,
    awake: bool,
    /// Time not yet stepped, seconds.
    owed: f32,
}

impl Default for Waves {
    fn default() -> Self {
        Self {
            grid: Grid::new(SIDE, CELL, true),
            origin: IVec2::ZERO,
            slow: vec![0.0; SIDE * SIDE],
            awake: false,
            owed: 0.0,
        }
    }
}

/// An empty wave map.
pub fn image() -> Image {
    let mut image = Image::new(
        Extent3d {
            width: SIDE as u32,
            height: SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; SIDE * SIDE * 8],
        TextureFormat::Rgba16Float,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

impl Waves {
    /// The corner the window should have for a camera at world XZ.
    fn corner_for(eye: Vec2) -> IVec2 {
        let centre = (eye / CELL).floor().as_ivec2();
        (centre - IVec2::splat(SIDE as i32 / 2)).div_euclid(IVec2::splat(SNAP)) * SNAP
    }

    /// Lays the window with its corner at `origin`, keeping the water of
    /// the cells it already held (`keep`) and filling the rest with the
    /// river at rest.
    fn lay(&mut self, origin: IVec2, water: &Water, keep: bool) {
        let n = SIDE;
        let row = n + 1;
        let shift = origin - self.origin;
        let old = std::mem::replace(&mut self.grid, Grid::new(n, CELL, true));
        let old_slow = std::mem::replace(&mut self.slow, vec![0.0; n * n]);
        // Where a cell or a face of the new window was in the old one.
        let was = |x: usize, z: usize, wide: usize, deep: usize| {
            let (ox, oz) = (x as i32 + shift.x, z as i32 + shift.y);
            (keep && ox >= 0 && oz >= 0 && (ox as usize) < wide && (oz as usize) < deep)
                .then_some((ox as usize, oz as usize))
        };
        for z in 0..n {
            for x in 0..n {
                let i = z * n + x;
                if let Some((ox, oz)) = was(x, z, n, n) {
                    let o = oz * n + ox;
                    self.grid.bed[i] = old.bed[o];
                    self.grid.depth[i] = old.depth[o];
                    self.grid.foam[i] = old.foam[o];
                    self.slow[i] = old_slow[o];
                    continue;
                }
                let p = (origin.as_vec2() + Vec2::new(x as f32 + 0.5, z as f32 + 0.5)) * CELL;
                let bed = match water.at(p) {
                    Some(at) if at.body == WaterBody::River => -(at.depth),
                    _ => WALL,
                };
                self.grid.bed[i] = bed;
                self.grid.depth[i] = (-bed).max(0.0);
            }
        }
        let river = water.river();
        let wet = |grid: &Grid, x: i32, z: i32| {
            x >= 0
                && z >= 0
                && x < n as i32
                && z < n as i32
                && grid.depth[z as usize * n + x as usize] > DRY
        };
        for z in 0..n {
            for x in 0..=n {
                let f = z * row + x;
                if let Some((ox, oz)) = was(x, z, row, n) {
                    self.grid.u[f] = old.u[oz * row + ox];
                    self.grid.u_rest[f] = old.u_rest[oz * row + ox];
                    continue;
                }
                let (xi, zi) = (x as i32, z as i32);
                if wet(&self.grid, xi - 1, zi) || wet(&self.grid, xi, zi) {
                    let p = (origin.as_vec2() + Vec2::new(x as f32, z as f32 + 0.5)) * CELL;
                    let rest = river.map_or(0.0, |river| river.flow_at(p).x);
                    self.grid.u_rest[f] = rest;
                    self.grid.u[f] = rest;
                }
            }
        }
        for z in 0..=n {
            for x in 0..n {
                let f = z * n + x;
                if let Some((ox, oz)) = was(x, z, n, row) {
                    self.grid.w[f] = old.w[oz * n + ox];
                    self.grid.w_rest[f] = old.w_rest[oz * n + ox];
                    continue;
                }
                let (xi, zi) = (x as i32, z as i32);
                if wet(&self.grid, xi, zi - 1) || wet(&self.grid, xi, zi) {
                    let p = (origin.as_vec2() + Vec2::new(x as f32 + 0.5, z as f32)) * CELL;
                    let rest = river.map_or(0.0, |river| river.flow_at(p).y);
                    self.grid.w_rest[f] = rest;
                    self.grid.w[f] = rest;
                }
            }
        }
        self.origin = origin;
    }

    /// One step: the bodies in the water, then the water.
    fn step(&mut self, bodies: &[Body]) {
        for body in bodies {
            let at = body.at / CELL - self.origin.as_vec2();
            self.grid.disturb(
                at,
                body.radius / CELL,
                body.velocity,
                GRIP * STEP,
                SPLASH * body.falling,
            );
        }
        self.grid.step(STEP);
        let forget = STEP / FORGET;
        for (i, slow) in self.slow.iter_mut().enumerate() {
            if self.grid.depth[i] > DRY {
                *slow += (self.grid.bed[i] + self.grid.depth[i] - *slow) * forget;
            } else {
                *slow = 0.0;
            }
        }
    }

    /// How far a cell's surface stands over where it has stood of late.
    fn raised(&self, x: usize, z: usize) -> f32 {
        let i = z * SIDE + x;
        if self.grid.depth[i] > DRY {
            self.grid.bed[i] + self.grid.depth[i] - self.slow[i]
        } else {
            0.0
        }
    }

    /// The wave map's texels.
    fn texels(&self) -> Vec<u8> {
        let n = SIDE;
        let mut data = Vec::with_capacity(n * n * 8);
        for z in 0..n {
            for x in 0..n {
                let here = self.raised(x, z);
                let (west, east) = (
                    self.raised(x.saturating_sub(1), z),
                    self.raised((x + 1).min(n - 1), z),
                );
                let (north, south) = (
                    self.raised(x, z.saturating_sub(1)),
                    self.raised(x, (z + 1).min(n - 1)),
                );
                let slope = Vec2::new(east - west, south - north) / (2.0 * CELL);
                for value in [here, self.grid.foam[z * n + x], slope.x, slope.y] {
                    data.extend_from_slice(&half(value).to_le_bytes());
                }
            }
        }
        data
    }
}

/// Something in the water.
#[derive(Clone, Copy, Debug)]
struct Body {
    /// World XZ of its middle, metres, and half its width.
    at: Vec2,
    radius: f32,
    /// Its velocity over the ground, m/s, and how fast it is falling
    /// through the surface.
    velocity: Vec2,
    falling: f32,
}

#[expect(
    clippy::too_many_arguments,
    reason = "the water, what is in it and what it is drawn with"
)]
fn simulate(
    time: Res<Time>,
    water: Res<Water>,
    sound: Res<WaterSound>,
    map: Res<WaveMap>,
    handle: Res<WaterMaterialHandle>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    colliders: Query<(&ColliderAabb, &ColliderOf)>,
    velocities: Query<&LinearVelocity>,
    mut waves: ResMut<Waves>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    let (Ok(camera), Some(river)) = (camera.single(), water.river()) else {
        return;
    };
    let near = sound
        .river
        .is_some_and(|bank| bank.inside || bank.distance < WAKE);
    if !near {
        if waves.awake {
            waves.awake = false;
            if let Some(mut material) = materials.get_mut(&handle.0) {
                material.params.waves.w = 0.0;
            }
        }
        return;
    }
    let _span = crate::core::profile::span("world::water::waves");
    let corner = Waves::corner_for(camera.translation().xz());
    if !waves.awake || corner != waves.origin {
        let keep = waves.awake;
        waves.lay(corner, &water, keep);
        waves.awake = true;
    }

    // What stands, drives or falls in the water of the window.
    let level = river.level;
    let lo = waves.origin.as_vec2() * CELL;
    let hi = lo + Vec2::splat(SIDE as f32 * CELL);
    let bodies: Vec<Body> = colliders
        .iter()
        .filter_map(|(aabb, of)| {
            if aabb.min.y > level || aabb.max.y < level - 0.3 {
                return None;
            }
            let at = 0.5 * (aabb.min.xz() + aabb.max.xz());
            if at.cmplt(lo).any() || at.cmpgt(hi).any() {
                return None;
            }
            let velocity = velocities.get(of.body).ok()?.0;
            let falling = if aabb.max.y > level {
                (-velocity.y - 1.0).max(0.0)
            } else {
                0.0
            };
            (velocity.xz().length_squared() > 0.01 || falling > 0.0).then(|| Body {
                at,
                radius: (0.5 * (aabb.max.xz() - aabb.min.xz()).max_element()).clamp(0.3, 2.0),
                velocity: velocity.xz(),
                falling,
            })
        })
        .collect();

    waves.owed = (waves.owed + time.delta_secs()).min(MOST_STEPS as f32 * STEP);
    let mut stepped = false;
    while waves.owed >= STEP {
        waves.owed -= STEP;
        waves.step(&bodies);
        stepped = true;
    }
    if stepped && let Some(mut image) = images.get_mut(&map.0) {
        image.data = Some(waves.texels());
    }
    if let Some(mut material) = materials.get_mut(&handle.0) {
        let wanted = Vec4::new(lo.x, lo.y, SIDE as f32 * CELL, 1.0);
        if material.params.waves != wanted {
            material.params.waves = wanted;
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Waves>().add_systems(
        Update,
        simulate
            .run_if(resource_exists::<WaveMap>.and_then(resource_exists::<WaterMaterialHandle>)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::water::data::tests::slice01_water;

    /// On the slice, mid-river above the bridge: the window is laid on
    /// the river's bed with the current running through it, stays as it
    /// is for a minute, and keeps its water when it moves.
    #[test]
    fn the_window_holds_the_river() {
        let water = slice01_water();
        let river = water.river().unwrap();
        let centre = river.line.points()[river.line.points().len() / 2];
        let mut waves = Waves::default();
        let corner = Waves::corner_for(centre);
        waves.lay(corner, water, false);
        let wet = waves.grid.depth.iter().filter(|d| **d > DRY).count();
        assert!(wet > SIDE * SIDE / 2, "{wet} cells of water");
        let deepest = waves.grid.depth.iter().copied().fold(0.0, f32::max);
        assert!((3.0..8.0).contains(&deepest), "deepest {deepest}");
        assert!(waves.grid.safe_step() >= STEP);
        let running = waves.grid.u_rest.iter().copied().fold(0.0, f32::max);
        assert!(running > 0.1, "the current runs at {running}");

        // A minute of the river on its own: nothing blows up, and what
        // is drawn of it stays small (the current's own slow heave is
        // forgotten).
        for _ in 0..3600 {
            waves.step(&[]);
        }
        assert!(waves.grid.depth.iter().all(|d| d.is_finite() && *d >= 0.0));
        let n = SIDE;
        let drawn = (8..n - 8)
            .flat_map(|z| (8..n - 8).map(move |x| (x, z)))
            .map(|(x, z)| waves.raised(x, z).abs())
            .fold(0.0, f32::max);
        assert!(
            drawn < 0.03,
            "the river alone is drawn {drawn} m off its level"
        );
        let fastest = waves
            .grid
            .u
            .iter()
            .chain(&waves.grid.w)
            .map(|v| v.abs())
            .fold(0.0, f32::max);
        assert!(fastest < 3.0, "the water runs at {fastest}");

        // Moved one step east, the cells that stayed keep their water.
        let before = waves.grid.depth[40 * n + 40];
        waves.lay(corner + IVec2::new(SNAP, 0), water, true);
        assert_eq!(waves.grid.depth[40 * n + 40 - SNAP as usize], before);
        assert_eq!(waves.texels().len(), n * n * 8);
    }
}
