/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The tufts on the first slice, through the Rust mirror of the recipe.

use std::sync::OnceLock;

use bevy::prelude::*;

use super::{
    dried,
    field::{Drifts, TuftField},
    pieces::Pieces,
    recipe::{self, Class, Kind, LEAST_COVER, TUFT_PATCH, Tuft},
    settings::TuftSettings,
};
use crate::core::GraphicsQuality;
use crate::world::{
    map::{LandClass, tests::slice01},
    terrain::{Surface, ground::tests::slice01_ground},
};

/// Mid-October and mid-July, days of the year.
const OCTOBER: u32 = 288;
const JULY: u32 = 196;

fn field() -> &'static TuftField {
    static FIELD: OnceLock<TuftField> = OnceLock::new();
    FIELD.get_or_init(|| {
        let (map, heightmap) = slice01();
        TuftField::generate(heightmap, slice01_ground(), Some(map))
    })
}

fn high() -> TuftSettings {
    TuftSettings::for_quality(GraphicsQuality::High)
}

/// Every tuft of a class in a square of patches, on a day.
fn tufts(class: Class, patches: std::ops::Range<u32>, day: u32) -> Vec<Tuft> {
    let (_, heightmap) = slice01();
    let slots = high().slots(class);
    let bloom = recipe::bloom(day);
    let mut found = Vec::new();
    for z in patches.clone() {
        for x in patches.clone() {
            for index in 0..slots {
                let placed =
                    recipe::place(UVec2::new(x, z), class, index, slots, heightmap.origin());
                found.extend(recipe::tuft(
                    placed,
                    class,
                    field(),
                    slice01_ground(),
                    bloom,
                    1.0,
                ));
            }
        }
    }
    found
}

/// Handoff M4: nothing stands in the river, on tarmac or where the grass
/// covers less than 0.3 of the ground, over more than 10,000 tufts.
#[test]
fn nothing_stands_in_water_on_tarmac_or_on_bare_ground() {
    let (map, _) = slice01();
    let ground = slice01_ground();
    let mut count = 0;
    for class in Class::ALL {
        // The middle of the map: the river, the bridge, the town's edge.
        for tuft in tufts(class, 40..88, OCTOBER) {
            count += 1;
            let p = tuft.xz;
            let land = map.land_use.class_at(p);
            // Reed alone stands in water, in the shallows.
            if land.is_water() {
                let depth = -slice01().1.height_at(p.x, p.y);
                assert!(
                    tuft.reed && depth < 0.6,
                    "{:?} in {depth} m at {p}",
                    tuft.kind
                );
                continue;
            }
            assert_ne!(
                map.road_surface.at(p).surface(0.0),
                Some(Surface::Tarmac),
                "{:?} on tarmac at {p}",
                tuft.kind
            );
            assert!(tuft.reed || ground.cell_at(p.x, p.y).coverage >= LEAST_COVER);
            assert!(Kind::of(class).contains(&tuft.kind));
        }
    }
    assert!(count > 10_000, "{count} tufts");
}

/// Handoff M4: in October 5 to 12 % of the flower slots are in bloom, and
/// none of those poppies or yellow; in July more than 90 %.
#[test]
fn the_flowers_follow_the_season() {
    let share = |day: u32| {
        let all = tufts(Class::Flower, 30..98, day);
        assert!(all.len() > 3_000, "{} flower slots", all.len());
        let blooming: Vec<_> = all.iter().filter(|tuft| tuft.kind.is_flower()).collect();
        (
            blooming.len() as f32 / all.len() as f32,
            blooming
                .iter()
                .filter(|tuft| tuft.kind != Kind::WhiteBlueFlowers)
                .count(),
        )
    };
    let (october, others) = share(OCTOBER);
    assert!((0.05..=0.12).contains(&october), "October: {october}");
    assert_eq!(others, 0, "poppies or yellow flowers in October");
    let (july, _) = share(JULY);
    assert!(july > 0.9, "July: {july}");
    // The grass is straw in October and green in July.
    assert!(dried(OCTOBER) > 0.85 && dried(JULY) < 0.05);
}

