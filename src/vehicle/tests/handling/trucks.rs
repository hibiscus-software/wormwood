/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The targets of handoff VT1, for every vehicle that has them written
//! here: the jeep's rig, course and checks, run on the trucks. Each test
//! prints what it measured
//! (`cargo test vehicle::tests::handling::trucks -- --nocapture`); the
//! numbers in `docs/decisions/0050-trucks.md` are these.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    super::course::{of, run, value},
    DT, GRAVEL, KMH, MANUAL, Plain, Rig, SLOPE, Script, TARMAC, flick, key_brake_in_a_turn,
    key_turn, lane_change,
};
use crate::{
    physics::GameLayer,
    vehicle::{
        Definitions, RunningGear, VehicleControls, debug::checks::Check,
        definition::powertrain::Gear,
    },
    world::terrain::{Surface, SurfaceTag},
};

/// What a truck is held to.
struct Truck {
    id: &'static str,
    /// Its top speed, km/h, and the radius of its turning circle at the
    /// outer front wheel, metres: the handoff's table.
    top_kmh: f32,
    turns_in_m: f32,
}

const TRUCKS: [Truck; 2] = [
    Truck {
        id: "gaz66",
        top_kmh: 90.0,
        turns_in_m: 9.5,
    },
    Truck {
        id: "ural4320",
        top_kmh: 85.0,
        turns_in_m: 11.0,
    },
];

/// A rig of this truck on a slope, its gearbox the driver's own.
fn on_a_slope(plain: Plain, slope: f32, four: bool) -> Rig {
    SLOPE.set(slope);
    MANUAL.set(true);
    let rig = Rig::new(plain, four, false);
    SLOPE.set(0.0);
    MANUAL.set(false);
    rig
}

fn controls(rig: &mut Rig) -> Mut<'_, VehicleControls> {
    rig.app
        .world_mut()
        .get_mut::<VehicleControls>(rig.jeep)
        .unwrap()
}

fn place(rig: &Rig) -> Transform {
    *rig.app.world().get::<Transform>(rig.jeep).unwrap()
}

fn gear(rig: &Rig) -> &RunningGear {
    rig.app.world().get::<RunningGear>(rig.jeep).unwrap()
}

/// It stands at the height it was drawn at, level, and does not move.
#[test]
fn they_stand_at_their_ride_height() {
    for truck in &TRUCKS {
        let rest = of(truck.id, || run(Check::Rest));
        println!("{} rest: {}", truck.id, rest.summary());
        assert!(
            value(&rest, "height_mm").abs() <= 10.0,
            "{}: {}",
            truck.id,
            rest.summary()
        );
        assert!(value(&rest, "tilt_deg") < 0.5, "{}", truck.id);
        assert!(value(&rest, "moved_mm") < 5.0, "{}", truck.id);
        assert!(value(&rest, "asleep_s") > 0.0, "{}", truck.id);
    }
}

/// Ten seconds on a 10 degree slope with the handbrake alone, nose up
/// and nose down: the millimetres it crept.
#[test]
fn the_handbrake_holds_them_on_10_degrees() {
    for truck in &TRUCKS {
        for slope in [10.0, -10.0] {
            let crept = of(truck.id, || {
                let mut rig = on_a_slope(TARMAC, slope, false);
                controls(&mut rig).handbrake = true;
                // On the handbrake, the pedal let go.
                for _ in 0..(2.0 / DT) as usize {
                    controls(&mut rig).handbrake = true;
                    rig.script(Script::default());
                }
                let from = place(&rig).translation;
                for _ in 0..(10.0 / DT) as usize {
                    controls(&mut rig).handbrake = true;
                    rig.script(Script::default());
                }
                place(&rig).translation.distance(from)
            });
            println!(
                "{} on {slope} degrees, handbrake: crept {:.2} mm in 10 s",
                truck.id,
                crept * 1000.0
            );
            assert!(crept < 0.01, "{}: {crept} m", truck.id);
        }
    }
}

