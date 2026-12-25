/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The terrain's levels of detail. Every 64 m chunk can be drawn from
//! every sample, or from every 2nd, 4th or 8th, picked by its distance
//! from the camera. A 2 km map drawn from every sample is 8.4 million
//! triangles a frame; with the levels it is a few hundred thousand.
//!
//! A chunk always has its coarsest mesh (81 vertices, built when the
//! terrain is spawned), so the ground is never missing. Finer meshes are
//! built on another thread when the camera first comes near enough and
//! dropped again when it has gone, so only the chunks round the camera
//! hold a fine one.

use bevy::{
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};

use super::{CHUNK_CELLS, TerrainChunk, heightmap::Heightmap, mesh};
use crate::{core::GrassQuality, render::MainCamera, world::map::SpawnPoint};

/// Samples between the vertices of each level.
pub const LEVEL_STEPS: [usize; 4] = [1, 2, 4, 8];
/// The level every chunk always has.
pub const COARSEST: usize = LEVEL_STEPS.len() - 1;
/// A chunk keeps its level until the camera is this share of a switch
/// distance past it, so a camera standing at a switch does not flip it.
const HYSTERESIS: f32 = 0.05;

/// A chunk's meshes and which of them it shows.
#[derive(Component, Debug)]
pub struct ChunkLevels {
    /// The chunk's first sample.
    col0: usize,
    row0: usize,
    /// The level on screen, and the one the camera's distance asks for.
    shown: usize,
    wanted: usize,
    meshes: [Option<Handle<Mesh>>; LEVEL_STEPS.len()],
    /// The level being built, and its mesh when the task has finished.
    building: Option<(usize, Task<Mesh>)>,
}

impl ChunkLevels {
    /// A chunk showing its coarsest mesh.
    pub fn new(col0: usize, row0: usize, coarsest: Handle<Mesh>) -> Self {
        let mut meshes = [const { None }; LEVEL_STEPS.len()];
        meshes[COARSEST] = Some(coarsest);
        Self {
            col0,
            row0,
            shown: COARSEST,
            wanted: COARSEST,
            meshes,
            building: None,
        }
    }

    /// Whether the chunk shows the level its distance asks for.
    pub fn settled(&self) -> bool {
        self.shown == self.wanted
    }
}

/// The level a distance asks for: the first whose switch distance has not
/// been passed.
fn level_at(distance: f32, switch: [f32; 3]) -> usize {
    switch
        .iter()
        .position(|end| distance < *end)
        .unwrap_or(COARSEST)
}

/// The level to show at a distance, for a chunk showing `current`: the
/// same, unless the camera is clearly past a switch.
fn level_wanted(current: usize, distance: f32, switch: [f32; 3]) -> usize {
    let finest = level_at(distance * (1.0 + HYSTERESIS), switch);
    let coarsest = level_at(distance * (1.0 - HYSTERESIS), switch);
    current.clamp(coarsest.min(finest), finest.max(coarsest))
}

/// Distance from a point to a chunk, over the ground.
fn distance_to(bounds: Rect, point: Vec2) -> f32 {
    point.clamp(bounds.min, bounds.max).distance(point)
}

