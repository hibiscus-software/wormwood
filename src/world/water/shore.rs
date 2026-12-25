/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The shore map: what the ground needs to know of the water beside it.
//!
//! The ground's shader compares its own height with the water's surface
//! at every pixel, so the waterline is as sharp as the ground itself: the
//! bed below it, a wet band above it. The map only has to say how high the
//! surface is thereabouts, which changes slowly, so a texel is 2 m.
//!
//! Channels (16-bit float): R the height of the nearest water's surface,
//! metres; G how near that water is, 1 where it can lie and 0 from
//! [`SHORE_FADE`](super::data::SHORE_FADE) beyond; B the water's speed,
//! m/s; A 1 for the brook and 0 for the river.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::data::{Water, WaterBody};

/// Metres a texel of the shore map covers.
pub const TEXEL: f32 = 2.0;

/// A 32-bit float as a 16-bit one, to the nearest below (values the map
/// holds are far inside its range).
pub(super) fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = bits & 0x007f_ffff;
    if exponent <= 0 {
        // Too small for a normal half: a subnormal one, or zero.
        if exponent < -10 {
            return sign;
        }
        let mantissa = (mantissa | 0x0080_0000) >> (1 - exponent);
        return sign | (mantissa >> 13) as u16;
    }
    if exponent >= 31 {
        return sign | 0x7bff;
    }
    sign | ((exponent as u16) << 10) | (mantissa >> 13) as u16
}

/// The shore map's texels over a square of `size` metres from `origin`:
/// four values a texel, rows along Z. `side` texels a side.
pub fn texels(water: &Water, origin: Vec2, size: f32) -> (usize, Vec<[f32; 4]>) {
    let side = ((size / TEXEL).ceil() as usize).max(1);
    let mut texels = vec![[0.0f32; 4]; side * side];
    if water.river().is_none() {
        return (1, vec![[0.0; 4]]);
    }
    for (i, texel) in texels.iter_mut().enumerate() {
        let (col, row) = (i % side, i / side);
        let p = origin + (Vec2::new(col as f32, row as f32) + 0.5) * TEXEL;
        if let Some(shore) = water.shore(p) {
            *texel = [
                shore.surface,
                shore.presence,
                shore.speed,
                f32::from(u8::from(shore.body == WaterBody::Brook)),
            ];
        }
    }
    (side, texels)
}

/// The shore map as a texture.
pub fn image(water: &Water, origin: Vec2, size: f32) -> Image {
    let (side, texels) = texels(water, origin, size);
    let data: Vec<u8> = texels
        .iter()
        .flatten()
        .flat_map(|value| half(*value).to_le_bytes())
        .collect();
    Image::new(
        Extent3d {
            width: side as u32,
            height: side as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{map::tests::slice01, water::data::tests::slice01_water};

    #[test]
    fn halves_hold_the_values_of_the_map() {
        // Sign, exponent, mantissa of IEEE 754 binary16.
        assert_eq!(half(0.0), 0x0000);
        assert_eq!(half(1.0), 0x3c00);
        assert_eq!(half(-2.0), 0xc000);
        assert_eq!(half(0.5), 0x3800);
        assert_eq!(half(1.5), 0x3e00);
        assert_eq!(half(65504.0), 0x7bff);
        assert_eq!(half(6.103_515_6e-5), 0x0400);
        assert_eq!(half(3.051_757_8e-5), 0x0200);
    }

    /// The map knows the river in its channel and on its banks, the brook
    /// by its own height, and nothing out on the fields.
    #[test]
    fn the_shore_map_follows_the_water() {
        let (_, heightmap) = slice01();
        let water = slice01_water();
        let (side, texels) = texels(water, heightmap.origin(), heightmap.size());
        assert_eq!(side, 1024);
        let at = |p: Vec2| {
            let cell = ((p - heightmap.origin()) / TEXEL).floor();
            texels[cell.y as usize * side + cell.x as usize]
        };
        // Mid-river at the bridge; the river is level.
        let river = water.river().unwrap();
        let mid = river.line.points()[river.line.points().len() / 2];
        let [surface, presence, speed, brook] = at(mid);
        assert_eq!((surface, presence, brook), (river.level, 1.0, 0.0));
        assert!(speed > 0.05, "{speed}");
        // The brook, well up its valley: its own surface, above the river.
        let line = water.brook().unwrap();
        let up = line.line.points()[100];
        let [surface, presence, speed, brook] = at(up);
        assert!((surface - line.surface[100]).abs() < 0.1, "{surface}");
        assert!(surface > river.level + 1.0);
        assert_eq!((presence, brook), (1.0, 1.0));
        assert!((0.4..=0.8).contains(&speed));
        // Far from either: nothing.
        let far = texels
            .iter()
            .filter(|texel| texel[1] == 0.0 && texel[0] == 0.0)
            .count();
        assert!(far * 10 > texels.len() * 7, "{far} dry texels");
    }
}
