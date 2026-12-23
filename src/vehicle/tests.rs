/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tests against the vehicles' real data files and models.

use bevy::prelude::*;

use super::definition::{BodyKind, Definitions, Shape};

fn uaz(defs: &Definitions) -> &super::VehicleDef {
    defs.get(defs.find("uaz469").expect("uaz469 is defined"))
}

/// Loading checks every node a file names against its full-detail model
/// and panics naming the first that is missing, so this is also the test
/// that every named node resolves at level 0.
#[test]
fn definitions_load() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    assert_eq!(def.name, "UAZ-469");
    assert_eq!(def.body, BodyKind::Dynamic);
    assert_eq!(def.finishes.len(), 4);
    assert_eq!(def.levels(), 4);
    assert_eq!(def.triangles, [198_950, 61_431, 15_948, 3_200]);
    assert_eq!(def.model.nodes.len(), 188);
    assert_eq!(def.collision.len(), 18);
    assert_eq!(def.sockets.len(), 20);
    assert_eq!(def.clips.len(), 4);
    for (name, kind) in def.named_nodes() {
        assert!(def.model.has(name), "{name} ({kind}) is not in the model");
    }

    let wreck = defs.get(defs.find("uaz469_wreck").expect("the wreck is defined"));
    assert_eq!(wreck.body, BodyKind::Static);
    assert_eq!(wreck.finishes.len(), 2);
    assert_eq!(wreck.triangles, [60_191, 14_950, 2_948]);
    assert_eq!(wreck.collision.len(), 9);
}

#[test]
fn levels_change_at_their_distances() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    assert_eq!(def.level_at(0.0), 0);
    assert_eq!(def.level_at(19.9), 0);
    assert_eq!(def.level_at(20.0), 1);
    assert_eq!(def.level_at(59.9), 1);
    assert_eq!(def.level_at(60.0), 2);
    assert_eq!(def.level_at(150.0), 3);
    assert_eq!(def.level_at(5000.0), 3);
}

/// The wheels are where the handoff measured them: wheelbase 2.380 m,
/// track 1.442 m, centres a radius above the ground.
#[test]
fn wheels_are_where_the_data_says() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    let centre = |name: &str| {
        def.model
            .rest_to_root(def.model.index(name).unwrap())
            .translation
    };
    let (fl, fr, rl) = (centre("wheel_fl"), centre("wheel_fr"), centre("wheel_rl"));
    assert!((fr.x - fl.x - 1.442).abs() < 1e-4);
    assert!((rl.z - fl.z - 2.380).abs() < 1e-4);
    assert!((fl.y - def.wheels.radius).abs() < 1e-4);
    // Forward is -Z: the front axle is ahead of the origin.
    assert!(fl.z < 0.0);
    // The centre of mass is 1.10 m behind the front axle, on the centreline.
    let com = def.centre_of_mass();
    assert!((com.z - fl.z - 1.10).abs() < 1e-4);
    assert_eq!((com.x, com.y), (0.0, 0.62));
}

/// A box 1.785 by 2.015 by 4.025 m at 1,650 kg.
#[test]
fn inertia_is_the_box_at_the_mass() {
    let defs = Definitions::load();
    let inertia = uaz(&defs).inertia();
    let expected = Vec3::new(
        1650.0 / 12.0 * (2.015f32.powi(2) + 4.025f32.powi(2)),
        1650.0 / 12.0 * (1.785f32.powi(2) + 4.025f32.powi(2)),
        1650.0 / 12.0 * (1.785f32.powi(2) + 2.015f32.powi(2)),
    );
    assert!((inertia - expected).abs().max_element() < 0.5, "{inertia}");
}

/// The stored shapes are inside the drawn body's bounds, and the lowest
/// point of any is the frame's lower flange at 0.510 m.
#[test]
fn collision_shapes_are_inside_the_body() {
    let defs = Definitions::load();
    let def = uaz(&defs);
    let (low, high) = (
        Vec3::new(-1.024, 0.0, -1.870),
        Vec3::new(1.024, 2.015, 2.155),
    );
    let mut lowest = f32::MAX;
    for name in &def.collision {
        let node = def.model.index(name).unwrap();
        let placed = def.model.rest_to_root(node);
        let corners: Vec<Vec3> = match def.model.nodes[node].shape.as_ref().unwrap() {
            Shape::Hull(points) => points.clone(),
            Shape::Box(half) => (0..8)
                .map(|i| {
                    let sign = |bit: u32| if i >> bit & 1 == 0 { -1.0 } else { 1.0 };
                    *half * Vec3::new(sign(0), sign(1), sign(2))
                })
                .collect(),
        };
        for corner in corners {
            let at = placed.transform_point(corner);
            assert!(
                at.cmpge(low - 1e-3).all() && at.cmple(high + 1e-3).all(),
                "{name} reaches {at}, outside the body"
            );
            lowest = lowest.min(at.y);
        }
    }
    assert!((lowest - 0.510).abs() < 1e-3, "lowest point {lowest}");
}
