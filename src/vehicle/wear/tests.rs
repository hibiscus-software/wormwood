/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoff V7 that need only the numbers: the wear's step
//! run by itself for minutes and hours of the jeep's time, with the real
//! UAZ-469 data. Each prints what it measured
//! (`cargo test vehicle::wear -- --nocapture`); the figures in
//! `docs/decisions/0045-wear-failure.md` are these. What needs the jeep
//! on its wheels is in `vehicle::tests::wear`.

use super::{
    age::{self, Day, MIXED},
    health::{self, Seen},
    impact::{self, Zone},
    step::{self, Rolled, Sample, WearRun},
    *,
};
use crate::{
    vehicle::{
        PartsState, Preset,
        definition::{parts::Role, powertrain::Gear},
        parts::status::{Standing, condition},
        tests::jeep_def,
    },
    world::terrain::Surface,
};

/// A step of the checks, seconds.
const DT: f32 = 0.1;
/// A mild day, the choke home.
const MILD: Day = Day {
    air_c: 8.0,
    choke: 0.0,
};
/// Warm: the thermostat's temperature.
const WARM: f32 = 85.0;

fn wear() -> &'static crate::vehicle::definition::wear::WearDef {
    jeep_def().wear.as_ref().unwrap()
}

fn complete() -> Parts {
    Parts::new(jeep_def(), &Preset::Complete)
}

fn slot(role: Role) -> usize {
    jeep_def().fittings.as_ref().unwrap().role(role).unwrap()
}

/// Sets the condition of the part of this role, 0 to 1.
fn set(parts: &mut Parts, role: Role, condition: f32) {
    parts.slots[slot(role)].as_mut().unwrap().condition = 100.0 * condition;
}

fn of(parts: &Parts, role: Role) -> f32 {
    share(parts.slots[slot(role)].as_ref().unwrap().condition)
}

/// The engine idling where it stands.
fn idling() -> Sample {
    Sample {
        running: true,
        rpm: 700.0,
        load: 0.07,
        power: 0.02,
        air_c: MILD.air_c,
        wheels: vec![Rolled::default(); 4],
        ..Default::default()
    }
}

/// On the tarmac road at 60 km/h.
fn cruising() -> Sample {
    age::sample(&MIXED[1], &MILD, 4)
}

/// Parked, the engine stopped.
fn parked() -> Sample {
    Sample {
        air_c: MILD.air_c,
        wheels: vec![Rolled::default(); 4],
        ..Default::default()
    }
}

/// A jeep's wear stepped by itself.
struct Bench {
    parts: Parts,
    run: WearRun,
    temperature: f32,
    events: Vec<Event>,
    /// Seconds stepped.
    time: f32,
}

impl Bench {
    fn warm() -> Self {
        Self {
            parts: complete(),
            run: WearRun::default(),
            temperature: WARM,
            events: Vec::new(),
            time: 0.0,
        }
    }

    fn step(&mut self, sample: &Sample) {
        self.step_of(jeep_def(), sample);
    }

    fn step_of(&mut self, def: &crate::vehicle::VehicleDef, sample: &Sample) {
        // The crank turns on with the engine's speed, for the misfires.
        let mut sample = sample.clone();
        sample.turns = (self.time * sample.rpm / 60.0) as u32;
        step::tick(
            def,
            &mut self.parts,
            &mut self.run,
            &mut self.temperature,
            &sample,
            DT,
            &mut self.events,
        );
        self.time += DT;
    }

    fn run(&mut self, sample: &Sample, seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            self.step(sample);
        }
    }

    /// Steps until `done`, for `limit` seconds at the most; the seconds
    /// it took.
    fn until(&mut self, sample: &Sample, limit: f32, done: impl Fn(&Self) -> bool) -> Option<f32> {
        let from = self.time;
        while self.time - from < limit {
            self.step(sample);
            if done(self) {
                return Some(self.time - from);
            }
        }
        None
    }

    fn told(&self, event: Event) -> bool {
        self.events.contains(&event)
    }

    fn health(&self, choke: f32) -> health::Health {
        health::engine(
            jeep_def(),
            &self.parts,
            &Seen {
                engine_c: self.temperature,
                air_c: MILD.air_c,
                choke,
            },
        )
    }

    /// The panel's word for a line.
    fn word(&self, group: &str, name: &str) -> (String, Standing) {
        let overheating = PartsState::of(jeep_def(), &self.parts, self.temperature).overheating;
        condition(jeep_def(), &self.parts, overheating)
            .into_iter()
            .find(|found| found.title == group)
            .and_then(|group| group.lines.into_iter().find(|line| line.name == name))
            .map(|line| (line.value, line.standing))
            .unwrap_or_else(|| panic!("no {group} / {name}"))
    }
}

fn minutes(seconds: Option<f32>) -> String {
    seconds.map_or("never".to_owned(), |seconds| {
        format!("{:.1} min", seconds / 60.0)
    })
}

