/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The trucks of handoff VT1 as their data files and models have them:
//! what was measured of the models, where their riders stand, and what
//! a cover or a rack left off takes with it. Each test prints what it
//! found (`cargo test vehicle::tests::trucks -- --nocapture`); the
//! numbers in `docs/decisions/0050-trucks.md` are these. The driving is
//! in `handling::trucks`.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    course::{of, run_prepared, value},
    wear::{crank, frontal, started},
};
use crate::{
    physics::FIXED_HZ,
    vehicle::{
        Parts, VehicleDef,
        debug::checks::Check,
        definition::{Definitions, Shape, parts::Role, powertrain::FuelKind},
        wear::Zone,
    },
};

/// The player's capsule: its radius, and how tall it is upright and at
/// the full crouch (`movement.ron`, a body of 1.80 m).
const RADIUS: f32 = 0.35;
const UPRIGHT: f32 = 1.80;
const CROUCHED: f32 = 1.15;
/// How far the player reaches (`inventory.ron`), and where the eyes
/// are over the ground.
const REACH: f32 = 2.0;
const EYES: f32 = 1.65;

const TRUCKS: [&str; 2] = ["gaz66", "ural4320"];

/// The collision shapes of a vehicle at rest, but those of the options
/// in `without`.
fn hulls(def: &VehicleDef, without: u32) -> Vec<(&str, Collider, Transform)> {
    def.collision
        .iter()
        .enumerate()
        .filter(|(at, _)| !def.collision_without(*at, without))
        .map(|(_, name)| {
            let node = def.model.index(name).unwrap();
            let collider = match def.model.nodes[node].shape.as_ref().unwrap() {
                Shape::Hull(points) => Collider::convex_hull(points).unwrap(),
                Shape::Box(half) => Collider::cuboid(2.0 * half.x, 2.0 * half.y, 2.0 * half.z),
            };
            (name.as_str(), collider, def.model.rest_to_root(node))
        })
        .collect()
}

/// How far a point is from the nearest shape, and which that is; nothing
/// inside one.
fn clear<'a>(hulls: &[(&'a str, Collider, Transform)], point: Vec3) -> (f32, &'a str) {
    hulls
        .iter()
        .map(|(name, hull, placed)| {
            let (on, inside) = hull.project_point(placed.translation, placed.rotation, point, true);
            (if inside { 0.0 } else { on.distance(point) }, *name)
        })
        .fold((f32::INFINITY, ""), |least, found| {
            if found.0 < least.0 { found } else { least }
        })
}

/// The least room round a capsule of `height` standing with its feet at
/// `feet`: negative where a shape is inside it.
fn room<'a>(hulls: &[(&'a str, Collider, Transform)], feet: Vec3, height: f32) -> (f32, &'a str) {
    let steps = ((height - 2.0 * RADIUS) / 0.05).ceil() as usize;
    (0..=steps)
        .map(|step| {
            let up = RADIUS + (height - 2.0 * RADIUS) * step as f32 / steps as f32;
            let (off, name) = clear(hulls, feet + Vec3::Y * up);
            (off - RADIUS, name)
        })
        .fold((f32::INFINITY, ""), |least, found| {
            if found.0 < least.0 { found } else { least }
        })
}