/// Flat out through the gears: 0 to 60 km/h, and the speed it settles
/// at in top.
#[test]
fn they_reach_their_top_speed() {
    for truck in &TRUCKS {
        let (accel, top) = of(truck.id, || {
            let top = Definitions::load();
            let top = top
                .get(top.find(truck.id).unwrap())
                .chassis
                .as_ref()
                .unwrap()
                .powertrain
                .gearbox
                .top();
            (run(Check::Accel), run(Check::GearLimit(top)))
        });
        println!("{} accel: {}", truck.id, accel.summary());
        println!("{} top gear: {}", truck.id, top.summary());
        let kmh = value(&top, "kmh");
        assert!(
            (kmh / truck.top_kmh - 1.0).abs() <= 0.05,
            "{}: {kmh} km/h",
            truck.id
        );
        assert!(value(&accel, "to_60_kmh_s") > 0.0, "{}", truck.id);
    }
}

/// Braked from 60 km/h on tarmac.
#[test]
fn they_stop_from_60() {
    for truck in &TRUCKS {
        let brake = of(truck.id, || run(Check::Brake(Surface::Tarmac)));
        println!("{} brake: {}", truck.id, brake.summary());
        let metres = value(&brake, "distance_at_60_m");
        assert!((20.0..45.0).contains(&metres), "{}: {metres} m", truck.id);
        assert!(value(&brake, "yawed_deg") < 5.0, "{}", truck.id);
    }
}

/// Up `slope` degrees from a standstill on it, in first of the low
/// range with every axle driving, the throttle key held for ten
/// seconds: the metres made and the speed at the end, m/s.
fn climb(plain: Plain, slope: f32) -> (f32, f32) {
    let mut rig = on_a_slope(plain, slope, true);
    {
        let mut controls = controls(&mut rig);
        controls.gear = Gear::First;
        controls.low_range = true;
        controls.front_drive = true;
    }
    let from = place(&rig).translation;
    for _ in 0..(10.0 / DT) as usize {
        rig.keys(true, false, 0.0);
    }
    (place(&rig).translation.distance(from), rig.last().speed)
}

/// 25 degrees in low first, on tarmac and on gravel.
#[test]
fn they_climb_25_degrees_in_low_first() {
    for truck in &TRUCKS {
        for plain in [TARMAC, GRAVEL] {
            let (made, speed) = of(truck.id, || climb(plain, 25.0));
            println!(
                "{} up 25 degrees of {}: {made:.1} m in 10 s, {:.1} km/h at the end",
                truck.id,
                plain.name,
                speed / KMH
            );
            assert!(made > 5.0 && speed > 0.5, "{} on {}", truck.id, plain.name);
        }
    }
}

/// Full lock at a walk: the radius of the circle the outer front wheel
/// goes round, metres.
fn turning_circle(id: &'static str) -> f32 {
    let mut rig = Rig::new(TARMAC, false, false);
    let (mut speed, mut yaw, mut steps) = (0.0f32, 0.0f32, 0u32);
    for step in 0..(45.0 / DT) as usize {
        let short = 6.0 * KMH - rig.last().speed;
        let sample = rig.script(Script {
            throttle: (0.15 + 3.0 * short).clamp(0.0, 1.0),
            steer: 1.0,
            gear: Gear::First,
            ..default()
        });
        if step as f32 * DT > 30.0 {
            speed += sample.speed;
            yaw += sample.yaw_rate;
            steps += 1;
        }
    }
    let radius = speed / yaw.max(1e-3);
    let world = rig.app.world();
    let place = place(&rig);
    let going = world
        .get::<LinearVelocity>(rig.jeep)
        .unwrap()
        .0
        .with_y(0.0)
        .normalize();
    let centre = place.translation + Vec3::Y.cross(going) * radius;
    let defs = world.resource::<Definitions>();
    let def = defs.get(defs.find(id).unwrap());
    let outer = place.transform_point(def.rig.wheel_centres[rig.front[1]]);
    let _ = steps;
    outer.xz().distance(centre.xz())
}

