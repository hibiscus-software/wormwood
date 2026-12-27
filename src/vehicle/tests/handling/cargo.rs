/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cargo's weight on the body (handoff V8): each vehicle empty, half
//! laden and at its payload, on the jeep's rig, course and checks. The
//! load is put on as the cargo puts it (`vehicle::Cargo`, at the cargo's
//! socket); that the items make that load is `vehicle::cargo::tests`.
//! Each test prints what it measured
//! (`cargo test vehicle::tests::handling::cargo -- --nocapture`); the
//! numbers in `docs/decisions/0059-cargo.md` are these.

use bevy::prelude::*;

use super::{
    super::course::{laden, of, run, value},
    DT, KMH, Rig, TARMAC, circle, flick, key_turn, lane_change,
};
use crate::{
    vehicle::{Definitions, RunningGear, debug::checks::Check, definition::powertrain::Gear},
    world::terrain::Surface,
};

/// Each vehicle and the most it carries, kg.
const CARRIES: [(&str, f32); 3] = [("uaz469", 600.0), ("gaz66", 2000.0), ("ural4320", 5000.0)];

/// The data's payloads are the handoff's.
#[test]
fn the_payloads_are_the_handoffs() {
    let defs = Definitions::load();
    for (id, kg) in CARRIES {
        for id in [id.to_owned(), format!("{id}_wreck")] {
            let def = defs.get(defs.find(&id).unwrap());
            assert_eq!(def.cargo.as_ref().unwrap().payload_kg, kg, "{id}");
        }
    }
}

/// How far each wheel has risen from rest once the rig stands, metres.
fn standing_travel(rig: &Rig) -> Vec<f32> {
    rig.app
        .world()
        .get::<RunningGear>(rig.jeep)
        .unwrap()
        .wheels
        .iter()
        .map(|wheel| wheel.travel)
        .collect()
}

/// Empty, half laden and full, each vehicle sits lower, pulls away
/// slower and takes further to stop, and still stands level and still.
#[test]
fn load_weighs_each_vehicle_down() {
    for (id, payload) in CARRIES {
        let mut rows = Vec::new();
        for share in [0.0, 0.5, 1.0] {
            let kg = payload * share;
            let (rest, accel, brake, travel) = laden(kg, || {
                of(id, || {
                    let rig = Rig::new(TARMAC, false, false);
                    (
                        run(Check::Rest),
                        run(Check::Accel),
                        run(Check::Brake(Surface::Tarmac)),
                        standing_travel(&rig),
                    )
                })
            });
            let row = (
                value(&rest, "height_mm"),
                value(&accel, "to_60_kmh_s"),
                value(&brake, "distance_at_60_m"),
            );
            println!(
                "{id} with {kg:.0} kg: height {:+.1} mm, 0-60 in {:.1} s, stops from 60 in {:.1} m, yawed {:.1} deg, tilt {:.2} deg, wheels risen {:?} mm",
                row.0,
                row.1,
                row.2,
                value(&brake, "yawed_deg"),
                value(&rest, "tilt_deg"),
                travel
                    .iter()
                    .map(|travel| (travel * 1000.0).round())
                    .collect::<Vec<_>>()
            );
            println!("{id} with {kg:.0} kg rest: {}", rest.summary());
            // The rig sets it down at its empty height: with a load it
            // drops onto its springs first, and noses a little as it does.
            assert!(value(&rest, "moved_mm") < 20.0, "{id} with {kg} kg");
            assert!(value(&rest, "asleep_s") > 0.0, "{id} with {kg} kg");
            assert!(row.1 > 0.0, "{id} with {kg} kg reaches 60 km/h");
            assert!(value(&brake, "yawed_deg") < 5.0, "{id} with {kg} kg");
            rows.push(row);
        }
        for pair in rows.windows(2) {
            assert!(pair[1].0 < pair[0].0 - 1.0, "{id} sits lower: {rows:?}");
            assert!(pair[1].1 > pair[0].1, "{id} pulls away slower: {rows:?}");
            assert!(
                pair[1].2 > pair[0].2 - 0.5,
                "{id} stops no sooner: {rows:?}"
            );
        }
    }
}

