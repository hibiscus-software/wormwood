/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Handoff M5: the capsule on the pool of collision tiles
//! (`world::terrain::tiles`) against the capsule on one heightfield over
//! the whole slice.

use super::*;

/// A sprint of 250 m across the slice's fields, over three or four of the
/// tiles' seams, step by step where it was.
fn sprint(ground: Ground) -> (Vec<Vec3>, usize) {
    let (map, heightmap) = slice01();
    let from = 0.5 * (map.fields.min + map.fields.max) - Vec2::new(125.0, 0.0);
    let mut sim = Sim::with_ground(
        heightmap.clone(),
        None,
        from,
        BodyMeasurements::TEST_MALE,
        ground,
    );
    sim.settle();
    // Yaw 0 looks down -Z: east is a quarter turn to the right.
    sim.app.world_mut().resource_mut::<PlayerLook>().yaw = -std::f32::consts::FRAC_PI_2;
    sim.actions().movement = Vec2::Y;
    sim.actions().sprint = true;
    let (mut path, mut airborne) = (Vec::new(), 0);
    while path.last().is_none_or(|at: &Vec3| at.x < from.x + 250.0) {
        sim.step();
        let (at, grounded) = sim.player();
        airborne += usize::from(!grounded);
        path.push(at);
        assert!(path.len() < 6000, "the sprint stopped at {at}");
    }
    (path, airborne)
}

/// Nothing tells the tiles from the single collider: the same sprint puts
/// the capsule in the same places, it never leaves the ground, and its
/// height has no step where one tile ends and the next begins.
#[test]
fn tiles_carry_the_capsule_as_the_whole_ground_does() {
    let (whole, _) = sprint(Ground::Whole);
    let (tiled, airborne) = sprint(Ground::Tiles);
    assert_eq!(airborne, 0, "lost the ground on {airborne} ticks");
    let apart = whole
        .iter()
        .zip(&tiled)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0, f32::max);
    let jerk = tiled
        .windows(3)
        .map(|w| (w[2].y - 2.0 * w[1].y + w[0].y).abs())
        .fold(0.0, f32::max);
    println!(
        "{} ticks: tiles and the whole ground {apart} m apart at most, largest second \
         difference of the height {jerk} m",
        tiled.len()
    );
    // Far from the origin the two runs round differently (a tile's samples
    // are near its own origin, the whole ground's are not), by a few steps
    // of the floats there: 2 mm at 32 km.
    let far = whole
        .iter()
        .fold(0.0, |far: f32, at| far.max(at.abs().max_element()));
    let limit = 2e-3 + 3.0 * far * f32::EPSILON;
    assert!(apart < limit, "{apart} m apart, more than {limit} m");
    assert!(jerk < 0.01, "a step of {jerk} m");
}