/// The wheels are where the makers' figures put them, a radius over the
/// ground, and the levels and shapes are what the importer wrote.
#[test]
fn the_models_are_the_trucks_they_are_named_for() {
    let defs = Definitions::load();
    // Wheelbase to each axle behind the first, and the front track.
    let wanted: [(&str, &[f32], f32); 2] = [
        ("gaz66", &[3.300], 1.800),
        ("ural4320", &[3.525, 4.925], 2.000),
    ];
    for (id, bases, track) in wanted {
        let def = defs.get(defs.find(id).unwrap());
        let chassis = def.chassis.as_ref().unwrap();
        let centres = &def.rig.wheel_centres;
        let front = &chassis.axles[0];
        let found_track = centres[front.right].x - centres[front.left].x;
        let found: Vec<f32> = chassis.axles[1..]
            .iter()
            .map(|axle| centres[axle.left].z - centres[front.left].z)
            .collect();
        println!(
            "{id}: {} nodes, {} shapes, {} sockets, {} clips, levels {:?} triangles; wheelbase \
             {found:?} m ({bases:?}), front track {found_track:.3} m ({track}), wheel radius \
             {:.4} m, centres {:.4} m up",
            def.model.nodes.len(),
            def.collision.len(),
            def.sockets.len(),
            def.clips.len(),
            def.triangles,
            def.wheels.radius,
            centres[front.left].y,
        );
        assert_eq!(found.len(), bases.len(), "{id}");
        for (found, wanted) in found.iter().zip(bases) {
            assert!((found / wanted - 1.0).abs() < 0.03, "{id}: {found} m");
        }
        assert!((found_track / track - 1.0).abs() < 0.03, "{id}");
        for (wheel, centre) in centres.iter().enumerate() {
            assert!(
                (centre.y - def.wheels.radius).abs() < 0.01,
                "{id}: wheel {wheel} stands {centre}"
            );
        }
        for (name, kind) in def.named_nodes() {
            assert!(
                def.model.has(name),
                "{id}: {name} ({kind}) is not in the model"
            );
        }
    }
}

/// Without its cover the GAZ-66 never shows the level the cover is
/// baked into, and neither truck keeps the shapes of what was left off.
#[test]
fn an_option_left_off_takes_its_shapes_and_levels() {
    let defs = Definitions::load();
    for id in TRUCKS {
        let def = defs.get(defs.find(id).unwrap());
        assert!(!def.options.is_empty(), "{id}");
        let all = (1u32 << def.options.len()) - 1;
        assert_eq!(def.levels_without(0), def.levels());
        for (at, option) in def.options.iter().enumerate() {
            let without = 1 << at;
            let kept = hulls(def, without).len();
            println!(
                "{id} without its {}: {} of {} shapes, {} of {} levels",
                option.id,
                kept,
                def.collision.len(),
                def.levels_without(without),
                def.levels()
            );
            assert_eq!(kept, def.collision.len() - option.collision.len());
            assert!(!option.collision.is_empty() && !option.nodes.is_empty());
            assert_eq!(
                def.levels_without(without),
                option.baked_from.unwrap_or(def.levels())
            );
        }
        assert!(hulls(def, all).len() < def.collision.len());
    }
    let gaz = defs.get(defs.find("gaz66").unwrap());
    assert_eq!((gaz.levels(), gaz.levels_without(1)), (4, 3));
}

/// Where every way into every seat has its rider stand, nothing of the
/// truck is inside them: on the ground upright, on the bed upright
/// where there is the height and crouched under the cover.
#[test]
fn nobody_stands_inside_a_wall() {
    let defs = Definitions::load();
    for id in TRUCKS {
        let def = defs.get(defs.find(id).unwrap());
        let all = (1u32 << def.options.len()) - 1;
        for (fitted, without) in [("everything fitted", 0), ("cover and rack off", all)] {
            let hulls = hulls(def, without);
            let (mut least, mut crouched, mut ways) = ((f32::INFINITY, "", 0usize), 0, 0);
            for (seat, rig) in def.access.seats.iter().enumerate() {
                for (&(_, stand), kind) in rig.doors.iter().zip(&rig.kinds) {
                    // A finger's width over what they stand on, as the game
                    // puts them.
                    let feet = Vec3::new(stand.x, kind.floor.unwrap_or(0.0) + 0.02, stand.y);
                    let mut found = room(&hulls, feet, UPRIGHT);
                    if found.0 < 0.0 && kind.floor.is_some() {
                        found = room(&hulls, feet, CROUCHED);
                        crouched += 1;
                    }
                    ways += 1;
                    assert!(
                        found.0 >= 0.0,
                        "{id}, {fitted}: seat {seat} at {feet} stands {:.3} m into {}",
                        -found.0,
                        found.1
                    );
                    if found.0 < least.0 {
                        least = (found.0, found.1, seat);
                    }
                }
            }
            println!(
                "{id}, {fitted}: {ways} ways into {} seats, {crouched} of them crouched; the \
                 least room is {:.3} m, from {} at seat {}",
                def.access.seats.len(),
                least.0,
                least.1,
                least.2
            );
        }
    }
}

