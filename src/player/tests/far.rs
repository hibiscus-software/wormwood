/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Handoff M5: the capsule on the first slice, with the slice stood 5 km
//! and 32 km from the origin. Positions are 32-bit: neighbouring values
//! are 0.5 mm apart at 5 to 8 km and 2 mm apart at 32 km (4 mm from
//! 32.768 km on), and the body can only be where a value is.

use super::*;
use crate::world::map::MapDef;

/// What one run measured.
#[derive(Debug)]
struct Far {
    /// The furthest the standing body strayed from where it stood, metres.
    still: f32,
    /// For the jog, the lowest crouch and the crawl: metres covered in
    /// five seconds, and the unevenness of the steps (their standard
    /// deviation over their mean).
    paces: [(f32, f32); 3],
}

fn measure(offset: Vec2) -> Far {
    let (map, heightmap) = MapDef::load_at("slice01", offset).expect("slice01 loads");
    let mut sim = Sim::on(heightmap, None, map.spawn.xz, BodyMeasurements::TEST_MALE);
    sim.run(2.0);
    let stood = sim.player().0;
    let mut still = 0.0f32;
    for _ in 0..(3.0 * FIXED_HZ) as usize {
        sim.step();
        still = still.max(sim.player().0.distance(stood));
    }

    let steps = Movement::from_repository().stance.steps;
    let mut paces = [(0.0, 0.0); 3];
    for (pace, measured) in paces.iter_mut().enumerate() {
        match pace {
            0 => {}
            1 => {
                for _ in 0..steps {
                    sim.press(|actions| actions.crouch_scroll = -1.0);
                }
            }
            _ => sim.press(|actions| actions.prone = true),
        }
        sim.actions().movement = Vec2::Y;
        sim.run(2.0);
        let from = sim.player().0;
        let mut last = from;
        let mut lengths = Vec::new();
        for _ in 0..(5.0 * FIXED_HZ) as usize {
            sim.step();
            let at = sim.player().0;
            lengths.push(f64::from(at.xz().distance(last.xz())));
            last = at;
        }
        let mean = lengths.iter().sum::<f64>() / lengths.len() as f64;
        let spread =
            (lengths.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / lengths.len() as f64).sqrt();
        *measured = (
            last.xz().distance(from.xz()),
            (spread / mean.max(1e-9)) as f32,
        );
        sim.actions().movement = Vec2::ZERO;
        sim.run(1.0);
    }
    Far { still, paces }
}

/// Standing still it stays still, and it covers the same ground at every
/// pace, at the origin and 5 km and 32 km from it. Prints the figures of
/// decision 0048 (`cargo test far_from_the_origin -- --nocapture`).
#[test]
fn far_from_the_origin_the_capsule_stands_and_walks() {
    let near = measure(Vec2::ZERO);
    println!("offset 0: {near:?}");
    for (metres, still, pace) in [(5000.0, 0.002, 0.03), (32000.0, 0.01, 0.10)] {
        let far = measure(Vec2::splat(metres));
        println!("offset {metres}: {far:?}");
        assert!(
            far.still <= near.still + still,
            "{metres} m out: strayed {} m standing",
            far.still
        );
        for (name, (far, near)) in ["jog", "crouch", "crawl"]
            .iter()
            .zip(far.paces.iter().zip(&near.paces))
        {
            let off = (far.0 - near.0).abs() / near.0;
            assert!(
                off <= pace,
                "{metres} m out, {name}: {} m in 5 s against {} m at the origin",
                far.0,
                near.0
            );
        }
    }
}
