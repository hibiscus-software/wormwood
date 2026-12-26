/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A debug switch that loads a map from data somewhere other than where
//! its files say: `WORMWOOD_WORLD_OFFSET=<x>,<z>` displaces everything the
//! files place (heights, rasters, roads, water, places, spawn point) by
//! that many metres. It is there to see what 32-bit positions do far from
//! the origin (`docs/decisions/0048-big-map-groundwork.md`).
//!
//! The offset is applied where the files are read and nowhere else:
//! whatever is given in a map's own coordinates in code or in a data file
//! goes through [`MapDef::place`](super::MapDef::place).

use std::sync::OnceLock;

use bevy::prelude::*;

/// Displaces a map from data: `<x>,<z>`, metres.
pub const OFFSET_ENV_VAR: &str = "WORMWOOD_WORLD_OFFSET";

/// `<x>,<z>` as an offset; nothing for anything else.
fn parse(text: &str) -> Option<Vec2> {
    let (x, z) = text.split_once(',')?;
    let offset = Vec2::new(x.trim().parse().ok()?, z.trim().parse().ok()?);
    offset.is_finite().then_some(offset)
}

/// The offset the environment asks for: none unless it is set.
pub fn world_offset() -> Vec2 {
    static OFFSET: OnceLock<Vec2> = OnceLock::new();
    *OFFSET.get_or_init(|| {
        let Ok(text) = std::env::var(OFFSET_ENV_VAR) else {
            return Vec2::ZERO;
        };
        parse(&text).unwrap_or_else(|| {
            warn!("{OFFSET_ENV_VAR}={text} is not <x>,<z> in metres; no offset");
            Vec2::ZERO
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_is_two_numbers() {
        assert_eq!(parse("5000,5000"), Some(Vec2::splat(5000.0)));
        assert_eq!(parse(" 32000 , -64.5 "), Some(Vec2::new(32000.0, -64.5)));
        assert_eq!(parse("5000"), None);
        assert_eq!(parse("a,b"), None);
        assert_eq!(parse("inf,0"), None);
    }
}

/// Handoff M5: the slice read 5 km and 32 km from where its files put it
/// is the same slice. What differs is what 32-bit positions cost: a place
/// is only known to 0.5 mm at 5 km and to 2 to 4 mm at 32 km.
#[cfg(test)]
mod far {
    use bevy::prelude::*;

    use crate::world::{
        map::{self, MapDef},
        water::Water,
    };

    #[test]
    fn the_slice_is_the_same_wherever_it_stands() {
        // Where the files put it, whatever the environment says.
        let (near, heights) = &MapDef::load_at("slice01", Vec2::ZERO).unwrap();
        let water = &Water::load(&map::folder("slice01"), "slice01", heights).unwrap();
        let size = heights.size();
        for (metres, most) in [(5000.0, 0.01), (32000.0, 0.1)] {
            let offset = Vec2::splat(metres);
            let (far, far_heights) = MapDef::load_at("slice01", offset).unwrap();
            let far_water = Water::load(&map::folder("slice01"), "slice01", &far_heights).unwrap();
            assert_eq!(far_heights.origin(), heights.origin() + offset);
            assert_eq!(far.spawn.xz, near.spawn.xz + offset);
            assert_eq!(
                far.place(Vec2::new(300.0, -530.0)),
                Vec2::new(300.0, -530.0) + offset
            );
            let bridge = |map: &MapDef| map.roads.named("tysna_bridge").unwrap().points[0].at;
            assert_eq!(bridge(&far).xz(), bridge(near).xz() + offset);

            let (mut worst, mut classes, mut wet) = (0.0f32, 0, 0);
            let count = 20_000;
            for i in 0..count {
                let unit = |step: usize| (i * step % count) as f32 / count as f32;
                let p = heights.origin() + Vec2::new(unit(7919), unit(104_729)) * size;
                let q = p + offset;
                worst = worst
                    .max((far_heights.height_at(q.x, q.y) - heights.height_at(p.x, p.y)).abs());
                classes += usize::from(far.land_use.class_at(q) != near.land_use.class_at(p));
                wet += usize::from(far_water.at(q).is_some() != water.at(p).is_some());
            }
            println!(
                "offset {metres}: heights differ by at most {worst} m, the land's class at \
                 {classes} and wet or dry at {wet} of {count} places"
            );
            assert!(worst < most, "{metres} m out the ground is {worst} m off");
            assert!(classes < count / 200 && wet < count / 200);
        }
    }
}
