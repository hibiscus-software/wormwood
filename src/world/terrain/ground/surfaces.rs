/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The surface maps: what the ground is made of beyond turf, soil and mud.
//! They are separate from the ground map, whose four channels the grass
//! and the plants keep.
//!
//! - The **road map** is the map's road raster as a texture (0.5 m a
//!   texel): R the kind of the nearest road (`map::RoadKind`, read
//!   unfiltered), G the signed distance to its carriageway's edge (128 on
//!   the edge, 63.5 steps a metre, higher inside), B its gravel shoulder.
//! - The **floor map** (1 m a texel) holds the share of each of the land's
//!   own grounds: R the pine forest's floor, G the mixed forest's, B field
//!   soil, A gravelly sand (yards and sandbars). They are the land use's
//!   classes blended across the same bent boundaries as the ground map,
//!   so litter ends where the thin forest grass does.
//!
//! The generated map has neither: both are one empty texel.

use bevy::prelude::*;

use super::{
    super::heightmap::Heightmap,
    map::{Layers, fill_rows, map_image},
};
use crate::world::map::{LandClass, MapDef, RoadSurface};

/// Floor map texels per metre.
const FLOOR_TEXELS_PER_METRE: f32 = 1.0;

/// The road map of a map made from data.
fn road_image(roads: &RoadSurface) -> Image {
    let texels: Vec<[u8; 4]> = roads
        .texels()
        .iter()
        .map(|[kind, edge, shoulder]| [*kind, *edge, *shoulder, 255])
        .collect();
    map_image(&texels, roads.side())
}

/// The floor map's texels, row by row, and its side.
pub fn floor_texels(heightmap: &Heightmap, map: &MapDef, seed: u32) -> (Vec<[u8; 4]>, usize) {
    let size = heightmap.size();
    let side = (size * FLOOR_TEXELS_PER_METRE) as usize;
    let texel = size / side as f32;
    let origin = heightmap.origin();
    let layers = Layers::new(seed);
    let mut texels = vec![[0u8; 4]; side * side];
    fill_rows(&mut texels, side, |row, out| {
        let z = origin.y + (row as f32 + 0.5) * texel;
        for (col, out) in out.iter_mut().enumerate() {
            let x = origin.x + (col as f32 + 0.5) * texel;
            let weights = layers.class_weights(&map.land_use, Vec2::new(x, z));
            let share = |class: LandClass| weights[class as usize];
            *out = [
                share(LandClass::PineForest),
                share(LandClass::MixedForest),
                share(LandClass::Field),
                share(LandClass::Yard) + share(LandClass::Sandbar),
            ]
            .map(|value| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }
    });
    (texels, side)
}

/// The road map and the floor map of a map, as textures, and the road
/// map's texels a side (0 when the map has no roads).
pub fn images(heightmap: &Heightmap, map: Option<&MapDef>, seed: u32) -> (Image, Image, f32) {
    let Some(map) = map else {
        let empty = || map_image(&[[0; 4]], 1);
        return (empty(), empty(), 0.0);
    };
    let (floors, side) = floor_texels(heightmap, map, seed);
    (
        road_image(&map.road_surface),
        map_image(&floors, side),
        map.road_surface.side() as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{map::tests::slice01, terrain::ground::GROUND_SEED};

    /// Deep in each kind of land the floor is that land's alone, and the
    /// open meadow has none.
    #[test]
    fn the_floor_map_follows_the_land_use() {
        let (map, heightmap) = slice01();
        let (texels, side) = floor_texels(heightmap, map, GROUND_SEED);
        assert_eq!(side, 2048);
        let mut seen = [0usize; 5];
        for row in (0..side).step_by(5) {
            for col in (0..side).step_by(5) {
                let at = heightmap.origin() + Vec2::new(col as f32, row as f32) + 0.5;
                let class = map.land_use.class_at(at);
                let alone = (-1..=1).all(|dz| {
                    (-1..=1).all(|dx| {
                        let near = at + Vec2::new(dx as f32, dz as f32) * 8.0;
                        map.land_use.class_at(near) == class
                    })
                });
                if !alone {
                    continue;
                }
                let expected = match class {
                    LandClass::PineForest => [255, 0, 0, 0],
                    LandClass::MixedForest => [0, 255, 0, 0],
                    LandClass::Field => [0, 0, 255, 0],
                    LandClass::Yard => [0, 0, 0, 255],
                    LandClass::Meadow => [0, 0, 0, 0],
                    _ => continue,
                };
                assert_eq!(texels[row * side + col], expected, "{class:?} at {at}");
                seen[expected.iter().position(|v| *v == 255).unwrap_or(4)] += 1;
            }
        }
        assert!(seen.iter().all(|count| *count > 20), "{seen:?}");
    }

    #[test]
    fn the_generated_map_has_empty_surface_maps() {
        let heightmap = Heightmap::generate(32, 1.0, Default::default());
        let (roads, floors, side) = images(&heightmap, None, GROUND_SEED);
        assert_eq!(side, 0.0);
        assert_eq!(roads.data.as_deref(), Some(&[0u8; 4][..]));
        assert_eq!(floors.data.as_deref(), Some(&[0u8; 4][..]));
    }
}
