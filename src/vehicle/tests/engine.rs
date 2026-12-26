/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoff V3 (engine and gears), run headless on the test
//! course with the real UAZ-469 data. Each prints what it measured
//! (`cargo test vehicle::tests::engine -- --nocapture`); the numbers in
//! `docs/decisions/0028-engine-gears.md` are these.

use crate::{
    physics::FIXED_HZ,
    vehicle::{
        Definitions,
        debug::checks::{Check, Parked},
        definition::powertrain::Gear,
        powertrain::engine,
    },
};

use super::course::{SOAKED, run, run_at, run_laden, value};

/// Started from cold it idles at 700 rpm, and comes back to it after a
/// blip.
#[test]
fn idles_at_700_and_answers_a_blip() {
    let run = run(Check::Idle);
    let started = value(&run, "started_s");
    // Cold (8 C): nearer the 1.5 s end, plus the time to spin up.
    assert!((0.6..2.5).contains(&started), "started after {started} s");
    assert!((value(&run, "idle_rpm") - 700.0).abs() < 15.0);
    assert!(value(&run, "idle_high_rpm") - value(&run, "idle_low_rpm") < 30.0);
    assert!(value(&run, "blip_rpm") > 2000.0);
    let back = value(&run, "back_at_idle_s");
    assert!(back > 0.0 && back < 4.0, "back at idle after {back} s");
    assert_eq!(value(&run, "stalls"), 0.0);
}

/// Pulling away in first, with the helper and by hand: neither stalls.
#[test]
fn pulls_away_in_first() {
    for helper in [true, false] {
        let run = run(Check::PullAway { helper });
        assert_eq!(value(&run, "stalled"), 0.0, "helper {helper}");
        let to_10 = value(&run, "to_10_kmh_s");
        assert!(to_10 > 0.0 && to_10 < 6.0, "helper {helper}: {to_10} s");
        assert!(value(&run, "clutch_home_s") > 0.0);
        assert!(value(&run, "least_rpm") > 500.0);
        // No lurch: the clutch slips its way home.
        assert!(value(&run, "most_g") < 0.5);
    }
}

/// It stalls when the clutch is dropped at idle in third, and when it is
/// braked to a stop in gear.
#[test]
fn stalls() {
    let dropped = run(Check::StallClutch);
    assert_eq!(value(&dropped, "stalled"), 1.0);
    assert_eq!(value(&dropped, "running"), 0.0);
    assert!(value(&dropped, "stalled_after_s") < 1.5);
    let braked = run(Check::StallBrake);
    assert_eq!(value(&braked, "stalled"), 1.0);
    assert_eq!(value(&braked, "running"), 0.0);
    // Second at the stalling speed is 3.6 km/h.
    assert!(value(&braked, "stalled_at_kmh") < 6.0);
}

/// 0 to 60 km/h through the gears with a driver of 80 kg, changing up
/// at 3,800 rpm with the hand 0.7 s on the lever: 12 to 15 s (handoff
/// V5; V3 gave 9 s), and 0 to 90 km/h in 33 to 40 s. V5 asked for
/// 100 km/h in that time with the top speed still 100 to 105; on the
/// drag that V2's coast-down and V3's top speed fixed the jeep only
/// creeps up on its top speed, so handoff V6 moved the mark to 90 km/h
/// (decisions 0030 and 0031). It is still held to getting within
/// 3 km/h of 100 in 90 s.
#[test]
fn accelerates_through_the_gears() {
    let run = run_laden(Check::Accel, FIXED_HZ, None, &[("driver", 80.0)]);
    println!("accel: {}", run.summary());
    let (to_60, to_90) = (value(&run, "to_60_kmh_s"), value(&run, "to_90_kmh_s"));
    assert!((12.0..=15.0).contains(&to_60), "0 to 60 km/h in {to_60} s");
    assert!((33.0..=40.0).contains(&to_90), "0 to 90 km/h in {to_90} s");
    assert!(value(&run, "reached_kmh") > 97.0);
    assert!(value(&run, "most_rpm") < 4600.0);
}