/// A healthy jeep driven for two hours on mixed roads: nothing fails,
/// everything is still Good, the oil and the coolant within a litre of
/// full.
#[test]
fn two_hours_of_mixed_roads_leave_a_healthy_jeep_good() {
    let def = jeep_def();
    let fluids = &def.fittings.as_ref().unwrap().fluids;
    let mut bench = Bench::warm();
    bench.temperature = MILD.air_c;
    let (mut hottest, mut km) = (0.0f32, 0.0);
    // Ten rounds of the mixed roads, twelve minutes each.
    for _ in 0..10 {
        km += age::drive(
            def,
            &mut bench.parts,
            &mut bench.run,
            &mut bench.temperature,
            &MIXED,
            &MILD,
            (720.0, DT),
            &mut bench.events,
        );
        hottest = hottest.max(bench.temperature);
    }
    let parts = &bench.parts;
    println!(
        "two hours, {km:.0} km: engine {:.4}, plugs {:.4}, radiator {:.4}, battery {:.4}, tyres {:.4}, oil {:.3} L, coolant {:.2} L, hottest {hottest:.1} C, events {:?}",
        parts.wear.engine,
        of(parts, Role::Plugs),
        of(parts, Role::Radiator),
        of(parts, Role::Battery),
        of(parts, Role::Wheel(0)),
        parts.oil,
        parts.coolant,
        bench.events,
    );
    assert!(bench.events.is_empty(), "{:?}", bench.events);
    assert!((78.0..=82.0).contains(&km), "{km} km");
    for name in ["Engine", "Battery", "Radiator", "Spark plugs"] {
        assert_eq!(bench.word("Engine", name).0, "Good", "{name}");
    }
    for name in [
        "Front left",
        "Front right",
        "Rear left",
        "Rear right",
        "Spare",
    ] {
        assert_eq!(bench.word("Wheels", name).0, "Good", "{name}");
    }
    assert!(parts.oil > fluids.oil_l - 1.0 && parts.oil < fluids.oil_l);
    assert_eq!(parts.coolant, fluids.coolant_l);
    assert!(hottest < fluids.overheat_c - 5.0, "{hottest} C");
    // The rates as they are stated: 0.3 L of oil in 1,000 km, the
    // engine's condition by the hour, the tyres' by the kilometre (and a
    // little more for the slip the scripted drive has).
    let burnt = (fluids.oil_l - parts.oil) / km * 1000.0;
    assert!((0.25..=0.40).contains(&burnt), "{burnt} L in 1000 km");
    let engine = (1.0 - parts.wear.engine) / 2.0;
    assert!((engine - wear().engine.per_hour).abs() < 2e-4, "{engine}");
    let tyre = (1.0 - of(parts, Role::Wheel(0))) / km;
    assert!(
        (1.0..=2.0).contains(&(tyre / wear().tyres.per_km)),
        "{tyre}"
    );
}

/// Without coolant: 105 C in about three minutes at idle from warm,
/// then 115 and 125; the power falls at each; it stops and will not
/// start until it has cooled, sooner with the hood up; pushed on, it
/// seizes.
#[test]
fn without_coolant_it_overheats_stops_and_seizes_if_pushed() {
    let heat = &wear().heat;
    let overheat = jeep_def().fittings.as_ref().unwrap().fluids.overheat_c;
    for (name, sample) in [("idling", idling()), ("on the road", cruising())] {
        let mut bench = Bench::warm();
        bench.parts.coolant = 0.0;
        let to_105 = bench.until(&sample, 3600.0, |bench| bench.temperature > overheat);
        assert!(bench.told(Event::Steam(true)), "{name}");
        let power = |bench: &Bench| health::heat_power(heat, overheat, bench.temperature);
        let power_105 = power(&bench);
        let to_115 = bench.until(&sample, 3600.0, |bench| bench.temperature > heat.boil_c);
        let power_115 = power(&bench);
        let to_125 = bench.until(&sample, 3600.0, |bench| bench.temperature >= heat.stop_c);
        let stopped = bench.health(0.0);
        println!(
            "no coolant, {name}: 105 C after {}, 115 C {} later, 125 C {} later; power {power_105:.2}, {power_115:.2}, {:.2}; engine condition {:.2}",
            minutes(to_105),
            minutes(to_115),
            minutes(to_125),
            stopped.power,
            bench.parts.wear.engine,
        );
        assert_eq!((power_105, power_115, stopped.power), (0.85, 0.6, 0.0));
        assert!(bench.parts.wear.engine < 0.95, "boiling wears it fast");
        assert!(!stopped.starts && bench.parts.wear.cooked, "{name}");
        assert!(
            !bench.parts.wear.seized,
            "{name}: it stops before it seizes"
        );
        if name == "idling" {
            let to_105 = to_105.unwrap();
            assert!((150.0..=210.0).contains(&to_105), "{to_105} s");
        }
        // Stopped: it cools, and starts again below 95 C.
        let mut open = Bench::warm();
        (open.parts, open.temperature) = (bench.parts.clone(), bench.temperature);
        let shut = bench.until(&parked(), 7200.0, |bench| !bench.parts.wear.cooked);
        let hood_up = Sample {
            hood_open: true,
            ..parked()
        };
        let opened = open.until(&hood_up, 7200.0, |bench| !bench.parts.wear.cooked);
        println!(
            "no coolant, {name}: starts again after {} with the hood shut, {} with it open",
            minutes(shut),
            minutes(opened)
        );
        assert!(bench.temperature < heat.restart_c && bench.health(0.0).starts);
        assert!(opened.unwrap() < 0.7 * shut.unwrap());
        assert!(bench.told(Event::Steam(false)));
    }
    // Pushed on: it gives nothing at 125 C, and left in gear the road
    // turns it. Twenty seconds of that and it seizes.
    let mut bench = Bench::warm();
    bench.parts.coolant = 0.0;
    bench.temperature = heat.stop_c;
    let dragged = Sample {
        rpm: 1500.0,
        ..cruising()
    };
    let seized = bench.until(&dragged, 60.0, |bench| bench.parts.wear.seized);
    println!("pushed on at 125 C: seized after {seized:?} s");
    assert!((seized.unwrap() - heat.seize_s).abs() < 0.5);
    assert!(bench.told(Event::Seized) && bench.parts.wear.engine == 0.0);
    let health = bench.health(0.0);
    assert!(!health.runs && health.starter == 0.0);
    assert_eq!(bench.word("Engine", "Engine").0, "Failed");
}

