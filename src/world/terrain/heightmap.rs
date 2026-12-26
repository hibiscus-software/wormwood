/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Terrain height samples: generated from layered noise, or read from a
//! map's data.

use std::sync::Arc;

use bevy::{math::DVec3, prelude::*};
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

/// Where a ray met the ground ([`Heightmap::cast_ray`]).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "handoff W4's bullets are its first user")
)]
pub struct GroundHit {
    /// Metres along the ray.
    pub distance: f32,
    pub point: Vec3,
    /// The normal of the triangle that was hit, pointing up.
    pub normal: Vec3,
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

    /// Casts a ray against the height data itself: where it first meets
    /// the ground within `reach` metres, from above or from below, on the
    /// very triangles of [`Self::height_at`] and of the collider.
    ///
    /// For rays that go further than the collision tiles stand
    /// (`terrain::tiles`): a bullet, a line of sight, a sound's path.
    /// The physics engine's own ray casts know only the ground near the
    /// collision observers and would miss the rest without saying so.
    /// Only the ground is here: nothing that stands on it, and nothing
    /// outside the map's square.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "handoff W4's bullets are its first user")
    )]
    pub fn cast_ray(&self, from: Vec3, direction: Dir3, reach: f32) -> Option<GroundHit> {
        let cells = (self.side - 1) as f64;
        let spacing = f64::from(self.spacing);
        // The ray in the grid's own measure: X and Z in cells from the
        // first sample, Y and the distance in metres.
        let at = DVec3::new(
            f64::from(from.x - self.origin.x) / spacing,
            f64::from(from.y),
            f64::from(from.z - self.origin.y) / spacing,
        );
        let step = DVec3::new(
            f64::from(direction.x) / spacing,
            f64::from(direction.y),
            f64::from(direction.z) / spacing,
        );

        // The stretch of the ray over the map's square.
        let (mut enter, mut leave) = (0.0f64, f64::from(reach));
        for (p, d) in [(at.x, step.x), (at.z, step.z)] {
            if d.abs() < 1e-12 {
                if !(0.0..=cells).contains(&p) {
                    return None;
                }
            } else {
                let (a, b) = ((0.0 - p) / d, (cells - p) / d);
                enter = enter.max(a.min(b));
                leave = leave.min(a.max(b));
            }
        }
        if enter > leave {
            return None;
        }

        // Cell by cell along it (Amanatides and Woo).
        let begin = at + step * enter;
        let last = self.side as i64 - 2;
        let mut col = (begin.x.floor() as i64).clamp(0, last);
        let mut row = (begin.z.floor() as i64).clamp(0, last);
        // The distance at which the ray crosses the next line of the grid
        // on each axis, and from one line to the next.
        let next = |p: f64, d: f64, cell: i64| {
            if d > 1e-12 {
                (enter + ((cell + 1) as f64 - p) / d, 1.0 / d)
            } else if d < -1e-12 {
                (enter + (cell as f64 - p) / d, -1.0 / d)
            } else {
                (f64::INFINITY, f64::INFINITY)
            }
        };
        let (mut next_x, across_x) = next(begin.x, step.x, col);
        let (mut next_z, across_z) = next(begin.z, step.z, row);
        let mut t_in = enter;
        loop {
            let t_out = next_x.min(next_z).min(leave);
            if let Some(hit) = self.cast_in_cell(at, step, (col, row), (t_in, t_out)) {
                let distance = hit.0 as f32;
                return Some(GroundHit {
                    distance,
                    point: from + direction * distance,
                    normal: hit.1,
                });
            }
            if t_out >= leave {
                return None;
            }
            if next_x <= next_z {
                col += if step.x > 0.0 { 1 } else { -1 };
                next_x += across_x;
            } else {
                row += if step.z > 0.0 { 1 } else { -1 };
                next_z += across_z;
            }
            if !(0..=last).contains(&col) || !(0..=last).contains(&row) {
                return None;
            }
            t_in = t_out;
        }
    }

    /// Where a ray (in the grid's measure, see [`Self::cast_ray`]) meets
    /// one of a cell's two triangles between two distances along it: the
    /// distance, and the triangle's normal.
    fn cast_in_cell(
        &self,
        at: DVec3,
        step: DVec3,
        (col, row): (i64, i64),
        (t_in, t_out): (f64, f64),
    ) -> Option<(f64, Vec3)> {
        /// How far outside a triangle or the stretch a hit may lie, so
        /// that a ray along an edge is not lost between two triangles.
        const SLACK: f64 = 1e-6;
        let (c, r) = (col as usize, row as usize);
        let h00 = f64::from(self.sample(c, r));
        let h01 = f64::from(self.sample(c + 1, r)); // x1, z0
        let h10 = f64::from(self.sample(c, r + 1)); // x0, z1
        let h11 = f64::from(self.sample(c + 1, r + 1));
        // Nothing to find where the ray passes over the cell, or under it.
        let (y_in, y_out) = (at.y + step.y * t_in, at.y + step.y * t_out);
        let (low, high) = (
            h00.min(h01).min(h10.min(h11)),
            h00.max(h01).max(h10.max(h11)),
        );
        if y_in.min(y_out) > high + SLACK || y_in.max(y_out) < low - SLACK {
            return None;
        }
        // Within the cell, from its (x0, z0) corner.
        let (x, z) = (at.x - col as f64, at.z - row as f64);
        let spacing = self.spacing;
        // Each triangle is a plane `base + fx * along_x + fz * along_z`;
        // the ray's height over it changes evenly along the ray.
        let planes = [
            (h00, h01 - h00, h10 - h00, false),
            (h10 + h01 - h11, h11 - h10, h11 - h01, true),
        ];
        let mut best: Option<(f64, Vec3)> = None;
        for (base, along_x, along_z, far_half) in planes {
            let over = at.y - (base + x * along_x + z * along_z);
            let rate = step.y - (step.x * along_x + step.z * along_z);
            if rate.abs() < 1e-12 {
                continue;
            }
            let t = -over / rate;
            if t < t_in - SLACK || t > t_out + SLACK {
                continue;
            }
            let (fx, fz) = (x + step.x * t, z + step.z * t);
            let inside = if far_half {
                fx + fz >= 1.0 - SLACK && fx <= 1.0 + SLACK && fz <= 1.0 + SLACK
            } else {
                fx + fz <= 1.0 + SLACK && fx >= -SLACK && fz >= -SLACK
            };
            if inside && best.is_none_or(|(nearest, _)| t < nearest) {
                let normal = Vec3::new(-along_x as f32, spacing, -along_z as f32).normalize();
                best = Some((t.max(0.0), normal));
            }
        }
        best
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A ray dropped on the ground lands at `height_at`; a slanted one
    /// lands where walking along it in small steps first finds the
    /// ground; one that passes over everything, or leaves the map, finds
    /// nothing.
    #[test]
    fn rays_meet_the_height_data() {
        let heightmap = Heightmap::generate(128, 1.0, HillParams::default());
        let (origin, size) = (heightmap.origin(), heightmap.size());
        let count = 1000;
        let unit = |i: usize, step: usize| (i * step % count) as f32 / count as f32;
        for i in 0..count {
            let xz = origin + Vec2::new(unit(i, 37), unit(i, 91)) * (size - 1.0) + 0.5;
            let hit = heightmap
                .cast_ray(Vec3::new(xz.x, 500.0, xz.y), Dir3::NEG_Y, 1000.0)
                .expect("a ray straight down meets the ground");
            let ground = heightmap.height_at(xz.x, xz.y);
            assert!((hit.point.y - ground).abs() < 1e-3, "{xz}: {hit:?}");
            assert!(hit.normal.y > 0.5);

            // Slanted, from 30 m up.
            let angle = unit(i, 53) * std::f32::consts::TAU;
            let direction =
                Dir3::new(Vec3::new(angle.cos(), -0.2 - unit(i, 11), angle.sin())).unwrap();
            let from = Vec3::new(xz.x, ground + 30.0, xz.y);
            let hit = heightmap.cast_ray(from, direction, 400.0);
            let walked = (0..40_000).map(|k| k as f32 * 0.01).find(|&t| {
                let p = from + direction * t;
                let inside = Rect::from_corners(origin, origin + size).contains(p.xz());
                inside && p.y <= heightmap.height_at(p.x, p.z)
            });
            match (hit, walked) {
                (Some(hit), Some(walked)) => {
                    assert!(
                        (hit.distance - walked).abs() < 0.05,
                        "{from} {direction:?}: {} m against {walked} m",
                        hit.distance
                    );
                    let on = heightmap.height_at(hit.point.x, hit.point.z);
                    assert!(
                        (hit.point.y - on).abs() < 2e-3,
                        "{hit:?} is not on the ground"
                    );
                }
                (None, None) => {}
                (hit, walked) => panic!("{from} {direction:?}: {hit:?} against {walked:?}"),
            }
        }
        // Over everything.
        let high = Vec3::new(origin.x - 10.0, 400.0, origin.y + 5.0);
        assert_eq!(heightmap.cast_ray(high, Dir3::X, 500.0), None);
        // Short of the ground.
        let above = Vec3::new(0.0, heightmap.height_at(0.0, 0.0) + 5.0, 0.0);
        assert_eq!(heightmap.cast_ray(above, Dir3::NEG_Y, 4.9), None);
        assert!(heightmap.cast_ray(above, Dir3::NEG_Y, 5.1).is_some());
        // From under the ground upwards.
        let below = above - Vec3::Y * 10.0;
        let up = heightmap.cast_ray(below, Dir3::Y, 20.0).unwrap();
        assert!((up.distance - 5.0).abs() < 1e-3);
    }
}