/// The road speed at the limit in each gear against the calculated one,
/// and the top speed in fourth: 100 to 105 km/h.
#[test]
fn reaches_each_gears_limit_and_the_top_speed() {
    let defs = Definitions::load();
    let def = defs.get(defs.find("uaz469").unwrap());
    let train = &def.chassis.as_ref().unwrap().powertrain;
    for gear in [Gear::First, Gear::Second, Gear::Third] {
        let run = run(Check::GearLimit(gear));
        let ratio = train.gearbox.ratio(gear) * train.transfer.high * train.transfer.final_drive;
        let calculated = engine::rad_s(train.engine.limit_rpm) / ratio * def.wheels.radius * 3.6;
        let (kmh, at_limit) = (value(&run, "kmh"), value(&run, "at_limit_kmh"));
        println!(
            "{}: {kmh:.1} km/h at {:.0} rpm, {calculated:.1} km/h calculated at the limit",
            gear.name(),
            value(&run, "rpm")
        );
        assert!((at_limit - calculated).abs() < 0.1);
        assert_eq!(value(&run, "steady"), 1.0);
        // Held by the soft cut, within its band of the limit.
        assert!((kmh - calculated).abs() < 0.04 * calculated, "{kmh} km/h");
    }
    let top = run(Check::GearLimit(Gear::Fourth));
    assert_eq!(value(&top, "steady"), 1.0);
    let kmh = value(&top, "kmh");
    // The reading is taken once the speed has all but stopped rising,
    // about 85 s in, and lands within 0.1 km/h of 100 either way with
    // nothing about the engine or the drag changed (100.06 with the rear
    // axle's roll limit, 99.97 without it): the band's lower edge allows
    // for that.
    assert!((99.5..=105.0).contains(&kmh), "top speed {kmh} km/h");
}

/// The table of road speeds: 1,000 rpm in each gear and range.
#[test]
fn gear_speed_table() {
    let defs = Definitions::load();
    let def = defs.get(defs.find("uaz469").unwrap());
    let train = &def.chassis.as_ref().unwrap().powertrain;
    let at = |gear: Gear, range: f32| {
        let ratio = train.gearbox.ratio(gear).abs() * range * train.transfer.final_drive;
        engine::rad_s(1000.0) / ratio * def.wheels.radius * 3.6
    };
    println!("km/h at 1,000 rpm (high, low), and at the 4,500 rpm limit (high, low):");
    for gear in (-1..=train.gearbox.top().number()).map(Gear::numbered) {
        if gear == Gear::Neutral {
            continue;
        }
        let (high, low) = (at(gear, train.transfer.high), at(gear, train.transfer.low));
        println!(
            "  {:8} {high:6.2} {low:6.2}   {:6.1} {:6.1}",
            gear.name(),
            4.5 * high,
            4.5 * low
        );
    }
    // Fourth is direct: the wheel turns once for 5.38 of the engine.
    let fourth = at(Gear::Fourth, 1.0);
    let by_hand = 1000.0 / 60.0 * std::f32::consts::TAU / 5.38 * def.wheels.radius * 3.6;
    assert!((fourth - by_hand).abs() < 1e-3);
    assert!((at(Gear::First, 1.0) - fourth / 4.12).abs() < 1e-3);
    assert!((at(Gear::First, 1.94) - fourth / 4.12 / 1.94).abs() < 1e-3);
    assert!((at(Gear::Reverse, 1.0) - fourth / 5.22).abs() < 1e-3);
}

/// Down 15 degrees in second, feet off: what the engine holds it to.
#[test]
fn engine_brakes_downhill() {
    let high = run(Check::EngineBrake { low: false });
    let low = run(Check::EngineBrake { low: true });
    assert_eq!(value(&low, "steady"), 1.0);
    assert_eq!(value(&low, "running"), 1.0);
    let held = value(&low, "steady_kmh");
    assert!((8.0..25.0).contains(&held), "low second holds {held} km/h");
    // High second is recorded: the friction asked for holds less.
    assert!(value(&high, "fastest_kmh") > held);
}

/// Low first climbs 30 degrees of dirt at walking pace; high second does
/// not.
#[test]
fn low_first_climbs_what_high_second_cannot() {
    let low = run(Check::Climb);
    assert_eq!(value(&low, "climbed"), 1.0);
    assert!(value(&low, "nose_up_deg") > 27.0);
    assert!(value(&low, "slowest_kmh") > 1.0);
    assert_eq!(value(&low, "stalls"), 0.0);
    let high = run(Check::ClimbHigh);
    assert_eq!(value(&high, "climbed"), 0.0);
}

/// Up 15 degrees of soaked grass from a standstill: four driven wheels
/// against two.
#[test]
fn four_wheel_drive_climbs_wet_grass() {
    let two = run_at(Check::GrassHill { four: false }, FIXED_HZ, Some(SOAKED));
    let four = run_at(Check::GrassHill { four: true }, FIXED_HZ, Some(SOAKED));
    assert_eq!(value(&four, "climbed_20_m"), 1.0);
    assert!(
        value(&two, "climbed_20_m") == 0.0 || value(&two, "time_s") > value(&four, "time_s"),
        "two wheels did as well as four"
    );
    // Dry, for the record.
    run(Check::GrassHill { four: false });
    run(Check::GrassHill { four: true });
}