/// Without oil: the lamp, no pressure, and seizure in a minute under
/// load, about four at idle.
#[test]
fn without_oil_the_lamp_lights_and_it_seizes() {
    let mut bench = Bench::warm();
    bench.parts.oil = 0.0;
    let state = PartsState::of(jeep_def(), &bench.parts, WARM);
    assert!(state.oil_low && state.oil == 0.0);
    let hard = Sample {
        load: 1.0,
        power: 0.8,
        rpm: 3000.0,
        ..cruising()
    };
    let loaded = bench.until(&hard, 600.0, |bench| bench.parts.wear.seized);
    assert!(bench.told(Event::Seized));
    let mut idle = Bench::warm();
    idle.parts.oil = 0.0;
    let at_idle = idle.until(&idling(), 600.0, |bench| bench.parts.wear.seized);
    println!("no oil: seized after {loaded:?} s under load, {at_idle:?} s at idle");
    assert!((loaded.unwrap() - wear().oil.dry_s).abs() < 0.5);
    assert!((200.0..=240.0).contains(&at_idle.unwrap()));
    // Below a quarter the lamp is on and it wears three times as fast.
    let fluids = &jeep_def().fittings.as_ref().unwrap().fluids;
    let rate = |low: bool| step::engine_rate(wear(), (fluids.overheat_c, low), (WARM, 2000.0, 0.4));
    assert_eq!(rate(true), 3.0 * rate(false));
    let mut low = complete();
    low.oil = 0.2 * fluids.oil_l;
    assert!(PartsState::of(jeep_def(), &low, WARM).oil_low);
}

/// The engine's condition: its torque, its idle, its oil and its
/// starting at 1.0, 0.5 and 0.2; below 0.1 it does not run.
#[test]
fn a_worn_engine_is_weaker_rougher_and_thirstier() {
    let mut rows = Vec::new();
    for condition in [1.0, 0.5, 0.2] {
        let mut bench = Bench::warm();
        bench.parts.wear.engine = condition;
        let health = bench.health(0.0);
        // The idle's wander over a minute.
        let (mut low, mut high) = (0.0f32, 0.0f32);
        for _ in 0..600 {
            bench.step(&idling());
            low = low.min(bench.parts.wear.wander);
            high = high.max(bench.parts.wear.wander);
        }
        // Litres of oil in 1,000 km at 40 km/h.
        let oil = step::oil_burn(wear(), condition, 2000.0) * 25.0;
        let shown = health::shown(jeep_def(), &bench.parts, &idling(), WARM);
        println!(
            "engine at {condition}: torque {:.2}, idle wanders {low:.0} to {high:+.0} rpm, oil {oil:.2} L in 1000 km, takes {:.2} times as long to fire, smoke {:.2}, roughness {:.2}, oil pressure x{:.2}, panel {:?}",
            health.power,
            health.start,
            shown.smoke,
            shown.roughness,
            health.oil_pressure,
            bench.word("Engine", "Engine").0,
        );
        rows.push((health.power, high - low, oil, health.start, shown.smoke));
    }
    assert_eq!((rows[0].0, rows[0].2, rows[0].3), (1.0, 0.3, 1.0));
    assert!(rows[0].1 < 0.1 && rows[0].4 < 0.001, "{:?}", rows[0]);
    assert!((rows[1].0 - 0.75).abs() < 1e-6 && (rows[2].0 - 0.6).abs() < 1e-6);
    assert!(rows[1].1 > 20.0 && rows[2].1 > rows[1].1);
    assert!((rows[2].2 - 3.0).abs() < 1e-4, "ten times the oil");
    assert!(rows[2].3 > rows[1].3 && rows[1].3 > 1.0);
    assert!(rows[2].4 > rows[1].4 && rows[1].4 > 0.0);
    // Worn out.
    let mut bench = Bench::warm();
    bench.parts.wear.engine = 0.09;
    assert!(!bench.health(0.0).runs);
    assert_eq!(bench.word("Engine", "Engine").0, "Poor");
}