/// From the ground beside a cab door the eyes are within reach of the
/// door, so F finds it.
#[test]
fn the_cab_doors_are_in_reach_from_the_ground() {
    let defs = Definitions::load();
    for id in TRUCKS {
        let def = defs.get(defs.find(id).unwrap());
        let hulls = hulls(def, 0);
        let driver = &def.access.seats[def.seat("driver").unwrap()];
        for &(panel, stand) in &driver.doors {
            let sweep = def.access.panels[panel].sweep.unwrap();
            let door: Vec<_> = hulls
                .iter()
                .filter(|(name, ..)| *name == def.collision[sweep])
                .cloned()
                .collect();
            let eyes = Vec3::new(stand.x, EYES, stand.y);
            let (off, name) = clear(&door, eyes);
            println!("{id}: {name} is {off:.2} m from the eyes of someone standing at {stand}");
            assert!(off < REACH - 0.3, "{id}: {name} at {off} m");
        }
    }
}

/// The main cases of 0045 (wear and failure) on each truck: a wall at
/// 10, 30 and 60 km/h is the radiator's, then the lamps' and the
/// engine's.
#[test]
fn a_wall_damages_a_truck_from_the_front() {
    for id in TRUCKS {
        let mut rows = Vec::new();
        for kmh in [10.0, 30.0, 60.0] {
            let (radiator, wear, struck) = of(id, || {
                let (mut drive, blows) = frontal(kmh);
                let struck: Vec<f32> = blows
                    .iter()
                    .filter(|blow| blow.zone == Zone::Front)
                    .map(|blow| blow.strength)
                    .collect();
                (
                    drive.condition(Role::Radiator),
                    drive.parts().wear.clone(),
                    struck,
                )
            });
            let lamps = wear.lamps_broken.iter().filter(|broken| **broken).count();
            println!(
                "{id} into a wall at {kmh} km/h: struck at {struck:.1?} km/h; radiator \
                 {radiator:.2}, engine {:.2}, {lamps} lamps broken",
                wear.engine
            );
            assert!(!struck.is_empty(), "{id} at {kmh} km/h");
            rows.push((radiator, wear.engine, lamps));
        }
        assert!(
            rows[0].0 > 0.9 && rows[0].1 == 1.0 && rows[0].2 == 0,
            "{id}"
        );
        assert!(rows[1].0 < rows[0].0 && rows[1].1 == 1.0, "{id}");
        assert!(
            rows[2].0 < rows[1].0 && rows[2].1 < 1.0 && rows[2].2 > 0,
            "{id}"
        );
    }
}