#[test]
fn they_turn_in_their_circles() {
    for truck in &TRUCKS {
        let radius = of(truck.id, || turning_circle(truck.id));
        println!(
            "{} turning circle: {radius:.2} m at the outer front wheel ({} m wanted)",
            truck.id, truck.turns_in_m
        );
        assert!(
            (radius / truck.turns_in_m - 1.0).abs() <= 0.10,
            "{}: {radius} m",
            truck.id
        );
    }
}

/// What a 30 m circle came to.
#[derive(Debug, Default)]
struct Round {
    /// The speed a wheel first left the ground at, km/h.
    lifted_at: Option<f32>,
    /// The most lateral g held over half a second, and the speed then.
    limit_g: f32,
    at_kmh: f32,
    most_roll: f32,
    ended: &'static str,
}

/// Round a 30 m circle a steady 0.36 km/h faster each second, until a
/// wheel lifts and it goes over, slides wide or will go no faster.
fn round_30() -> Round {
    const RADIUS: f32 = 30.0;
    let mut rig = Rig::new(TARMAC, false, false);
    let limit = rig.chassis.powertrain.engine.limit_rpm;
    let top = rig.chassis.powertrain.gearbox.top();
    let began = rig.time;
    let mut round = Round {
        ended: "still going after 300 s",
        ..default()
    };
    let (mut lever, mut shifted, mut held) = (Gear::First, 0.0f32, 0.0f32);
    let mut airborne = 0.0f32;
    for _ in 0..(300.0 / DT) as usize {
        let since = rig.time - began;
        let target = 3.0 + 0.1 * since;
        // Up before the governor, down before it lugs.
        let rpm = rig.last().rpm;
        if since - shifted > 2.0 {
            if rpm > 0.8 * limit && lever != top {
                (lever, shifted) = (lever.stepped(1), since);
            } else if rpm < 0.4 * limit && lever != Gear::First {
                (lever, shifted) = (lever.stepped(-1), since);
            }
        }
        let sample = rig.round(RADIUS, target, Some(lever));
        held += (sample.side_g.abs() - held) * (DT / 0.5);
        let roll = sample.roll.abs().to_degrees();
        round.most_roll = round.most_roll.max(roll);
        if since > 3.0 {
            if held > round.limit_g {
                (round.limit_g, round.at_kmh) = (held, sample.speed / KMH);
            }
            // Off the ground for a fifth of a second, not for a step.
            let lifted = gear(&rig).wheels.iter().any(|wheel| !wheel.grounded);
            airborne = if lifted { airborne + DT } else { 0.0 };
            if airborne > 0.2 && round.lifted_at.is_none() {
                round.lifted_at = Some(sample.speed / KMH);
            }
        }
        let wide = rig.from_centre(RADIUS) - RADIUS;
        if roll > 45.0 {
            round.ended = "went over";
        } else if sample.slip_deg().abs() > 45.0 {
            round.ended = "spun";
        } else if wide > 3.0 {
            round.ended = "pushed wide";
        } else if since > 20.0 && sample.speed < target - 3.0 {
            round.ended = "would go no faster";
        } else {
            continue;
        }
        break;
    }
    round
}