/// Worn plugs: misfires by the minute, slower starting, and below 0.2 a
/// dead cylinder; with none left it does not start.
#[test]
fn worn_plugs_misfire_and_start_badly() {
    let mut counts = Vec::new();
    for condition in [1.0, 0.4, 0.15] {
        let mut row = Vec::new();
        for sample in [idling(), cruising()] {
            let mut bench = Bench::warm();
            set(&mut bench.parts, Role::Plugs, condition);
            // Wear off: the plugs stay as they are for the count.
            let mut def = jeep_def().clone();
            def.wear.as_mut().unwrap().wear_scale = 0.0;
            for _ in 0..600 {
                bench.step_of(&def, &sample);
            }
            let missed: u32 = bench
                .events
                .iter()
                .map(|event| match event {
                    Event::Misfire(turns) => *turns,
                    _ => 0,
                })
                .sum();
            row.push(missed);
        }
        let mut bench = Bench::warm();
        set(&mut bench.parts, Role::Plugs, condition);
        let health = bench.health(0.0);
        println!(
            "plugs at {condition}: {} misfires a minute at idle, {} at 2500 rpm; torque {:.2}; takes {:.2} times as long to fire and does {:.0}% of the times; panel {:?}",
            row[0],
            row[1],
            health.power,
            health.start,
            100.0 * health.start_chance,
            bench.word("Engine", "Spark plugs").0,
        );
        counts.push((row[0], row[1], health));
    }
    assert_eq!((counts[0].0, counts[0].1), (0, 0));
    assert!(counts[1].1 > 20 && counts[1].0 > 0 && counts[1].0 < counts[1].1);
    assert!(counts[2].1 > 2 * counts[1].1);
    assert_eq!((counts[1].2.power, counts[1].2.shake), (1.0, 0.0));
    assert_eq!((counts[2].2.power, counts[2].2.shake), (0.75, 1.0));
    assert_eq!(
        (counts[1].2.start_chance, counts[2].2.start_chance),
        (1.0, 0.4)
    );
    assert!(counts[2].2.start > counts[1].2.start && counts[1].2.start > 1.0);
    let mut bench = Bench::warm();
    set(&mut bench.parts, Role::Plugs, 0.0);
    assert!(!bench.health(0.0).runs);
    assert_eq!(bench.word("Engine", "Spark plugs").0, "Failed");
}

/// The choke: a cold engine without it is lean (slow to fire, weak,
/// missing) for its first minute; left out on a warm engine it idles
/// fast, burns more and fouls the plugs.
#[test]
fn the_choke_helps_a_cold_engine_and_fouls_a_warm_one() {
    let mut bench = Bench::warm();
    bench.temperature = 0.0;
    let (with, without) = (bench.health(1.0), bench.health(0.0));
    println!(
        "cold at 0 C: with the choke it takes {:.1} times as long to fire, torque {:.2}, misses {:.0}%; without, {:.1} times, torque {:.2}, misses {:.0}%",
        with.start,
        with.power,
        100.0 * with.miss,
        without.start,
        without.power,
        100.0 * without.miss,
    );
    assert_eq!(
        (with.start, with.power, with.miss, with.rich),
        (1.0, 1.0, 0.0, 0.0)
    );
    assert_eq!(
        (without.start, without.power, without.miss),
        // 2.1 since handoff VT1c (it was 4.0): cold and without the
        // choke it still fires within 4 s of the key being held.
        (2.1, 0.7, 0.25)
    );
    // Ten minutes on the road with it left out.
    let mut bench = Bench::warm();
    bench.temperature = 0.0;
    let out = Sample {
        choke: 1.0,
        ..cruising()
    };
    bench.run(&out, 600.0);
    let health = bench.health(1.0);
    let plugs = of(&bench.parts, Role::Plugs);
    println!(
        "choke left out for ten minutes: plugs {plugs:.2}, idle +{:.0} rpm, fuel x{:.2}, smoke {:.2}",
        health.idle_shift,
        1.0 + wear().choke.rich_fuel * health.rich,
        health::shown(jeep_def(), &bench.parts, &out, bench.temperature).smoke,
    );
    assert!((0.74..=0.80).contains(&plugs), "{plugs}");
    assert_eq!(health.rich, 1.0);
    assert!((health.idle_shift - 400.0).abs() < 1.0);
    // The same ten minutes with it pushed home cost the plugs next to
    // nothing.
    let mut home = Bench::warm();
    home.run(&cruising(), 600.0);
    assert!(of(&home.parts, Role::Plugs) > 0.998);
}

/// The battery by its condition, warm and at -10 C: how fast it turns
/// the starter, and whether it only clicks.
#[test]
fn a_tired_or_cold_battery_cranks_slowly_then_clicks() {
    let mut rows = Vec::new();
    for condition in [1.0, 0.4, 0.1] {
        for air_c in [8.0, -10.0] {
            let mut parts = complete();
            set(&mut parts, Role::Battery, condition);
            let seen = Seen {
                engine_c: air_c,
                air_c,
                choke: 1.0,
            };
            let health = health::engine(jeep_def(), &parts, &seen);
            println!(
                "battery at {condition}, {air_c} C: starter speed {:.2}, torque {:.2}, {}; holds {:.0}% of its charge",
                health.starter_speed,
                health.starter,
                if health.clicks { "clicks" } else { "turns" },
                100.0 * health.capacity,
            );
            rows.push(health);
        }
    }
    // New: full speed warm, slower in the cold, and it turns.
    assert_eq!(
        (rows[0].starter_speed, rows[0].starter, rows[0].clicks),
        (1.0, 1.0, false)
    );
    assert!(rows[1].starter_speed < 0.85 && !rows[1].clicks);
    // At 0.4: slow warm, slower still in the cold.
    assert!(rows[2].starter_speed < rows[0].starter_speed && !rows[2].clicks);
    assert!(rows[3].starter_speed < rows[2].starter_speed && !rows[3].clicks);
    // At 0.1 it only clicks, warm or cold.
    assert!(rows[4].clicks && rows[5].clicks && rows[4].starter == 0.0);
    assert!((rows[4].capacity - 0.46).abs() < 1e-6);
    // The click is told of once for each press of the starter.
    let mut bench = Bench::warm();
    set(&mut bench.parts, Role::Battery, 0.1);
    let pressed = Sample {
        starter: true,
        ..parked()
    };
    bench.run(&pressed, 2.0);
    bench.run(&parked(), 1.0);
    bench.run(&pressed, 2.0);
    let clicks = bench
        .events
        .iter()
        .filter(|event| **event == Event::StarterClick)
        .count();
    assert_eq!(clicks, 2);
    assert_eq!(bench.word("Engine", "Battery").0, "Poor");
    // Each deep discharge costs it a little.
    let mut bench = Bench::warm();
    for _ in 0..3 {
        bench.parts.charge = 0.1;
        bench.run(&parked(), 1.0);
        bench.parts.charge = 0.9;
        bench.run(&parked(), 1.0);
    }
    let left = of(&bench.parts, Role::Battery);
    assert!(
        (left - (1.0 - 3.0 * wear().battery.deep_cost)).abs() < 1e-5,
        "{left}"
    );
}

