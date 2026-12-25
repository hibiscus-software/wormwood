/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Terrain height samples: generated from layered noise, or read from a
//! map's data.

use std::sync::Arc;

use bevy::prelude::*;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

/// A square grid of height samples. A generated map is centred on the
/// world origin; a map from data starts where its data says.
///
/// Samples are stored row-major, rows along +Z and columns along +X.
/// [`Heightmap::height_at`]
/// interpolates with the same triangle split as the collider and the render
/// mesh, so all three agree exactly.
///
/// Cheap to clone: the samples are shared, so a task can take a copy.
#[derive(Resource, Clone, Debug)]
pub struct Heightmap {
    /// Samples per side (cells per side + 1).
    side: usize,
    /// Distance between neighbouring samples in metres.
    spacing: f32,
    /// World XZ of sample (col 0, row 0).
    origin: Vec2,
    heights: Arc<[f32]>,
}

/// Noise parameters for the rolling hills.
#[derive(Clone, Copy, Debug)]
pub struct HillParams {
    pub seed: u32,
    /// Peak-to-valley scale of the broad hills, in metres.
    pub amplitude: f32,
    /// Wavelength of the broadest hills, in metres.
    pub wavelength: f32,
    pub octaves: usize,
    pub persistence: f32,
}

impl Default for HillParams {
    fn default() -> Self {
        Self {
            seed: 0x3a77,
            amplitude: 14.0,
            wavelength: 220.0,
            octaves: 5,
            persistence: 0.42,
        }
    }
}

impl Heightmap {
    /// The generated map `test512`: 512 m of rolling hills, 1 m apart.
    pub fn test512() -> Self {
        Self::generate(512, 1.0, HillParams::default())
    }

    /// Generates `cells + 1` samples per side, `spacing` metres apart.
    pub fn generate(cells: usize, spacing: f32, params: HillParams) -> Self {
        let side = cells + 1;
        let fbm = Fbm::<Perlin>::new(params.seed)
            .set_octaves(params.octaves)
            .set_frequency(1.0 / params.wavelength as f64)
            .set_persistence(params.persistence as f64)
            .set_lacunarity(2.03);
        // A second, very low frequency layer gives large-scale variation so
        // the hills don't look uniformly spaced.
        let swell = Perlin::new(params.seed.wrapping_add(1));
        let half = cells as f32 * spacing * 0.5;

        let mut heights = Vec::with_capacity(side * side);
        for row in 0..side {
            for col in 0..side {
                let x = (col as f32 * spacing - half) as f64;
                let z = (row as f32 * spacing - half) as f64;
                let hills = fbm.get([x, z]) as f32;
                let broad = swell.get([x / 900.0, z / 900.0]) as f32;
                heights.push(params.amplitude * (hills + 0.6 * broad));
            }
        }
        Self::from_samples(side, spacing, Vec2::splat(-half), heights)
    }

    /// A heightmap of `side` x `side` samples, row by row from `origin`
    /// (the -X, -Z corner).
    pub fn from_samples(side: usize, spacing: f32, origin: Vec2, heights: Vec<f32>) -> Self {
        assert_eq!(heights.len(), side * side, "a square of samples");
        Self {
            side,
            spacing,
            origin,
            heights: heights.into(),
        }
    }

    pub fn side(&self) -> usize {
        self.side
    }

    pub fn spacing(&self) -> f32 {
        self.spacing
    }

    /// Edge length of the covered square, in metres.
    pub fn size(&self) -> f32 {
        (self.side - 1) as f32 * self.spacing
    }

    /// World XZ position of sample (col 0, row 0).
    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    /// World XZ of the middle of the covered square.
    pub fn centre(&self) -> Vec2 {
        self.origin + Vec2::splat(0.5 * self.size())
    }

    /// Every sample, row by row, for hashing.
    pub fn samples(&self) -> &[f32] {
        &self.heights
    }

    /// Height of the sample at `col` (along X) and `row` (along Z).
    pub fn sample(&self, col: usize, row: usize) -> f32 {
        self.heights[row * self.side + col]
    }

    /// World position of a sample.
    pub fn sample_position(&self, col: usize, row: usize) -> Vec3 {
        let origin = self.origin();
        Vec3::new(
            origin.x + col as f32 * self.spacing,
            self.sample(col, row),
            origin.y + row as f32 * self.spacing,
        )
    }

    /// Smooth vertex normal at a sample, from central differences over the
    /// whole map. Using the global grid keeps normals continuous across chunk
    /// seams.
    pub fn sample_normal(&self, col: usize, row: usize) -> Vec3 {
        let last = self.side - 1;
        let (c0, c1) = (col.saturating_sub(1), (col + 1).min(last));
        let (r0, r1) = (row.saturating_sub(1), (row + 1).min(last));
        let dx = (self.sample(c1, row) - self.sample(c0, row)) / ((c1 - c0) as f32 * self.spacing);
        let dz = (self.sample(col, r1) - self.sample(col, r0)) / ((r1 - r0) as f32 * self.spacing);
        Vec3::new(-dx, 1.0, -dz).normalize()
    }

    /// Smooth surface normal at a world XZ position: the sample normals
    /// interpolated bilinearly (clamped to the map).
    pub fn normal_at(&self, x: f32, z: f32) -> Vec3 {
        let origin = self.origin();
        let last = (self.side - 1) as f32;
        let gx = ((x - origin.x) / self.spacing).clamp(0.0, last);
        let gz = ((z - origin.y) / self.spacing).clamp(0.0, last);
        let col = (gx.floor() as usize).min(self.side - 2);
        let row = (gz.floor() as usize).min(self.side - 2);
        let (fx, fz) = (gx - col as f32, gz - row as f32);
        let n = |c, r| self.sample_normal(c, r);
        (n(col, row).lerp(n(col + 1, row), fx))
            .lerp(n(col, row + 1).lerp(n(col + 1, row + 1), fx), fz)
            .normalize()
    }

    /// Terrain height at a world XZ position, clamped to the map.
    ///
    /// Each cell is split along the diagonal from (x0, z1) to (x1, z0), the
    /// same split as parry's heightfield and the chunk meshes.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let origin = self.origin();
        let last = (self.side - 1) as f32;
        let gx = ((x - origin.x) / self.spacing).clamp(0.0, last);
        let gz = ((z - origin.y) / self.spacing).clamp(0.0, last);
        let col = (gx.floor() as usize).min(self.side - 2);
        let row = (gz.floor() as usize).min(self.side - 2);
        let fx = gx - col as f32;
        let fz = gz - row as f32;

        let h00 = self.sample(col, row);
        let h01 = self.sample(col + 1, row); // x1, z0
        let h10 = self.sample(col, row + 1); // x0, z1
        let h11 = self.sample(col + 1, row + 1);
        if fx + fz <= 1.0 {
            h00 + fx * (h01 - h00) + fz * (h10 - h00)
        } else {
            h11 + (1.0 - fx) * (h10 - h11) + (1.0 - fz) * (h01 - h11)
        }
    }
}