/// The handling tests of V6b, by the keys on tarmac, and the 30 m circle.
#[test]
fn they_keep_their_wheels_under_them() {
    for truck in &TRUCKS {
        let id = truck.id;
        let lane = of(id, || lane_change(TARMAC, 50.0));
        println!(
            "{id} lane change at 50: {} | most roll {:.1} deg",
            lane.outcome.row(),
            lane.outcome.peak_roll
        );
        assert!(lane.completed, "{id}");
        assert!(lane.outcome.peak_roll < 20.0, "{id}");
        let tap = of(id, || flick(TARMAC, 60.0, 1.0, false, false));
        println!(
            "{id} flick at 60, 1 s: {} | most roll {:.1} deg",
            tap.row(),
            tap.peak_roll
        );
        assert!(!tap.spun && tap.peak_roll < 20.0, "{id}");
        assert!(tap.settled.is_some_and(|after| after <= 3.0), "{id}");
        let turn = of(id, || key_turn(TARMAC, 60.0, 2.0, false, false));
        println!(
            "{id} key turn at 60, 2 s: {} | most roll {:.1} deg",
            turn.row(),
            turn.peak_roll
        );
        assert!(!turn.spun && turn.peak_roll < 25.0, "{id}");
        let braked = of(id, || key_brake_in_a_turn(TARMAC, 60.0));
        println!(
            "{id} brake key in a turn at 60: {} | most roll {:.1} deg",
            braked.row(),
            braked.peak_roll
        );
        assert!(!braked.spun && braked.peak_roll < 25.0, "{id}");
        let round = of(id, round_30);
        println!(
            "{id} 30 m circle: {:.2} g at {:.0} km/h, {}, most roll {:.1} deg, {}",
            round.limit_g,
            round.at_kmh,
            match round.lifted_at {
                Some(kmh) => format!("a wheel lifts at {kmh:.0} km/h"),
                None => "no wheel lifts".to_owned(),
            },
            round.most_roll,
            round.ended
        );
        assert_ne!(round.ended, "spun", "{id}");
    }
}

/// Over a log `thick` metres through lying across its way, at a crawl
/// in low first: the least load each wheel carried while any of them
/// was on it, newtons, the most either balance beam tilted, degrees,
/// and whether it got across.
fn over_a_log(thick: f32) -> (Vec<f32>, f32, bool) {
    const LOG_Z: f32 = -12.0;
    MANUAL.set(true);
    let mut rig = Rig::new(TARMAC, true, false);
    MANUAL.set(false);
    rig.app.world_mut().spawn((
        RigidBody::Static,
        Collider::cylinder(0.5 * thick, 8.0),
        GameLayer::terrain(),
        SurfaceTag(Surface::Tarmac),
        Transform::from_xyz(0.0, 0.5 * thick, LOG_Z)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
    ));
    {
        let mut controls = controls(&mut rig);
        controls.gear = Gear::First;
        controls.low_range = true;
        controls.front_drive = true;
    }
    let bogie = rig.chassis.bogie.clone();
    let axles = rig.chassis.axles.clone();
    let wheels = gear(&rig).wheels.len();
    let (mut least, mut tilted) = (vec![f32::INFINITY; wheels], 0.0f32);
    for _ in 0..(120.0 / DT) as usize {
        let slow = rig.last().speed < 0.8;
        rig.keys(slow, false, 0.0);
        let gear = gear(&rig);
        let near = gear
            .wheels
            .iter()
            .any(|wheel| (wheel.centre.z - LOG_Z).abs() < 1.0);
        if near {
            for (least, wheel) in least.iter_mut().zip(&gear.wheels) {
                *least = least.min(if wheel.grounded { wheel.load } else { 0.0 });
            }
            if let Some(bogie) = &bogie {
                let (ahead, behind) = (&axles[bogie.axles.0], &axles[bogie.axles.1]);
                for (front, rear) in [(ahead.left, behind.left), (ahead.right, behind.right)] {
                    let apart = gear.wheels[front].travel - gear.wheels[rear].travel;
                    let tilt = (0.5 * apart / bogie.arm).clamp(-1.0, 1.0).asin();
                    tilted = tilted.max(tilt.abs().to_degrees());
                }
            }
        }
        if place(&rig).translation.z < LOG_Z - 9.0 {
            return (least, tilted, true);
        }
    }
    (least, tilted, false)
}

