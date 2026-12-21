/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The grass patch grid over the terrain, the GPU copy of the heightfield
//! the blades stand on, and patch bounds.

use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::recipe::{MAX_HEIGHT, MAX_ROOT_SHIFT, PATCH_SIZE};
use crate::world::terrain::Heightmap;

/// Patch coordinate (0, 0) is the patch at the terrain's -X, -Z corner.
#[derive(Clone, Copy, Debug)]
pub struct PatchGrid {
    /// World XZ of patch (0, 0)'s corner.
    pub origin: Vec2,
    /// Patches per side.
    pub side: u32,
}

impl PatchGrid {
    pub fn new(heightmap: &Heightmap) -> Self {
        Self {
            origin: heightmap.origin(),
            side: (heightmap.size() / PATCH_SIZE).floor() as u32,
        }
    }

    /// World XZ of a patch's corner.
    pub fn corner(&self, patch: UVec2) -> Vec2 {
        self.origin + patch.as_vec2() * PATCH_SIZE
    }

    /// Patches whose corner falls inside a world rectangle.
    pub fn patches_in(&self, bounds: Rect) -> impl Iterator<Item = UVec2> + '_ {
        let lo = ((bounds.min - self.origin) / PATCH_SIZE).round().as_uvec2();
        let hi = ((bounds.max - self.origin) / PATCH_SIZE)
            .round()
            .as_uvec2()
            .min(UVec2::splat(self.side));
        (lo.y..hi.y).flat_map(move |z| (lo.x..hi.x).map(move |x| UVec2::new(x, z)))
    }

    /// Bounds of everything a patch can draw, in the patch's local space
    /// (origin at its corner, at height 0): its blades can move off the
    /// patch by their jitter and clump pull, and stand up to the tallest
    /// blade above the terrain.
    pub fn local_aabb(&self, heightmap: &Heightmap, patch: UVec2) -> Aabb {
        let corner = self.corner(patch);
        let (lo, hi) = height_range(
            heightmap,
            corner - MAX_ROOT_SHIFT,
            corner + PATCH_SIZE + MAX_ROOT_SHIFT,
        );
        let min = Vec3::new(-MAX_ROOT_SHIFT, lo, -MAX_ROOT_SHIFT);
        let max = Vec3::new(
            PATCH_SIZE + MAX_ROOT_SHIFT,
            hi + MAX_HEIGHT,
            PATCH_SIZE + MAX_ROOT_SHIFT,
        );
        Aabb::from_min_max(min, max)
    }
}

/// Lowest and highest terrain sample in a world rectangle (samples on its
/// border included, so the interpolated surface stays inside).
fn height_range(heightmap: &Heightmap, min: Vec2, max: Vec2) -> (f32, f32) {
    let origin = heightmap.origin();
    let last = heightmap.side() - 1;
    let to_index = |v: f32, start: f32, round: fn(f32) -> f32| {
        (round((v - start) / heightmap.spacing()).max(0.0) as usize).min(last)
    };
    let (c0, c1) = (
        to_index(min.x, origin.x, f32::floor),
        to_index(max.x, origin.x, f32::ceil),
    );
    let (r0, r1) = (
        to_index(min.y, origin.y, f32::floor),
        to_index(max.y, origin.y, f32::ceil),
    );
    let mut range = (f32::MAX, f32::MIN);
    for row in r0..=r1 {
        for col in c0..=c1 {
            let h = heightmap.sample(col, row);
            range = (range.0.min(h), range.1.max(h));
        }
    }
    range
}

/// The heightfield as an `R32Float` texture, one texel per sample (x along
/// columns, y along rows). The shader reads it with `textureLoad` and the
/// same triangle split as `Heightmap::height_at`, so blade roots sit
/// exactly on the rendered and collided surface.
pub fn heightfield_image(heightmap: &Heightmap) -> Image {
    let side = heightmap.side();
    let mut data = Vec::with_capacity(side * side * 4);
    for row in 0..side {
        for col in 0..side {
            data.extend_from_slice(&heightmap.sample(col, row).to_le_bytes());
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: side as u32,
            height: side as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::R32Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::terrain::HillParams;

    #[test]
    fn bounds_contain_the_terrain() {
        let heightmap = Heightmap::generate(128, 1.0, HillParams::default());
        let grid = PatchGrid::new(&heightmap);
        assert_eq!(grid.side, 32);
        for patch in [UVec2::ZERO, UVec2::new(7, 19), UVec2::new(31, 31)] {
            let aabb = grid.local_aabb(&heightmap, patch);
            let corner = grid.corner(patch);
            for i in 0..=16 {
                for j in 0..=16 {
                    let local = Vec2::new(i as f32, j as f32) * PATCH_SIZE / 16.0;
                    let p = corner + local;
                    let h = heightmap.height_at(p.x, p.y);
                    let (min, max) = (Vec3::from(aabb.min()), Vec3::from(aabb.max()));
                    assert!(h >= min.y - 1e-4 && h + MAX_HEIGHT <= max.y + 1e-4);
                }
            }
        }
    }

    #[test]
    fn chunk_patches_tile_the_chunk() {
        let heightmap = Heightmap::generate(128, 1.0, HillParams::default());
        let grid = PatchGrid::new(&heightmap);
        let origin = heightmap.origin();
        let chunk = Rect::from_corners(origin + 32.0, origin + 64.0);
        let patches: Vec<UVec2> = grid.patches_in(chunk).collect();
        assert_eq!(patches.len(), 64);
        assert_eq!(patches[0], UVec2::new(8, 8));
        assert_eq!(patches[63], UVec2::new(15, 15));
    }
}