/// A radiator at 0.3 loses its water in minutes; topped up, it goes on
/// losing it. Above 0.7 it loses none.
#[test]
fn a_holed_radiator_leaks_until_it_is_empty() {
    let fluids = &jeep_def().fittings.as_ref().unwrap().fluids;
    let mut bench = Bench::warm();
    set(&mut bench.parts, Role::Radiator, 0.3);
    let rate = health::radiator_leak(wear(), 0.3);
    bench.run(&cruising(), 60.0);
    let lost = fluids.coolant_l - bench.parts.coolant;
    assert!((lost - rate * 60.0).abs() < 0.01, "{lost} L in a minute");
    assert!(bench.told(Event::Leak(Leak::Coolant, true)));
    assert_eq!(bench.word("Engine", "Radiator").0, "Leaking");
    // On the road it overheats as the water goes, before the last of it.
    let mut hot = Bench::warm();
    set(&mut hot.parts, Role::Radiator, 0.3);
    let overheats = hot.until(&cruising(), 3600.0, |bench| {
        bench.temperature > fluids.overheat_c
    });
    let left = hot.parts.coolant;
    let empty = bench.until(&cruising(), 3600.0, |bench| bench.parts.coolant == 0.0);
    assert!(bench.told(Event::Leak(Leak::Coolant, false)));
    println!(
        "radiator at 0.3: {:.2} L a minute, overheating on the road after {} with {left:.1} L left, empty after {} (ten minutes lose all 13 L)",
        rate * 60.0,
        minutes(overheats),
        minutes(empty.map(|empty| empty + 60.0)),
    );
    assert!(empty.unwrap() + 60.0 < 600.0);
    assert_eq!(bench.word("Engine", "Radiator").0, "Poor");
    // Topped up, it cools again and goes on leaking.
    bench.parts.coolant = fluids.coolant_l;
    let cooled = bench.until(&cruising(), 600.0, |bench| {
        bench.temperature < fluids.overheat_c
    });
    println!("topped up: under 105 C again after {cooled:?} s");
    bench.run(&cruising(), 60.0);
    assert!(cooled.is_some() && bench.parts.coolant < fluids.coolant_l - 1.0);
    assert!(bench.temperature < fluids.overheat_c);
    assert_eq!(bench.word("Engine", "Radiator").0, "Leaking");
    // The ends of the scale.
    assert_eq!(health::radiator_leak(wear(), 0.7), 0.0);
    assert_eq!(health::radiator_leak(wear(), 0.1), 0.05);
    assert_eq!(health::radiator_leak(wear(), 0.0), 0.05);
}

/// A slow puncture is flat in two to five minutes; the same seed gives
/// the same punctures at the same moments, and another seed others.
#[test]
fn seeded_punctures_repeat() {
    let drive = |seed: u64| {
        let mut bench = Bench::warm();
        bench.parts.wear.reseed(seed);
        // Bald tyres on gravel, to have plenty of them.
        for wheel in 0..4 {
            set(&mut bench.parts, Role::Wheel(wheel), 0.15);
        }
        let gravel = age::sample(&MIXED[0], &MILD, 4);
        let mut log = Vec::new();
        for _ in 0..(3600.0 / DT) as usize {
            let before = bench.events.len();
            bench.step(&gravel);
            for event in &bench.events[before..] {
                log.push(((bench.time * 10.0).round() as u32, *event));
            }
        }
        log
    };
    let (first, again, other) = (drive(469), drive(469), drive(470));
    println!("an hour of gravel on bald tyres: {first:?}");
    assert!(!first.is_empty());
    assert_eq!(first, again);
    assert_ne!(first, other);
    // Each goes flat two to five minutes after it is holed.
    let (least, most) = wear().tyres.slow_s;
    for (at, event) in &first {
        if let Event::Punctured { wheel, slow } = event {
            assert!(slow);
            let flat = first
                .iter()
                .find(|(_, event)| *event == Event::Flat(*wheel))
                .map(|(flat, _)| (flat - at) as f32 / 10.0);
            if let Some(flat) = flat {
                assert!((least..=most + 0.2).contains(&flat), "flat after {flat} s");
            }
        }
    }
    // The chances as they are stated: a new tyre on tarmac, a bald one,
    // and the rougher ground.
    let tyres = &wear().tyres;
    assert_eq!(
        step::puncture_chance(wear(), 1.0, Some(Surface::Tarmac)),
        tyres.puncture_per_km
    );
    assert_eq!(
        step::puncture_chance(wear(), 1.0, Some(Surface::Gravel)),
        2.0 * tyres.puncture_per_km
    );
    assert!(
        step::puncture_chance(wear(), 0.0, Some(Surface::Tarmac)) > 40.0 * tyres.puncture_per_km
    );
}