/// Starting: the petrol truck wants its choke in the cold and its plugs
/// (both banks' sets); the diesel has neither, and below its own
/// temperature its starter turns it for longer.
#[test]
fn the_trucks_start_as_their_engines_do() {
    let defs = Definitions::load();
    for id in TRUCKS {
        let def = defs.get(defs.find(id).unwrap());
        let train = &def.chassis.as_ref().unwrap().powertrain;
        let warm = (85.0, 8.0, 0.0);
        let (sound, cold, choked) = of(id, || {
            (
                crank(|_| {}, warm),
                crank(|_| {}, (0.0, 0.0, 0.0)),
                crank(|_| {}, (0.0, 0.0, 1.0)),
            )
        });
        println!("{id} warm: {}", started(sound));
        println!("{id} at 0 C, no choke: {}", started(cold));
        println!("{id} at 0 C, choke out: {}", started(choked));
        let sound_s = sound.0.expect("it starts warm");
        assert!(sound_s < 2.5, "{id}: {sound_s} s");
        match train.fuel_kind {
            FuelKind::Petrol => {
                let choked = choked.0.expect("it starts on the choke");
                assert!(
                    choked < 4.0 && cold.0.is_none_or(|cold| cold > 2.0 * choked),
                    "{id}"
                );
                // A bank's plugs dead: it does not start.
                let fittings = def.fittings.as_ref().unwrap();
                for slot in fittings.roles(Role::Plugs) {
                    let dead = of(id, || {
                        crank(
                            move |parts: &mut Parts| {
                                parts.slots[slot].as_mut().unwrap().condition = 0.0;
                            },
                            warm,
                        )
                    });
                    println!(
                        "{id} warm, {} dead: {}",
                        fittings.slots[slot].id,
                        started(dead)
                    );
                    assert!(dead.0.is_none(), "{id}");
                }
            }
            FuelKind::Diesel => {
                let times = train.cold_start.as_ref().expect("a cold start").times;
                let cold_s = cold.0.expect("it starts cold");
                println!(
                    "{id}: {:.2} times as long cold ({times} in the data)",
                    cold_s / sound_s
                );
                assert!(cold_s > 1.5 * sound_s, "{id}");
                // It has no choke to help or to hurt.
                assert_eq!(cold.0, choked.0, "{id}");
                assert_eq!(def.fittings.as_ref().unwrap().roles(Role::Plugs).count(), 0);
            }
        }
        // Worn, it takes longer; worn out or seized, it does not go.
        let worn = of(id, || crank(|parts| parts.wear.engine = 0.2, warm));
        println!("{id} warm, engine at 0.2: {}", started(worn));
        assert!(worn.0.is_none_or(|worn| worn > sound_s), "{id}");
        let seized = of(id, || crank(|parts| parts.wear.seized = true, warm));
        assert!(seized.0.is_none() && seized.1 == 0.0, "{id}: seized");
    }
}

/// The batteries at 1.0, 0.4 and 0.1, on a mild day and at -10 C. With
/// two, the one that is worn is the one the starter has.
#[test]
fn a_tired_battery_cranks_a_truck_slowly_and_a_dead_one_clicks() {
    let defs = Definitions::load();
    for id in TRUCKS {
        let def = defs.get(defs.find(id).unwrap());
        let first = def.fittings.as_ref().unwrap().role(Role::Battery).unwrap();
        let mut rows = Vec::new();
        for condition in [1.0, 0.4, 0.1] {
            for air_c in [8.0, -10.0] {
                let found = of(id, || {
                    crank(
                        move |parts: &mut Parts| {
                            parts.slots[first].as_mut().unwrap().condition = 100.0 * condition;
                        },
                        (air_c, air_c, 1.0),
                    )
                });
                println!(
                    "{id}, a battery at {condition}, {air_c} C: {}",
                    started(found)
                );
                rows.push(found);
            }
        }
        assert!(rows[0].0.is_some(), "{id}: new and mild");
        assert!(rows[1].1 < rows[0].1, "{id}: slower in the cold");
        assert!(
            rows[2].1 < rows[0].1 && rows[3].1 < rows[2].1,
            "{id}: slower tired"
        );
        for dead in &rows[4..] {
            assert_eq!((dead.0, dead.1), (None, 0.0), "{id}");
            assert!(dead.2 >= 1, "{id}: it clicks");
        }
    }
}

/// 0 to 60 km/h with the engine at 1.0 and at 0.5.
#[test]
fn a_worn_truck_engine_is_slower_to_60() {
    for id in TRUCKS {
        let times: Vec<f32> = [1.0, 0.5]
            .into_iter()
            .map(|condition| {
                let worn = move |parts: &mut Parts| parts.wear.engine = condition;
                let accel = of(id, || {
                    run_prepared(Check::Accel, FIXED_HZ, None, &[], &worn)
                });
                let to_60 = value(&accel, "to_60_kmh_s");
                println!("{id}, engine at {condition}: 0 to 60 km/h in {to_60:.1} s");
                to_60
            })
            .collect();
        assert!(times[0] > 0.0, "{id}");
        assert!(times[1] < 0.0 || times[1] > 1.2 * times[0], "{id}");
    }
}