/// Handoff M4: the tall seeding grass stands in drifts, five times as
/// thick inside one as between them (and more).
#[test]
fn the_tall_grass_stands_in_drifts() {
    let (map, _) = slice01();
    let drifts = Drifts::default();
    let (mut inside, mut outside) = ((0u32, 0u32), (0u32, 0u32));
    // Count the tufts, and the meadow's field texels, in and out.
    for tuft in tufts(Class::Tall, 0..128, OCTOBER) {
        if map.land_use.class_at(tuft.xz) != LandClass::Meadow || tuft.reed {
            continue;
        }
        match drifts.at(tuft.xz) {
            d if d >= 0.95 => inside.0 += 1,
            d if d <= 0.0 => outside.0 += 1,
            _ => {}
        }
    }
    let origin = slice01().1.origin();
    for z in 0..1024 {
        for x in 0..1024 {
            let p = origin + (Vec2::new(x as f32, z as f32) + 0.5) * 2.0;
            if map.land_use.class_at(p) != LandClass::Meadow
                || field().shares_at(p)[2] == 0.0
                || field().reed_at(p)
            {
                continue;
            }
            match drifts.at(p) {
                d if d >= 0.95 => inside.1 += 1,
                d if d <= 0.0 => outside.1 += 1,
                _ => {}
            }
        }
    }
    let per = |(tufts, texels): (u32, u32)| tufts as f32 / (texels as f32 * 4.0);
    println!(
        "tall grass: {:.3} per m2 in drifts ({} texels), {:.4} between ({} texels)",
        per(inside),
        inside.1,
        per(outside),
        outside.1
    );
    assert!(inside.1 > 5_000 && outside.1 > 20_000);
    assert!(per(inside) >= 5.0 * per(outside));
    assert!(per(inside) > 0.15, "thin drifts: {}", per(inside));
}

/// Handoff M4: the ground under a drift leans pale and tawny. The ground
/// map's dead share, which tints the canopy and the blades, is higher
/// inside the meadow's drifts than between them.
#[test]
fn the_ground_is_straw_under_the_drifts() {
    let (map, heightmap) = slice01();
    let ground = slice01_ground();
    let drifts = Drifts::default();
    let (mut inside, mut outside) = ((0.0f64, 0u32), (0.0f64, 0u32));
    for z in (0..2048).step_by(4) {
        for x in (0..2048).step_by(4) {
            let p = heightmap.origin() + Vec2::new(x as f32 + 0.5, z as f32 + 0.5);
            if map.land_use.class_at(p) != LandClass::Meadow {
                continue;
            }
            let dead = f64::from(ground.cell_at(p.x, p.y).dead);
            match drifts.at(p) {
                d if d >= 0.95 => inside = (inside.0 + dead, inside.1 + 1),
                d if d <= 0.0 => outside = (outside.0 + dead, outside.1 + 1),
                _ => {}
            }
        }
    }
    let (inside, outside) = (
        inside.0 / f64::from(inside.1),
        outside.0 / f64::from(outside.1),
    );
    println!("dead share: {inside:.2} in drifts, {outside:.2} between");
    assert!(inside > outside + 0.15 && inside > 0.7);
}

/// Every tier draws less, nearer and with shorter shadows than the next,
/// and High has the handoff's ranges.
#[test]
fn the_tiers_step_down() {
    use GraphicsQuality::{High, Low, Medium, Ultra};
    let tiers = [Low, Medium, High, Ultra].map(TuftSettings::for_quality);
    for pair in tiers.windows(2) {
        for class in 0..3 {
            assert!(pair[0].density[class] < pair[1].density[class]);
            assert!(pair[0].range[class] < pair[1].range[class]);
        }
        assert!(pair[0].shadow_distance < pair[1].shadow_distance);
    }
    assert_eq!(tiers[0].shadow_distance, 0.0);
    assert_eq!(tiers[2].range, [160.0, 70.0, 45.0]);
    // A class is whole at the eye and thinner at the end of its range.
    for class in Class::ALL {
        let range = tiers[2].range[class as usize];
        assert_eq!(tiers[2].thin(class, 0.0), 1.0);
        assert!(tiers[2].thin(class, range) < 0.65);
        assert!(!tiers[2].one_card(class, 1.0) && tiers[2].one_card(class, range));
    }
}

