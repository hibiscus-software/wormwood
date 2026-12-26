/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How high a plant's foot stands (docs/decisions/0018-performance.md,
//! "08f").
//!
//! A plant's model starts as a flat ring at its own height 0, as wide as
//! the trunk with its root flare. Stood at the height of the ground under
//! its middle, the downhill side of that ring hangs in the air on a slope:
//! 0.2 m for a grown oak on the side of a road's cut. So a plant stands at
//! the lowest ground under its ring, and a little under that.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::plan::Placed;
use crate::world::{terrain::Heightmap, vegetation::species::SpeciesTable};

/// Places round the ring where the ground is asked for.
const POINTS: usize = 8;
/// The ring goes this far under the lowest of them, metres.
const SINK: f32 = 0.02;
/// The furthest a foot goes under the ground at its middle, metres. A
/// plant that needs more stands on an edge it should not stand on (an
/// abutment, a bank): that is for the plan to refuse, not for this to
/// bury.
pub const DEEPEST: f32 = 0.6;

/// Where a plant's foot stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    /// Height of the foot in the world, metres.
    pub height: f32,
    /// How much lower it would have had to go, were it not for
    /// [`DEEPEST`], metres. Zero for a plant whose ring is all in the
    /// ground.
    pub short: f32,
}

/// Radius of a plant's ring at the ground, metres: root flare, stool and
/// scale included.
pub fn ring(table: &SpeciesTable, plant: &Placed) -> f32 {
    table
        .get(plant.species)
        .and_then(|kind| kind.foot_radius(plant.age))
        .map_or(plant.trunk, |radius| radius * plant.scale)
}

/// The places round a plant's ring where the ground is asked for, world
/// XZ.
pub fn ring_points(plant: &Placed, radius: f32) -> impl Iterator<Item = Vec2> {
    let middle = plant.xz;
    (0..POINTS).map(move |i| middle + radius * Vec2::from_angle(TAU * i as f32 / POINTS as f32))
}

/// Where a plant's foot stands: at the lowest of the ground under its
/// middle and under eight places round its ring, less 2 cm, and no more
/// than [`DEEPEST`] under its middle.
pub fn foot(heights: &Heightmap, table: &SpeciesTable, plant: &Placed) -> Foot {
    let middle = heights.height_at(plant.xz.x, plant.xz.y);
    let lowest = ring_points(plant, ring(table, plant))
        .map(|at| heights.height_at(at.x, at.y))
        .fold(middle, f32::min);
    let down = middle - lowest + SINK;
    Foot {
        height: middle - down.min(DEEPEST),
        short: (down - DEEPEST).max(0.0),
    }
}

