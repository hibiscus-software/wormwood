/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How much of the sky each part of a plant sees through its own crown.
//!
//! The leaves are binned into a grid of leaf area per volume; from any
//! point, rays towards the upper half of the sky are marched through it
//! and attenuated as light is by leaves lying every way (Beer-Lambert,
//! with half the leaf area facing any direction). The mean is stored in
//! the vertex colour, and the game dims the sky's light by it: the inside
//! and the underside of a crown are darker than its top.

use glam::Vec3;

use crate::{growth::Skeleton, species::Species};

/// Edge of a grid cell, metres.
const CELL: f32 = 0.5;
/// Share of a leaf card that is leaf.
const CARD_COVER: f32 = 0.45;

pub struct Canopy {
    origin: Vec3,
    size: [usize; 3],
    /// Leaf area per volume, m^2 / m^3.
    density: Vec<f32>,
    /// Unit directions and their weights.
    rays: Vec<(Vec3, f32)>,
}

impl Canopy {
    pub fn new(skeleton: &Skeleton, species: &Species) -> Canopy {
        let (min, max) = skeleton.leaves.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(min, max), l| (min.min(l.base), max.max(l.base)),
        );
        // Straight up, and two rings lower down, weighted by the cosine.
        let mut rays = vec![(Vec3::Y, 1.0)];
        for (elevation, count) in [(55.0f32, 6), (25.0f32, 6)] {
            let (sin, cos) = elevation.to_radians().sin_cos();
            for k in 0..count {
                let turn =
                    std::f32::consts::TAU * (k as f32 + 0.5 * elevation / 55.0) / count as f32;
                rays.push((Vec3::new(cos * turn.cos(), sin, cos * turn.sin()), sin));
            }
        }
        if skeleton.leaves.is_empty() {
            return Canopy {
                origin: Vec3::ZERO,
                size: [0; 3],
                density: Vec::new(),
                rays,
            };
        }
        let origin = min - Vec3::splat(CELL);
        let extent = max - min + Vec3::splat(2.0 * CELL);
        let size = [
            (extent.x / CELL).ceil() as usize + 1,
            (extent.y / CELL).ceil() as usize + 1,
            (extent.z / CELL).ceil() as usize + 1,
        ];
        let mut canopy = Canopy {
            origin,
            size,
            density: vec![0.0; size[0] * size[1] * size[2]],
            rays,
        };
        let span = species.leaves.span;
        for leaf in &skeleton.leaves {
            // The card's middle, roughly.
            let centre = leaf.base + leaf.along * (0.5 * leaf.length);
            let area = leaf.length * leaf.length * span * CARD_COVER;
            if let Some(cell) = canopy.cell(centre) {
                canopy.density[cell] += area / (CELL * CELL * CELL);
            }
        }
        canopy
    }

    fn cell(&self, p: Vec3) -> Option<usize> {
        let q = (p - self.origin) / CELL;
        if q.min_element() < 0.0 {
            return None;
        }
        let (x, y, z) = (q.x as usize, q.y as usize, q.z as usize);
        (x < self.size[0] && y < self.size[1] && z < self.size[2])
            .then(|| (z * self.size[1] + y) * self.size[0] + x)
    }

    /// Share of the sky's light that reaches `p`, 0 to 1.
    pub fn sky(&self, p: Vec3) -> f32 {
        if self.density.is_empty() {
            return 1.0;
        }
        let reach = Vec3::new(
            self.size[0] as f32,
            self.size[1] as f32,
            self.size[2] as f32,
        )
        .length()
            * CELL;
        let steps = (reach / CELL) as usize;
        let mut light = 0.0;
        let mut weight = 0.0;
        for &(dir, w) in &self.rays {
            let mut depth = 0.0;
            for i in 0..steps {
                let q = p + dir * (CELL * (i as f32 + 0.75));
                match self.cell(q) {
                    Some(cell) => depth += 0.5 * self.density[cell] * CELL,
                    // Left the grid upwards or sideways: open sky.
                    None if i > 0 => break,
                    None => {}
                }
            }
            light += w * (-depth).exp();
            weight += w;
        }
        light / weight
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{growth, species::Species};

    #[test]
    fn crown_is_darker_inside_than_on_top() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/models/vegetation/species/pedunculate_oak.ron"
        ))
        .unwrap();
        let species = Species::parse(&text).unwrap();
        let age = species.ages.last().unwrap();
        let skeleton = growth::grow(&species, age, 7);
        let canopy = Canopy::new(&skeleton, &species);
        let top = Vec3::new(0.0, skeleton.height + 1.0, 0.0);
        let inside = Vec3::new(0.0, skeleton.height * 0.6, 0.0);
        assert!(canopy.sky(top) > 0.95);
        assert!(canopy.sky(inside) < 0.7 * canopy.sky(top));
    }
}
