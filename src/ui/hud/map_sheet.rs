/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Draws the map sheet of the world for the minimap: relief, contours,
//! woods, water, wet ground, trodden ground and a 100 m grid, north up, in
//! the muted palette of `docs/ui/HUD_STYLE.md`. It is drawn from the
//! heightmap and the ground map, with the woods and the water from the
//! land use of a map made from data, or from the planted trees of the
//! generated one.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::minimap::MinimapSheet;
use crate::world::{
    map::LandUse,
    terrain::{Heightmap, ground::GroundMap},
    vegetation::placement::Placed,
};

/// Texels per metre, on a map small enough. One is what the dial shows at
/// its usual ranges: at 150 m to the rim a texel is a little over half a
/// pixel at 1080p.
const TEXELS_PER_METRE: f32 = 1.0;
/// The most texels a side: a larger map is drawn coarser (the 2 km slice
/// at 2 m a texel), so the sheet stays a few megabytes.
const MAX_SIDE: usize = 1024;
/// Height between contour lines, metres; every fifth is drawn stronger.
const CONTOUR_STEP: f32 = 2.0;
/// Distance between grid lines, metres.
const GRID_STEP: f32 = 100.0;
/// Crowns smaller than this are not woods on a map, metres.
const SMALLEST_CROWN: f32 = 1.5;

// The sheet's colours (sRGB, 0..255), from the style guide.
const LAND: Vec3 = Vec3::new(52.0, 57.0, 52.0);
const WOODS: Vec3 = Vec3::new(47.0, 62.0, 45.0);
const WATER: Vec3 = Vec3::new(40.0, 62.0, 78.0);
const TRACK: Vec3 = Vec3::new(150.0, 146.0, 132.0);
const GRID: Vec3 = Vec3::new(142.0, 150.0, 153.0);
const GRID_ALPHA: f32 = 0.18;
/// How far wet ground goes towards the water colour: it is marsh, not a
/// lake.
const MARSH: f32 = 0.45;
/// How far a trodden path goes towards the track colour.
const PATH: f32 = 0.4;
/// What a contour line adds to the ground under it, and every fifth one.
const CONTOUR: f32 = 13.0;
const CONTOUR_STRONG: f32 = 26.0;

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The share of each texel under a tree crown; `step` is a texel's edge
/// in metres.
fn canopy(plants: &[Placed], origin: Vec2, side: usize, step: f32) -> Vec<f32> {
    let mut cover = vec![0.0f32; side * side];
    let last = side as f32 - 1.0;
    let texel = |v: f32, origin: f32| ((v - origin) / step).clamp(0.0, last) as usize;
    for plant in plants.iter().filter(|p| p.crown >= SMALLEST_CROWN) {
        // A little wider than the crown, so a stand closes into one area.
        let radius = 1.25 * plant.crown;
        let (c0, c1) = (
            texel(plant.xz.x - radius, origin.x),
            texel(plant.xz.x + radius, origin.x),
        );
        let (r0, r1) = (
            texel(plant.xz.y - radius, origin.y),
            texel(plant.xz.y + radius, origin.y),
        );
        for row in r0..=r1 {
            for col in c0..=c1 {
                let at = origin + (Vec2::new(col as f32, row as f32) + 0.5) * step;
                let under = 1.0 - smoothstep(0.6 * radius, radius, at.distance(plant.xz));
                let cell = &mut cover[row * side + col];
                *cell = cell.max(under);
            }
        }
    }
    cover
}