/// The plants whose feet stop at [`DEEPEST`], for the log: how many, and
/// the worst few with how much each is short.
pub fn report_short<'a>(
    heights: &Heightmap,
    table: &SpeciesTable,
    plants: impl Iterator<Item = &'a Placed>,
) -> (usize, Vec<(&'a Placed, f32)>) {
    let mut short: Vec<(&Placed, f32)> = plants
        .filter_map(|plant| {
            let short = foot(heights, table, plant).short;
            (short > 0.0).then_some((plant, short))
        })
        .collect();
    short.sort_by(|a, b| b.1.total_cmp(&a.1));
    let count = short.len();
    short.truncate(12);
    (count, short)
}

#[cfg(test)]
mod tests {
    use super::super::{land::Land, plan, seed_of};
    use super::*;
    use crate::world::{
        map::tests::slice01, terrain::ground::tests::slice01_ground, vegetation::species,
    };

    /// Every plant of the slice with a trunk has its whole ring at or
    /// under the ground, but for the few on edges too steep for it, and
    /// those go as deep as they may.
    #[test]
    fn every_ring_of_the_slice_is_in_the_ground() {
        let (map, heightmap) = slice01();
        let seed = seed_of(Some(map));
        let land = Land::new(heightmap, slice01_ground(), Some(map), seed);
        let table = species::load();
        let cells = plan::plan_cells(&land, &table, seed);
        let (mut stood, mut sloped, mut deepest) = (0, 0, 0.0_f32);
        for plant in cells.iter().flatten() {
            let radius = ring(&table, plant);
            assert!(radius >= plant.trunk, "{} {}", plant.species, plant.age);
            let at = foot(heightmap, &table, plant);
            let middle = heightmap.height_at(plant.xz.x, plant.xz.y);
            assert!(at.height <= middle - SINK + 1e-4);
            assert!(at.height >= middle - DEEPEST - 1e-4);
            deepest = deepest.max(middle - at.height);
            stood += 1;
            if at.short > 0.0 {
                assert!((middle - at.height - DEEPEST).abs() < 1e-4);
                continue;
            }
            if middle - at.height > 0.1 {
                sloped += 1;
            }
            for point in ring_points(plant, radius) {
                let ground = heightmap.height_at(point.x, point.y);
                assert!(
                    ground >= at.height + SINK - 1e-4,
                    "{} {} at {}: ground {ground} under a foot at {}",
                    plant.species,
                    plant.age,
                    plant.xz,
                    at.height
                );
            }
        }
        let (short, worst) = report_short(heightmap, &table, cells.iter().flatten());
        println!("{stood} plants, {sloped} lowered more than 0.1 m, deepest {deepest:.2} m");
        println!("{short} stop at {DEEPEST} m:");
        // As the HUD gives a place: east of the west edge, north of the
        // south edge.
        let hud = |at: Vec2| {
            let min = land.min();
            (at.x - min.x, min.y + land.size() - at.y)
        };
        for (plant, by) in &worst {
            let (x, y) = hud(plant.xz);
            println!(
                "  {} {} at HUD x {x:04.0}, y {y:04.0}, short by {by:.2} m",
                plant.species, plant.age
            );
        }
        // The slice has road cuts with trees beside them.
        assert!(sloped > 20, "{sloped} plants on slopes");
        // And few places too steep: more would be a fault of the plan.
        assert!(short * 200 < stood, "{short} of {stood} plants are short");

        // The oak Cody saw floating, beside the road at HUD x 1527, y 0571.
        let seen = Vec2::new(land.min().x + 1527.0, land.min().y + land.size() - 571.0);
        let oak = cells
            .iter()
            .flatten()
            .filter(|p| p.species == "pedunculate_oak" && p.is_tree())
            .min_by(|a, b| a.xz.distance(seen).total_cmp(&b.xz.distance(seen)))
            .expect("the slice has oaks");
        let middle = heightmap.height_at(oak.xz.x, oak.xz.y);
        let (x, y) = hud(oak.xz);
        println!(
            "the oak at HUD x {x:04.0}, y {y:04.0} ({:.0} m from where Cody stood): ring {:.2} m, \
             foot {:.2} m under the ground at its middle",
            oak.xz.distance(seen),
            ring(&table, oak),
            middle - foot(heightmap, &table, oak).height
        );
    }

    /// On flat ground a foot is 2 cm down and no more.
    #[test]
    fn a_foot_on_the_flat_is_two_centimetres_down() {
        let heightmap = Heightmap::from_samples(64, 1.0, Vec2::splat(-32.0), vec![3.0; 64 * 64]);
        let table = species::load();
        let plant = Placed {
            species: "pedunculate_oak",
            age: "mature",
            pick: 0,
            xz: Vec2::new(1.5, -2.5),
            yaw: 0.3,
            scale: 1.15,
            crown: 8.0,
            height: 25.0,
            trunk: 0.42 * 1.15,
        };
        // The flare is in the ring: 0.42 m, 0.45 of flare, scaled.
        assert!((ring(&table, &plant) - 0.42 * 1.45 * 1.15).abs() < 1e-4);
        let at = foot(&heightmap, &table, &plant);
        assert!((at.height - (3.0 - SINK)).abs() < 1e-5, "{at:?}");
        assert_eq!(at.short, 0.0);
    }
}