/// The same slot is the same tuft, whenever it is asked for.
#[test]
fn a_slot_is_always_the_same_tuft() {
    for class in Class::ALL {
        let once = tufts(class, 60..64, OCTOBER);
        assert!(!once.is_empty());
        assert_eq!(once, tufts(class, 60..64, OCTOBER));
    }
}

/// The pieces are the eleven the importer wrote, with the triangle
/// counts of `assets/models/meadow/CREDITS.md`.
#[test]
fn the_pieces_are_read() {
    let pieces = Pieces::load().unwrap();
    assert_eq!(pieces.pieces.len(), Kind::ALL.len());
    let triangles = [34, 46, 26, 26, 18, 24, 24, 24, 58, 20, 22];
    for (kind, triangles) in Kind::ALL.into_iter().zip(triangles) {
        let piece = pieces.of(kind);
        assert_eq!(piece.vertices, triangles * 3, "{kind:?}");
        assert_eq!(piece.first_card * 2, piece.vertices, "{kind:?}");
        assert!(piece.height > 0.3 && piece.radius > 0.2, "{kind:?}");
    }
    assert_eq!(pieces.pieces[Kind::TallWhole as usize].layer, 1);
    assert_eq!(pieces.pieces[Kind::Poppies as usize].layer, 0);
    let vertices: u32 = pieces.pieces.iter().map(|piece| piece.vertices).sum();
    assert_eq!(pieces.data.len(), (11 * 2 + vertices as usize * 3) * 4);
}

/// Handoff M4's budget: on High, no view on the slice is given more than
/// 250,000 triangles of tufts, counted as the patches are drawn (a slot
/// with nothing in it still costs its vertices).
#[test]
fn high_stays_inside_the_triangle_budget() {
    let (_, heightmap) = slice01();
    let pieces = Pieces::load().unwrap();
    let settings = high();
    let origin = heightmap.origin();
    let side = (heightmap.size() / TUFT_PATCH) as u32;
    // The thickest place of each class in each patch.
    let most: Vec<[f32; 3]> = (0..side * side)
        .map(|i| {
            let corner = origin + Vec2::new((i % side) as f32, (i / side) as f32) * TUFT_PATCH;
            field().most_in(corner, corner + TUFT_PATCH)
        })
        .collect();
    let mut worst = (0u32, Vec2::ZERO, [0u32; 3]);
    for vz in 0..41 {
        for vx in 0..41 {
            let eye = origin + Vec2::new(vx as f32, vz as f32) * 50.0 + 24.0;
            let mut triangles = 0;
            let mut by_class = [0u32; 3];
            for (i, most) in most.iter().enumerate() {
                let corner = origin
                    + Vec2::new((i as u32 % side) as f32, (i as u32 / side) as f32) * TUFT_PATCH;
                let distance = eye.clamp(corner, corner + TUFT_PATCH).distance(eye);
                for class in Class::ALL {
                    if distance >= settings.range[class as usize] {
                        continue;
                    }
                    let slots = settings.lod_slots(class, most[class as usize], distance);
                    let one_card = settings.one_card(class, distance);
                    let drawn = slots * pieces.slot_vertices(class, one_card) / 3;
                    triangles += drawn;
                    by_class[class as usize] += drawn;
                }
            }
            if triangles > worst.0 {
                worst = (triangles, eye, by_class);
            }
        }
    }
    println!(
        "most tuft triangles on High: {} at {} (tall, flowers, leafy: {:?})",
        worst.0, worst.1, worst.2
    );
    assert!(worst.0 <= 250_000, "{} triangles at {}", worst.0, worst.1);
}