/// A flat rolled on faster than a walk is cut up by its rim: half of it
/// is gone in 500 m, all of it in a kilometre, and then the corner is on
/// its drum. At a walk it lasts.
#[test]
fn a_flat_driven_on_is_destroyed() {
    let mut bench = Bench::warm();
    let mut events = Vec::new();
    step::puncture(jeep_def(), &mut bench.parts, 2, false, &mut events);
    assert_eq!(
        events,
        [
            Event::Punctured {
                wheel: 2,
                slow: false
            },
            Event::Flat(2)
        ]
    );
    assert_eq!(bench.word("Wheels", "Rear left").0, "Flat");
    let tyre = health::tyres(jeep_def(), &bench.parts)[2];
    assert_eq!((tyre.grip, tyre.rolling, tyre.drop), (0.5, 0.10, 0.06));
    let slow = age::sample(&MIXED[2], &MILD, 4);
    // 20 km/h for 90 s is 500 m.
    bench.run(&slow, 90.0);
    let after_500 = of(&bench.parts, Role::Wheel(2));
    println!(
        "500 m on a flat at 20 km/h: its tyre is at {after_500:.2}, the others at {:.4}",
        of(&bench.parts, Role::Wheel(0))
    );
    assert!((0.48..=0.52).contains(&after_500), "{after_500}");
    assert!(of(&bench.parts, Role::Wheel(0)) > 0.999);
    assert!(PartsState::of(jeep_def(), &bench.parts, WARM).wheels[2]);
    bench.run(&slow, 95.0);
    assert_eq!(of(&bench.parts, Role::Wheel(2)), 0.0);
    let state = PartsState::of(jeep_def(), &bench.parts, WARM);
    assert_eq!(state.wheels, [true, true, false, true], "on its drum");
    assert_eq!(bench.word("Wheels", "Rear left").0, "Flat");
    // At a walk it is not cut up.
    let mut bench = Bench::warm();
    step::puncture(jeep_def(), &mut bench.parts, 2, false, &mut events);
    let walk = Sample {
        speed: 1.2,
        wheels: vec![
            Rolled {
                speed: 1.2,
                surface: Some(Surface::Tarmac),
                ..Default::default()
            };
            4
        ],
        ..idling()
    };
    bench.run(&walk, 420.0);
    assert!(of(&bench.parts, Role::Wheel(2)) > 0.999);
}

/// What a blow damages by where it lands and how hard.
#[test]
fn a_blow_damages_what_is_behind_it() {
    let strike = |zone: Zone, kmh: f32, seed: u64| {
        let mut parts = complete();
        parts.wear.reseed(seed);
        let mut events = Vec::new();
        impact::strike(jeep_def(), &mut parts, zone, kmh, -0.5, &mut events);
        (parts, events)
    };
    // Below 8 km/h nothing, and nothing is told.
    let (parts, events) = strike(Zone::Front, 7.9, 1);
    assert!(events.is_empty() && of(&parts, Role::Radiator) == 1.0);
    // The front: the radiator, then the lamps, then the engine.
    let mut rows = Vec::new();
    for kmh in [10.0, 30.0, 60.0] {
        let (parts, events) = strike(Zone::Front, kmh, 1);
        assert_eq!(events[0], Event::Impact(Zone::Front, kmh));
        rows.push((
            of(&parts, Role::Radiator),
            parts.wear.lamps_broken,
            parts.wear.engine,
        ));
    }
    println!("frontal at 10, 30, 60 km/h: (radiator, lamps broken, engine) {rows:?}");
    assert!((rows[0].0 - 0.97).abs() < 1e-5 && rows[0].1 == [false; 2] && rows[0].2 == 1.0);
    assert!((rows[1].0 - 0.67).abs() < 1e-5 && rows[1].2 == 1.0);
    assert!((rows[2].0 - 0.22).abs() < 1e-5 && rows[2].1 == [true; 2]);
    assert!((rows[2].2 - 0.9).abs() < 1e-5);
    // The sides, the rear and the roof: told of, and nothing mechanical.
    for zone in [Zone::Left, Zone::Right, Zone::Rear, Zone::Top] {
        let (parts, events) = strike(zone, 60.0, 1);
        assert_eq!(events, [Event::Impact(zone, 60.0)]);
        assert_eq!(worn(&parts), worn(&complete_seeded(1)));
    }
    // The underside: a hole about half the time, the sump or a tank.
    let (mut oil, mut fuel, mut none) = (0, 0, 0);
    for seed in 0..200 {
        let (parts, _) = strike(Zone::Under, 20.0, seed);
        match (parts.wear.oil_leak > 0.0, parts.wear.fuel_leak[0]) {
            (true, _) => oil += 1,
            (_, true) => fuel += 1,
            _ => none += 1,
        }
    }
    println!("200 groundings: {oil} holed sumps, {fuel} holed tanks, {none} nothing");
    assert!((35..=65).contains(&oil) && (35..=65).contains(&fuel));
    // Where a blow lands: by the way it pushes, and below the axles'
    // line it is the underside's.
    let high = Vec3::new(0.0, 0.8, -1.8);
    assert_eq!(Zone::of(Vec3::Z, high, 0.4), Zone::Front);
    assert_eq!(Zone::of(Vec3::NEG_Z, high, 0.4), Zone::Rear);
    assert_eq!(Zone::of(Vec3::X, high, 0.4), Zone::Left);
    assert_eq!(Zone::of(Vec3::NEG_X, high, 0.4), Zone::Right);
    assert_eq!(Zone::of(Vec3::NEG_Y, high, 0.4), Zone::Top);
    assert_eq!(Zone::of(Vec3::Y, high, 0.4), Zone::Under);
    assert_eq!(
        Zone::of(Vec3::Z, Vec3::new(0.0, 0.3, -1.2), 0.4),
        Zone::Under
    );
}