/// Gives every chunk the level its distance from the camera asks for,
/// building meshes on other threads as they are first needed. Before
/// there is a camera the spawn point stands in for it, so the ground the
/// player starts on is ready behind the loading screen.
pub(super) fn pick_levels(
    camera: Query<&GlobalTransform, With<MainCamera>>,
    spawn: Option<Res<SpawnPoint>>,
    heightmap: Res<Heightmap>,
    quality: Res<GrassQuality>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks: Query<(&TerrainChunk, &mut ChunkLevels, &mut Mesh3d)>,
) {
    let eye = match (camera.single(), spawn) {
        (Ok(camera), _) => camera.translation().xz(),
        (Err(_), Some(spawn)) => spawn.0,
        (Err(_), None) => return,
    };
    let switch = quality.budget().terrain_levels;
    for (chunk, mut levels, mut shown_mesh) in &mut chunks {
        let wanted = level_wanted(levels.shown, distance_to(chunk.bounds, eye), switch);
        // Nothing to do for most chunks in most frames: leave them
        // untouched, so nothing downstream sees a change.
        if wanted == levels.shown && levels.wanted == wanted && levels.building.is_none() {
            continue;
        }
        let levels = &mut *levels;
        levels.wanted = wanted;

        if let Some((level, task)) = &mut levels.building
            && let Some(mesh) = check_ready(task)
        {
            // A mesh finer than what is wanted by now is not kept.
            if *level >= wanted {
                levels.meshes[*level] = Some(meshes.add(mesh));
            }
            levels.building = None;
        }
        if levels.meshes[wanted].is_none() && levels.building.is_none() {
            let heightmap = heightmap.clone();
            let (col0, row0) = (levels.col0, levels.row0);
            let task = AsyncComputeTaskPool::get().spawn(async move {
                mesh::build_chunk_mesh(&heightmap, col0, row0, CHUNK_CELLS, LEVEL_STEPS[wanted])
            });
            levels.building = Some((wanted, task));
        }
        if wanted != levels.shown
            && let Some(mesh) = &levels.meshes[wanted]
        {
            shown_mesh.0 = mesh.clone();
            levels.shown = wanted;
            // Finer meshes than the one shown are let go: they are the
            // large ones, and the camera has left.
            for finer in &mut levels.meshes[..wanted] {
                *finer = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::GraphicsQuality;

    #[test]
    fn levels_follow_the_distance_and_do_not_flip_at_a_switch() {
        let switch = [200.0, 450.0, 900.0];
        assert_eq!(level_at(0.0, switch), 0);
        assert_eq!(level_at(199.0, switch), 0);
        assert_eq!(level_at(200.0, switch), 1);
        assert_eq!(level_at(899.0, switch), 2);
        assert_eq!(level_at(5000.0, switch), COARSEST);
        // A new chunk (coarsest) near the camera goes straight to full.
        assert_eq!(level_wanted(COARSEST, 50.0, switch), 0);
        // Just either side of a switch a chunk keeps what it shows.
        assert_eq!(level_wanted(0, 205.0, switch), 0);
        assert_eq!(level_wanted(1, 195.0, switch), 1);
        // Clearly past it, it changes.
        assert_eq!(level_wanted(0, 215.0, switch), 1);
        assert_eq!(level_wanted(1, 185.0, switch), 0);
        assert_eq!(level_wanted(0, 2000.0, switch), COARSEST);
    }

    #[test]
    fn switch_distances_grow_with_the_level_on_every_tier() {
        for tier in GraphicsQuality::ALL {
            let [a, b, c] = tier.budget().terrain_levels;
            assert!(0.0 < a && a < b && b < c, "{tier}");
        }
    }

    /// How far each coarse level lies off the full grid on the first
    /// slice, and what that is on screen where the level takes over. A
    /// level is a triangle mesh over every `step`th sample, so its error at
    /// a sample is the sample's height less the coarse triangle's there.
    ///
    /// The switch distances have to keep the error a level brings in on
    /// the river's banks to about a pixel at 1080p (for 99 in 100 of the
    /// bank's samples: the rest are the bridges' abutments, upright faces
    /// that no level of a height grid holds), and the skirt has to be
    /// deeper than the worst error along a chunk's edge. `cargo test coarse_levels_stay_close -- --nocapture`
    /// prints the figures.
    #[test]
    fn coarse_levels_stay_close() {
        let (map, heightmap) = crate::world::map::tests::slice01();
        // Radians a pixel covers at 1080p with the default 75 degree view.
        let pixel = 75f32.to_radians() / 1080.0;
        let cells = heightmap.side() - 1;
        let high = GraphicsQuality::High.budget().terrain_levels;
        for (level, &step) in LEVEL_STEPS.iter().enumerate().skip(1) {
            let coarse = |col: usize, row: usize| {
                let (c0, r0) = (col / step * step, row / step * step);
                let (c0, r0) = (c0.min(cells - step), r0.min(cells - step));
                let fx = (col - c0) as f32 / step as f32;
                let fz = (row - r0) as f32 / step as f32;
                let h00 = heightmap.sample(c0, r0);
                let h01 = heightmap.sample(c0 + step, r0);
                let h10 = heightmap.sample(c0, r0 + step);
                let h11 = heightmap.sample(c0 + step, r0 + step);
                if fx + fz <= 1.0 {
                    h00 + fx * (h01 - h00) + fz * (h10 - h00)
                } else {
                    h11 + (1.0 - fx) * (h10 - h11) + (1.0 - fz) * (h01 - h11)
                }
            };
            let mut errors = Vec::with_capacity(heightmap.side() * heightmap.side());
            let mut banks = Vec::new();
            // The worst along the chunks' edges, which is what a skirt
            // has to cover.
            let mut seam: f32 = 0.0;
            for row in 0..=cells {
                for col in 0..=cells {
                    let error = (heightmap.sample(col, row) - coarse(col, row)).abs();
                    errors.push(error);
                    if col % CHUNK_CELLS == 0 || row % CHUNK_CELLS == 0 {
                        seam = seam.max(error);
                    }
                    // The river's banks: land within 3 m of the water.
                    let at = heightmap.sample_position(col, row).xz();
                    let water = |p: Vec2| map.land_use.class_at(p).is_water();
                    if !water(at)
                        && [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                            .iter()
                            .any(|d| water(at + *d * 3.0))
                    {
                        banks.push(error);
                    }
                }
            }
            let stats = |errors: &mut Vec<f32>| {
                errors.sort_by(f32::total_cmp);
                let at = |share: f32| errors[((errors.len() - 1) as f32 * share) as usize];
                (at(0.99), at(0.999), at(1.0))
            };
            let (p99, p999, worst) = stats(&mut errors);
            let (bank99, bank999, bank_worst) = stats(&mut banks);
            let from = high[level - 1];
            println!(
                "level {level} ({step} m, from {from} m on High): everywhere p99 {p99:.3} \
                 p99.9 {p999:.3} worst {worst:.3} m, on chunk edges {seam:.3} m; banks p99 {bank99:.3} p99.9 {bank999:.3} \
                 worst {bank_worst:.3} m; bank p99 is {:.2} px, worst {:.2} px at the switch",
                bank99 / from / pixel,
                bank_worst / from / pixel
            );
            assert!(
                seam < mesh::SKIRT_DEPTH,
                "level {level} leaves the skirt: {seam} m"
            );
            assert!(
                bank99 / from / pixel < 1.5,
                "level {level} moves the banks by {} px",
                bank99 / from / pixel
            );
        }
    }
}