/// Halves an RGBA8 image with a box filter.
fn downsample(level: &[u8], side: usize) -> Vec<u8> {
    let half = side / 2;
    let mut out = Vec::with_capacity(half * half * 4);
    for row in 0..half {
        for col in 0..half {
            for channel in 0..4 {
                let at = |r: usize, c: usize| u32::from(level[(r * side + c) * 4 + channel]);
                let sum = at(2 * row, 2 * col)
                    + at(2 * row, 2 * col + 1)
                    + at(2 * row + 1, 2 * col)
                    + at(2 * row + 1, 2 * col + 1);
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    out
}

/// The sheet's texels, row by row from the north-west corner, RGBA8 sRGB.
/// With `land`, the woods and the water are the land use's; without, the
/// woods are the crowns of `plants`.
pub fn texels(
    heightmap: &Heightmap,
    ground: &GroundMap,
    plants: &[Placed],
    land: Option<&LandUse>,
) -> (Vec<u8>, usize) {
    let origin = heightmap.origin();
    let side = ((heightmap.size() * TEXELS_PER_METRE).round() as usize).min(MAX_SIDE);
    let step = heightmap.size() / side as f32;
    let centre = |col: usize, row: usize| origin + (Vec2::new(col as f32, row as f32) + 0.5) * step;

    let heights: Vec<f32> = (0..side * side)
        .map(|i| {
            let at = centre(i % side, i / side);
            heightmap.height_at(at.x, at.y)
        })
        .collect();
    let cover = canopy(plants, origin, side, step);
    let height = |col: usize, row: usize| heights[row * side + col];

    let mut data = Vec::with_capacity(side * side * 4);
    for row in 0..side {
        for col in 0..side {
            let (c0, c1) = (col.saturating_sub(1), (col + 1).min(side - 1));
            let (r0, r1) = (row.saturating_sub(1), (row + 1).min(side - 1));
            // Slope, metres per metre: east and south.
            let slope = Vec2::new(
                (height(c1, row) - height(c0, row)) / ((c1 - c0) as f32 * step),
                (height(col, r1) - height(col, r0)) / ((r1 - r0) as f32 * step),
            );
            let at = centre(col, row);
            let cell = ground.cell_at(at.x, at.y);

            // Lit from the north-west, as maps are.
            let shade = (0.5 + 1.6 * (slope.x + slope.y)).clamp(0.0, 1.0);
            let class = land.map(|land| land.class_at(at));
            let woods = match class {
                Some(class) => f32::from(u8::from(class.is_forest())),
                None => cover[row * side + col],
            };
            let mut rgb = LAND.lerp(WOODS, woods) * (0.82 + 0.36 * shade);
            if class.is_some_and(|class| class.is_water()) {
                rgb = WATER;
            } else {
                rgb = rgb.lerp(WATER, MARSH * smoothstep(0.55, 0.85, cell.wetness));
            }
            rgb = rgb.lerp(TRACK, PATH * smoothstep(0.45, 0.75, cell.trampled));

            // Contours: how far this texel is from the nearest line, in
            // texels, from the height and its slope.
            let level = height(col, row) / CONTOUR_STEP;
            let nearest = level.round();
            let distance = (level - nearest).abs() / (slope.length() * step / CONTOUR_STEP + 1e-6);
            let line = (1.2 - distance).clamp(0.0, 1.0);
            let strong = (nearest as i32).rem_euclid(5) == 0;
            rgb += Vec3::splat(line * if strong { CONTOUR_STRONG } else { CONTOUR });

            // The grid, counted from the north-west corner.
            let on_grid = |v: usize| (v as f32 * step).rem_euclid(GRID_STEP) < step;
            if on_grid(col) || on_grid(row) {
                rgb = rgb.lerp(GRID, GRID_ALPHA);
            }

            let rgb = rgb.clamp(Vec3::ZERO, Vec3::splat(255.0));
            data.extend([rgb.x as u8, rgb.y as u8, rgb.z as u8, 255]);
        }
    }
    (data, side)
}

/// The sheet as a texture with a mip chain, and the ground it covers.
pub fn draw(
    heightmap: &Heightmap,
    ground: &GroundMap,
    plants: &[Placed],
    land: Option<&LandUse>,
) -> (Image, Vec2, Vec2) {
    let (top, side) = texels(heightmap, ground, plants, land);
    let mut data = top.clone();
    let mut level = top;
    let mut level_side = side;
    let mut levels = 1;
    while level_side > 1 && level_side.is_multiple_of(2) {
        level = downsample(&level, level_side);
        level_side /= 2;
        data.extend(&level);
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
        TextureFormat::Rgba8UnormSrgb,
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
    (image, heightmap.origin(), Vec2::splat(heightmap.size()))
}

/// Puts the drawn sheet where the minimap can use it.
pub fn sheet(
    heightmap: &Heightmap,
    ground: &GroundMap,
    plants: &[Placed],
    land: Option<&LandUse>,
    images: &mut Assets<Image>,
) -> MinimapSheet {
    let (image, world_min, world_size) = draw(heightmap, ground, plants, land);
    MinimapSheet {
        image: images.add(image),
        world_min,
        world_size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::terrain::HillParams;

    fn world() -> (Heightmap, GroundMap) {
        let heightmap = Heightmap::generate(64, 1.0, HillParams::default());
        let ground = GroundMap::generate(&heightmap, 7, None);
        (heightmap, ground)
    }

    #[test]
    fn sheet_covers_the_world_and_is_opaque() {
        let (heightmap, ground) = world();
        let (data, side) = texels(&heightmap, &ground, &[], None);
        assert_eq!(side, 64);
        assert_eq!(data.len(), side * side * 4);
        assert!(data.chunks_exact(4).all(|texel| texel[3] == 255));
        let (image, world_min, world_size) = draw(&heightmap, &ground, &[], None);
        assert_eq!(world_min, Vec2::splat(-32.0));
        assert_eq!(world_size, Vec2::splat(64.0));
        // 64, 32, 16, 8, 4, 2, 1.
        assert_eq!(image.texture_descriptor.mip_level_count, 7);
    }

    #[test]
    fn a_crown_turns_the_ground_under_it_to_woods() {
        let (heightmap, ground) = world();
        let tree = Placed {
            species: "scots_pine",
            age: "old",
            pick: 0,
            xz: Vec2::new(10.5, -4.5),
            yaw: 0.0,
            scale: 1.0,
            crown: 4.0,
            height: 18.0,
            trunk: 0.3,
        };
        let (open, side) = texels(&heightmap, &ground, &[], None);
        let (wooded, _) = texels(&heightmap, &ground, &[tree], None);
        // The texel under the foot of the tree: column x + 32, row z + 32.
        let at = ((-4.5f32 + 32.0) as usize * side + (10.5f32 + 32.0) as usize) * 4;
        let green = |data: &[u8]| i32::from(data[at + 1]) - i32::from(data[at]);
        assert!(green(&wooded) > green(&open));
        // Far from the tree nothing changes.
        assert_eq!(open[..4], wooded[..4]);
    }

    /// The first slice's sheet is capped, and shows the river as water
    /// and the forest as woods from the land use alone.
    #[test]
    fn a_data_map_is_drawn_from_its_land_use_at_a_capped_size() {
        let (map, heightmap) = crate::world::map::tests::slice01();
        let ground = crate::world::terrain::ground::tests::slice01_ground();
        let (data, side) = texels(heightmap, ground, &[], Some(&map.land_use));
        assert_eq!(side, MAX_SIDE);
        let at = |x: f32, z: f32| {
            let texel = (Vec2::new(x, z) - heightmap.origin()) / (heightmap.size() / side as f32);
            let index = (texel.y as usize * side + texel.x as usize) * 4;
            Vec3::new(
                f32::from(data[index]),
                f32::from(data[index + 1]),
                f32::from(data[index + 2]),
            )
        };
        // Under the bridge: the river.
        assert!(at(300.0, -530.0).distance(WATER) < 30.0);
        // The market square is neither water nor woods.
        assert!(at(300.0, -267.0).distance(WATER) > 30.0);
    }
}