/// The jeep at its payload on the V6b circle, flick and key turn: it
/// does not spin.
#[test]
fn a_full_jeep_does_not_spin() {
    laden(600.0, || {
        for radius in [20.0, 40.0] {
            let result = circle(TARMAC, radius, false);
            println!("full jeep, {radius} m circle: {}", result.row());
            assert_ne!(result.ended, "spun", "{radius} m");
        }
        for seconds in [1.0, 2.0] {
            let tap = flick(TARMAC, 60.0, seconds, false, false);
            println!("full jeep, flick at 60, {seconds} s: {}", tap.row());
            assert!(!tap.spun, "{seconds} s: {}", tap.row());
            assert!(tap.settled.is_some(), "{seconds} s: {}", tap.row());
        }
        let turn = key_turn(TARMAC, 60.0, 2.0, false, false);
        println!("full jeep, key turn at 60, 2 s: {}", turn.row());
        assert!(!turn.spun, "{}", turn.row());
        let lane = lane_change(TARMAC, 60.0);
        println!("full jeep, lane change at 60: {}", lane.outcome.row());
        assert!(lane.completed && !lane.outcome.spun);
    });
}

/// What a laden truck did on the 30 m circle.
#[derive(Default, Debug)]
struct Round {
    limit_g: f32,
    at_kmh: f32,
    lifted_at: Option<f32>,
    most_roll: f32,
    /// The most any wheel rose from rest, metres.
    most_travel: f32,
    ended: &'static str,
}

/// Round a 30 m circle a steady 0.36 km/h faster each second, as the
/// trucks' own test goes, until a wheel lifts and it goes over, slides
/// wide or will go no faster.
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
        let rpm = rig.last().rpm;
        if since - shifted > 2.0 {
            if rpm > 0.8 * limit && lever != top {
                (lever, shifted) = (lever.stepped(1), since);
            } else if rpm < 0.4 * limit && ![Gear::First, Gear::First.stepped(1)].contains(&lever) {
                // Never back to first on the move: it has no synchromesh
                // on the trucks and stays out until they have all but
                // stopped.
                (lever, shifted) = (lever.stepped(-1), since);
            }
        }
        let sample = rig.round(RADIUS, target, Some(lever));
        held += (sample.side_g.abs() - held) * (DT / 0.5);
        let roll = sample.roll.abs().to_degrees();
        round.most_roll = round.most_roll.max(roll);
        let gear = rig.app.world().get::<RunningGear>(rig.jeep).unwrap();
        round.most_travel = gear
            .wheels
            .iter()
            .fold(round.most_travel, |most, wheel| most.max(wheel.travel));
        if since > 3.0 {
            if held > round.limit_g {
                (round.limit_g, round.at_kmh) = (held, sample.speed / KMH);
            }
            let lifted = gear.wheels.iter().any(|wheel| !wheel.grounded);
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

/// The trucks at their payloads: the springs stand within their travel
/// (the model's 0.08 m up, which is what keeps the tyres 35 mm off the
/// platform), and the 30 m circle and the lane change are driven
/// without a spin.
#[test]
fn full_trucks_stay_in_their_travel_and_on_their_wheels() {
    for (id, payload) in [("gaz66", 2000.0), ("ural4320", 5000.0)] {
        let (standing, up, round, lane) = laden(payload, || {
            of(id, || {
                let rig = Rig::new(TARMAC, false, false);
                let up = rig.chassis.suspension.travel_up;
                (
                    standing_travel(&rig),
                    up,
                    round_30(),
                    lane_change(TARMAC, 50.0),
                )
            })
        });
        let most = standing.iter().copied().fold(f32::MIN, f32::max);
        println!(
            "{id} with {payload:.0} kg: standing, the wheels have risen {:?} mm of {:.0}",
            standing
                .iter()
                .map(|travel| (travel * 1000.0).round())
                .collect::<Vec<_>>(),
            up * 1000.0
        );
        println!(
            "{id} with {payload:.0} kg, 30 m circle: {:.2} g at {:.0} km/h, {}, most roll {:.1} deg, most travel {:.0} mm, {}",
            round.limit_g,
            round.at_kmh,
            match round.lifted_at {
                Some(kmh) => format!("a wheel lifts at {kmh:.0} km/h"),
                None => "no wheel lifts".to_owned(),
            },
            round.most_roll,
            round.most_travel * 1000.0,
            round.ended
        );
        println!(
            "{id} with {payload:.0} kg, lane change at 50: {} | most roll {:.1} deg",
            lane.outcome.row(),
            lane.outcome.peak_roll
        );
        // Standing, no wheel is on its bump stop: there is travel left
        // before a tyre comes within the model's 35 mm of the platform.
        assert!(most < up, "{id}: risen {most} m of {up}");
        assert_ne!(round.ended, "spun", "{id}");
        assert_ne!(round.ended, "went over", "{id}");
        assert!(lane.completed && !lane.outcome.spun, "{id}");
    }
}