fn complete_seeded(seed: u64) -> Parts {
    let mut parts = complete();
    parts.wear.reseed(seed);
    parts
}

/// Leaks lose what their rates say and no more: the sump until it is
/// mended or empty, a tank down to a fifth, the coolant by boiling.
#[test]
fn fluid_is_conserved_through_leaks() {
    let def = jeep_def();
    let tank = def.chassis.as_ref().unwrap().powertrain.fuel.tank_l;
    let rates = &wear().impacts;
    let mut bench = Bench::warm();
    bench.parts.wear.oil_leak = rates.oil_leak_lps;
    bench.parts.wear.fuel_leak[1] = true;
    let (oil, fuel) = (bench.parts.oil, bench.parts.fuel);
    bench.run(&parked(), 100.0);
    assert!((oil - bench.parts.oil - 100.0 * rates.oil_leak_lps).abs() < 1e-3);
    assert!((fuel[1] - bench.parts.fuel[1] - 100.0 * rates.fuel_leak_lps).abs() < 1e-2);
    assert_eq!(bench.parts.fuel[0], fuel[0], "the other tank is whole");
    assert!(bench.told(Event::Leak(Leak::Oil, true)) && bench.told(Event::Leak(Leak::Fuel, true)));
    assert_eq!(bench.word("Fluids", "Oil").1, Standing::Worn);
    assert!(bench.word("Fluids", "Right tank").0.ends_with("leaking"));
    // The tank empties to a fifth and holds there.
    let stopped = bench.until(&parked(), 7200.0, |bench| !bench.parts.wear.fuel_leak[1]);
    bench.run(&parked(), 600.0);
    println!(
        "a holed tank is down to a fifth after {}; the sump is empty after {}",
        minutes(stopped.map(|stopped| stopped + 100.0)),
        minutes(Some(
            def.fittings.as_ref().unwrap().fluids.oil_l / rates.oil_leak_lps
        )),
    );
    assert!((bench.parts.fuel[1] - rates.fuel_leak_to * tank).abs() < 1e-3);
    assert!(bench.told(Event::Leak(Leak::Fuel, false)));
    // The sump runs dry and stays at nothing.
    bench.run(&parked(), 3600.0);
    assert_eq!(bench.parts.oil, 0.0);
    assert!(bench.told(Event::Leak(Leak::Oil, false)));
    // Boiling: a tenth of a litre a second above 115 C.
    let mut bench = Bench::warm();
    bench.temperature = 120.0;
    let before = bench.parts.coolant;
    bench.step(&idling());
    assert!((before - bench.parts.coolant - wear().heat.boil_lps * DT).abs() < 1e-5);
    // A tank that is already below the hole loses nothing.
    let mut bench = Bench::warm();
    bench.parts.fuel[0] = 3.0;
    bench.parts.wear.fuel_leak[0] = true;
    bench.run(&parked(), 10.0);
    assert_eq!(bench.parts.fuel[0], 3.0);
}

/// With `wear_scale` at nothing, nothing wears: two hours of bald tyres,
/// a rich mixture and hard driving leave every condition and the oil as
/// they were.
#[test]
fn a_wear_scale_of_nothing_stops_all_wear() {
    let mut def = jeep_def().clone();
    def.wear.as_mut().unwrap().wear_scale = 0.0;
    let mut bench = Bench::warm();
    bench.parts.wear.engine = 0.5;
    for wheel in 0..4 {
        set(&mut bench.parts, Role::Wheel(wheel), 0.15);
    }
    set(&mut bench.parts, Role::Plugs, 0.6);
    bench.parts.charge = 0.1;
    let before = bench.parts.clone();
    let hard = Sample {
        choke: 1.0,
        rpm: 4200.0,
        load: 1.0,
        ..age::sample(&MIXED[0], &MILD, 4)
    };
    for _ in 0..(7200.0 / DT) as usize {
        bench.step_of(&def, &hard);
    }
    let conditions = |parts: &Parts| -> Vec<f32> {
        parts
            .slots
            .iter()
            .flatten()
            .map(|fit| fit.condition)
            .collect()
    };
    assert_eq!(conditions(&bench.parts), conditions(&before));
    assert_eq!(bench.parts.wear.engine, before.wear.engine);
    assert_eq!(bench.parts.oil, before.oil);
    assert!(
        !bench
            .events
            .iter()
            .any(|event| matches!(event, Event::Punctured { .. } | Event::Seized)),
        "{:?}",
        bench.events
    );
    // And at twice the scale it wears twice as fast.
    let lost = |scale: f32| {
        let mut def = jeep_def().clone();
        def.wear.as_mut().unwrap().wear_scale = scale;
        let mut bench = Bench::warm();
        for _ in 0..(3600.0 / DT) as usize {
            bench.step_of(&def, &cruising());
        }
        (
            1.0 - bench.parts.wear.engine,
            1.0 - of(&bench.parts, Role::Plugs),
            1.0 - of(&bench.parts, Role::Wheel(0)),
        )
    };
    let (once, twice) = (lost(1.0), lost(2.0));
    for (once, twice) in [(once.0, twice.0), (once.1, twice.1), (once.2, twice.2)] {
        assert!(
            once > 0.0 && (twice / once - 2.0).abs() < 0.1,
            "{once} {twice}"
        );
    }
}