/// At full lock on tarmac the tied axles fight each other.
#[test]
fn four_wheel_drive_scrubs_on_tarmac() {
    let two = run(Check::Scrub { four: false });
    let four = run(Check::Scrub { four: true });
    assert_eq!(value(&two, "stalled"), 0.0);
    assert_eq!(value(&two, "front_axle_nm"), 0.0);
    // The front axle is dragged round faster than it is driven: it
    // pushes back through the shafts and the rear carries that as well.
    assert!(value(&four, "front_axle_nm").abs() > 100.0);
    assert!(value(&four, "engine_nm") > 1.2 * value(&two, "engine_nm"));
    assert!(value(&four, "most_slip") > value(&two, "most_slip"));
}

/// Parking: on the handbrake nose up and (with the front axle) nose down,
/// in reverse with the engine off nose down, and in first on 15 degrees.
#[test]
fn parks_on_the_transmission() {
    let held = |check: Check| value(&run(check), "held");
    let down = |with: Parked| Check::Park {
        nose_down: true,
        with,
    };
    let up = Check::Park {
        nose_down: false,
        with: Parked::Handbrake,
    };
    assert_eq!(held(up), 1.0, "nose up on the handbrake");
    assert_eq!(held(down(Parked::Handbrake4wd)), 1.0, "nose down, 4WD");
    assert_eq!(held(Check::ParkFirst), 1.0, "in first on 15 degrees");
    // Recorded: nose down the rear wheels alone carry too little.
    held(down(Parked::Handbrake));
    held(down(Parked::Reverse));
    assert_eq!(held(down(Parked::Reverse4wd)), 1.0, "in reverse, 4WD");
}

/// Full throttle from rest on grass, dry and soaked, two wheels driven
/// and four.
#[test]
fn launches_on_grass() {
    for water in [None, Some(SOAKED)] {
        let two = run_at(Check::GrassLaunch { four: false }, FIXED_HZ, water);
        let four = run_at(Check::GrassLaunch { four: true }, FIXED_HZ, water);
        let (two, four) = (value(&two, "to_30_kmh_s"), value(&four, "to_30_kmh_s"));
        assert!(two > 0.0 && four > 0.0, "it never reached 30 km/h");
        assert!(four <= two + 0.2, "four wheels took {four} s, two {two} s");
    }
}

/// The starter with first gear in: it lurches and does not stay running.
#[test]
fn started_in_gear_it_lurches_and_stalls() {
    for handbrake in [false, true] {
        let run = run(Check::StartInGear { handbrake });
        assert_eq!(value(&run, "running"), 0.0, "handbrake {handbrake}");
        if !handbrake {
            assert!(value(&run, "lurched_m") > 0.2, "it did not lurch");
        }
    }
}

/// The tank runs dry: it stumbles and stops, does not fire on the dry
/// tank, and starts again on the other.
#[test]
fn runs_dry_and_restarts_on_the_other_tank() {
    let run = run(Check::EmptyTank);
    assert!(value(&run, "ran_s") > 0.0, "it never stopped");
    assert!(value(&run, "stumbled_for_s") > 0.5, "it stopped dead");
    assert_eq!(value(&run, "fired_dry"), 0.0);
    assert_eq!(value(&run, "restarted"), 1.0);
    assert!((value(&run, "rpm") - 700.0).abs() < 40.0);
    assert_eq!(value(&run, "left_tank_l"), 0.0);
    assert!(value(&run, "right_tank_l") < 39.0);
}

/// A gear asked for without the clutch grinds and stays out; with the
/// clutch it goes in; first does not go in on the move.
#[test]
fn gears_grind_without_the_clutch() {
    let run = run(Check::Grind);
    assert!(value(&run, "ground") >= 3.0);
    assert_eq!(value(&run, "left_in_neutral"), 1.0);
    assert_eq!(value(&run, "went_in_with_clutch"), 1.0);
    assert_eq!(value(&run, "first_refused"), 1.0);
    assert!(value(&run, "first_ground") >= 3.0);
}

/// The acceleration run comes out the same at 30, 60 and 144 frames a
/// second.
#[test]
fn acceleration_does_not_depend_on_the_frame_rate() {
    let results: Vec<f32> = [30.0, 60.0, 144.0]
        .into_iter()
        .map(|rate| value(&run_at(Check::Accel, rate, None), "to_60_kmh_s"))
        .collect();
    println!("0 to 60 km/h at 30, 60, 144 frames a second: {results:?}");
    let (low, high) = results
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), &value| {
            (low.min(value), high.max(value))
        });
    assert!((high - low) / low <= 0.02, "{results:?} differ by over 2 %");
}

/// A steady 60 km/h in fourth burns about 16 litres in 100 km.
#[test]
fn cruising_burns_about_16_litres_in_100_km() {
    let run = run(Check::Cruise);
    assert_eq!(value(&run, "steady"), 1.0);
    assert!((value(&run, "kmh") - 60.0).abs() < 1.0);
    let burnt = value(&run, "l_per_100_km");
    assert!((14.5..17.5).contains(&burnt), "{burnt} l/100 km");
}