/// The three-axle truck's axles move 0.08 m either way in the model, so
/// its two rear axles can stand at most 0.16 m apart: a log 0.10 m
/// through is crossed with every wheel loaded and the balance beams
/// inside what the model allows them. The handoff's 0.3 m log is more
/// than the model's travel: it is crossed, with one axle of the bogie
/// hanging while the other is on top.
#[test]
fn the_bogie_follows_a_log() {
    let id = "ural4320";
    let defs = Definitions::load();
    let def = defs.get(defs.find(id).unwrap());
    let bogie = def.chassis.as_ref().unwrap().bogie.as_ref().unwrap();
    let beam = def
        .parts
        .iter()
        .find(|part| part.node == bogie.beams.0)
        .unwrap();
    let mut rows = Vec::new();
    for thick in [0.10, 0.15, 0.30] {
        let (least, tilted, across) = of(id, || over_a_log(thick));
        println!(
            "{id} over a {thick} m log: least loads {:?} N, beams tilt {tilted:.1} of {:.1} \
             degrees, {}",
            least.iter().map(|load| load.round()).collect::<Vec<_>>(),
            beam.range.1,
            if across { "across" } else { "NOT across" }
        );
        assert!(across, "{thick} m");
        rows.push((least, tilted));
    }
    let (least, tilted) = &rows[0];
    assert!(least.iter().all(|&load| load > 0.0), "{least:?}");
    assert!(*tilted <= beam.range.1 + 0.01, "{tilted}");
    assert!(*tilted > 2.0, "the beams follow the ground: {tilted}");
    // On the thicker one the front axle at least never leaves the ground.
    assert!(rows[2].0[..2].iter().all(|&load| load > 0.0));
}

/// Braked to a stop by the keys, held there and driven off again, the
/// engine is running all the while: with the automatic gearbox, and
/// with the driver's own lever and the clutch helper (Cody, during
/// VT1: "it still stalls out when stopping").
#[test]
fn braking_to_a_stop_by_the_keys_does_not_stall_it() {
    use crate::vehicle::EngineState;
    for id in ["uaz469", "gaz66", "ural4320"] {
        for plain in [TARMAC, GRAVEL, super::WET_GRASS] {
            for (kmh, manual) in [(20.0, false), (40.0, false), (30.0, true)] {
                let (least, stalled) = of(id, || {
                    MANUAL.set(manual);
                    let mut rig = Rig::new(plain, false, true);
                    MANUAL.set(false);
                    if manual {
                        controls(&mut rig).gear = Gear::Second;
                        for _ in 0..(20.0 / DT) as usize {
                            if rig.last().speed >= kmh * KMH {
                                break;
                            }
                            rig.keys(true, false, 0.0);
                        }
                    } else {
                        rig.cruise(kmh);
                    }
                    let (mut least, mut stalled) = (f32::INFINITY, None);
                    let mut watch = |rig: &mut Rig, throttle, brake, seconds: f32, what| {
                        for _ in 0..(seconds / DT) as usize {
                            rig.keys(throttle, brake, 0.0);
                            let state = rig.app.world().get::<EngineState>(rig.jeep).unwrap();
                            least = least.min(state.rpm);
                            if !state.running && stalled.is_none() {
                                stalled = Some((what, rig.time, rig.last().speed / KMH));
                            }
                        }
                    };
                    // Hard on the brake to a stop; the automatic takes
                    // reverse if it is held on, so it is let go there.
                    for _ in 0..(15.0 / DT) as usize {
                        if rig.last().speed.abs() < 0.3 {
                            break;
                        }
                        watch(&mut rig, false, true, DT, "braking");
                    }
                    watch(&mut rig, false, false, 3.0, "standing");
                    watch(&mut rig, true, false, 3.0, "pulling away");
                    watch(&mut rig, false, true, 2.0, "braking again");
                    (least, stalled)
                });
                println!(
                    "{id} on {} from {kmh} km/h, {}: least {least:.0} rpm, {}",
                    plain.name,
                    if manual { "own lever" } else { "automatic" },
                    match stalled {
                        Some((what, at, kmh)) =>
                            format!("STALLED {what} at {at:.1} s, {kmh:.1} km/h"),
                        None => "running throughout".to_owned(),
                    }
                );
                assert!(stalled.is_none(), "{id} on {}", plain.name);
            }
        }
    }
}