/// The last five litres of a tank on a slope: the pick-up draws air nine
/// seconds in ten. On the level, or with more in the tank, never.
#[test]
fn the_reserve_surges_on_a_slope() {
    let starved = |litres: f32, slope: f32| {
        let mut bench = Bench::warm();
        bench.parts.fuel[0] = litres;
        let sample = Sample {
            slope,
            ..cruising()
        };
        let mut starved = 0;
        for _ in 0..1000 {
            bench.step(&sample);
            starved += usize::from(bench.run.starved);
        }
        starved as f32 / 1000.0
    };
    assert_eq!(starved(4.0, 0.0), 0.0);
    assert_eq!(starved(4.0, 7.0), 0.0);
    assert_eq!(starved(6.0, 12.0), 0.0);
    let share = starved(4.0, 12.0);
    assert!((share - 0.9).abs() < 0.01, "{share}");
}

/// What the wear shows for sound and smoke, and the lamps and gauges
/// that warn of each failure.
#[test]
fn each_failure_moves_its_gauge_or_lamp() {
    let def = jeep_def();
    let fluids = &def.fittings.as_ref().unwrap().fluids;
    // Sound and warm: nothing shows.
    let bench = Bench::warm();
    let shown = health::shown(def, &bench.parts, &idling(), WARM);
    assert_eq!(shown, WearState::default());
    let state = PartsState::of(def, &bench.parts, WARM);
    assert!(!state.overheating && !state.oil_low && state.lamps == [true; 2]);
    // Everything the engine reads of its health is exactly as it was
    // before there was wear.
    let sound = state.engine;
    assert!(sound.runs && sound.starts && !sound.clicks);
    assert_eq!(
        (sound.power, sound.miss, sound.start, sound.start_chance),
        (1.0, 0.0, 1.0, 1.0)
    );
    assert_eq!((sound.idle_shift, sound.shake, sound.rich), (0.0, 0.0, 0.0));
    assert_eq!((sound.starter, sound.starter_speed), (1.0, 1.0));
    assert_eq!((sound.capacity, sound.oil_pressure), (1.0, 1.0));
    assert!(
        state
            .tyres
            .iter()
            .all(|tyre| *tyre == health::Tyre::default())
    );
    // Overheating: the temperature lamp, steam, and the panel's word.
    let mut hot = Bench::warm();
    hot.temperature = fluids.overheat_c + 5.0;
    let state = PartsState::of(def, &hot.parts, hot.temperature);
    let shown = health::shown(def, &hot.parts, &idling(), hot.temperature);
    assert!(state.overheating && shown.overheating && shown.steam > 0.2);
    assert_eq!(
        hot.word("Engine", "Engine"),
        ("Overheating".to_owned(), Standing::Failed)
    );
    // Hot oil is thin and a worn engine's pressure is low: the gauge.
    assert!(state.engine.oil_pressure < 0.85);
    let mut worn_out = Bench::warm();
    worn_out.parts.wear.engine = 0.2;
    assert_eq!(worn_out.health(0.0).oil_pressure, 0.6);
    // A leak shows on the panel and in the state.
    let mut leaking = Bench::warm();
    set(&mut leaking.parts, Role::Radiator, 0.3);
    leaking.parts.wear.oil_leak = 0.003;
    let shown = health::shown(def, &leaking.parts, &idling(), WARM);
    assert!(shown.coolant_leak && shown.oil_leak && !shown.fuel_leak);
    // A broken headlamp is dark.
    let mut dark = Bench::warm();
    dark.parts.wear.lamps_broken[1] = true;
    assert_eq!(PartsState::of(def, &dark.parts, WARM).lamps, [true, false]);
    // The starter's speed is published while it turns.
    let mut tired = Bench::warm();
    set(&mut tired.parts, Role::Battery, 0.4);
    let pressed = Sample {
        starter: true,
        ..parked()
    };
    let shown = health::shown(def, &tired.parts, &pressed, WARM);
    assert!(shown.starter_speed > 0.6 && shown.starter_speed < 0.9);
    assert_eq!(
        health::shown(def, &tired.parts, &parked(), WARM).starter_speed,
        0.0
    );
    // The words at their edges, for the panel and for an item.
    let words = &wear().words;
    for (condition, word) in [
        (1.0, "Good"),
        (0.7, "Good"),
        (0.69, "Worn"),
        (0.4, "Worn"),
        (0.39, "Poor"),
        (0.01, "Poor"),
        (0.0, "Failed"),
    ] {
        assert_eq!(health::word(words, condition), word, "{condition}");
        assert_eq!(health::item_word(100.0 * condition), word, "{condition}");
    }
    let _ = Gear::Neutral;
}
