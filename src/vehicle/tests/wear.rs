/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoff V7 (wear and failure) that need the jeep on its
//! wheels: what it hits, what its tyres meet and how it drives on worn
//! and flat ones. Each prints what it measured
//! (`cargo test vehicle::tests::wear -- --nocapture`); the numbers in
//! `docs/decisions/0045-wear-failure.md` are these. The checks that need
//! only the numbers are in `vehicle::wear::tests`.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    physics::{FIXED_HZ, GameLayer},
    vehicle::{
        AutoClutch, Drivetrain, EngineState, Parts, PartsState, RunningGear, VehicleControls,
        debug::{checks::Check, course},
        definition::{parts::Role, powertrain::Gear},
        tests::jeep_def,
        wear::{ImpactTaken, StarterClick, SteamStarted, TyrePunctured, WearState, Zone, share},
    },
    weather::WeatherState,
    world::terrain::{Surface, SurfaceTag},
};

use super::course::{course_app, jeep, run_prepared, value};

const KMH: f32 = 1.0 / 3.6;

/// A jeep on the test course, its engine running and warm, driven by
/// what the test sets of its controls.
pub(super) struct Drive {
    pub(super) app: App,
    pub(super) jeep: Entity,
}

impl Drive {
    /// Put at `at` in the course's frame and let down onto its springs.
    pub(super) fn at(at: Transform) -> Self {
        let mut app = course_app(FIXED_HZ);
        let jeep = jeep(&mut app, at);
        app.update();
        let def = jeep_def();
        let chassis = def.chassis.as_ref().unwrap();
        app.world_mut().entity_mut(jeep).insert((
            Drivetrain::running(chassis, def.wheels.nodes.len()),
            AutoClutch(true),
            VehicleControls {
                ignition: true,
                ..default()
            },
        ));
        let mut drive = Self { app, jeep };
        drive.run(1.0, |_| {});
        drive
    }

    /// A block of the course's own kind, for the jeep to meet.
    pub(super) fn block(&mut self, size: Vec3, at: Vec3) {
        self.app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(size.x, size.y, size.z),
            GameLayer::terrain(),
            SurfaceTag(Surface::Tarmac),
            Transform::from_translation(at),
        ));
    }

    pub(super) fn step(&mut self, set: impl FnOnce(&mut VehicleControls)) {
        set(&mut self
            .app
            .world_mut()
            .get_mut::<VehicleControls>(self.jeep)
            .unwrap());
        self.app.update();
    }

    pub(super) fn run(&mut self, seconds: f32, mut set: impl FnMut(&mut VehicleControls)) {
        for _ in 0..(seconds * FIXED_HZ as f32) as usize {
            self.step(&mut set);
        }
    }

    /// Sends it forward at `kmh`, out of gear, its wheels turning with
    /// the road.
    pub(super) fn launch(&mut self, kmh: f32) {
        let world = self.app.world_mut();
        let forward = *world.get::<Transform>(self.jeep).unwrap().forward();
        world.get_mut::<LinearVelocity>(self.jeep).unwrap().0 = forward * kmh * KMH;
        let radius = jeep_def().wheels.radius;
        for wheel in &mut world.get_mut::<RunningGear>(self.jeep).unwrap().wheels {
            wheel.spin = kmh * KMH / radius;
        }
    }

    pub(super) fn parts(&mut self) -> Mut<'_, Parts> {
        self.app.world_mut().get_mut::<Parts>(self.jeep).unwrap()
    }

    pub(super) fn place(&self) -> Transform {
        *self.app.world().get::<Transform>(self.jeep).unwrap()
    }

    /// The condition of the part of this role, 0 to 1.
    pub(super) fn condition(&mut self, role: Role) -> f32 {
        let slot = jeep_def().fittings.as_ref().unwrap().role(role).unwrap();
        share(self.parts().slots[slot].as_ref().unwrap().condition)
    }

    /// The messages of this kind sent since they were last taken.
    pub(super) fn told<M: Message>(&mut self) -> Vec<M> {
        self.app
            .world_mut()
            .resource_mut::<Messages<M>>()
            .drain()
            .collect()
    }

    pub(super) fn shown(&self) -> WearState {
        *self.app.world().get::<WearState>(self.jeep).unwrap()
    }

    pub(super) fn engine(&self) -> EngineState {
        *self.app.world().get::<EngineState>(self.jeep).unwrap()
    }

    pub(super) fn state(&self) -> PartsState {
        self.app
            .world()
            .get::<PartsState>(self.jeep)
            .unwrap()
            .clone()
    }
}

/// Where the checks that need room stand: the brake test's lane.
pub(super) fn lane() -> Transform {
    Transform::from_xyz(24.0, 0.0, 40.0)
}

/// A wall across the lane, met square on at `kmh`: the blows it took.
pub(super) fn frontal(kmh: f32) -> (Drive, Vec<ImpactTaken>) {
    let mut drive = Drive::at(lane());
    drive.block(Vec3::new(8.0, 3.0, 1.0), Vec3::new(24.0, 1.5, 31.0));
    drive.launch(kmh);
    let mut blows = Vec::new();
    for _ in 0..(3.0 * FIXED_HZ as f32) as usize {
        drive.step(|controls| controls.gear = Gear::Neutral);
        blows.extend(drive.told::<ImpactTaken>());
    }
    (drive, blows)
}

/// Into a wall at 10, 30 and 60 km/h: the radiator first, then the
/// headlamps, and above 50 km/h the engine.
#[test]
fn a_wall_damages_the_radiator_the_lamps_and_the_engine() {
    let mut rows = Vec::new();
    for kmh in [10.0, 30.0, 60.0] {
        let (mut drive, blows) = frontal(kmh);
        let radiator = drive.condition(Role::Radiator);
        let wear = drive.parts().wear.clone();
        let lamps = wear.lamps_broken.iter().filter(|broken| **broken).count();
        let leaks = usize::from(drive.shown().coolant_leak);
        let front: Vec<f32> = blows
            .iter()
            .filter(|blow| blow.zone == Zone::Front)
            .map(|blow| blow.strength)
            .collect();
        println!(
            "into a wall at {kmh} km/h: struck at {front:.1?} km/h; radiator {radiator:.2}, engine {:.2}, lamps broken {:?}, coolant leaking {}, lamps lit {:?}",
            wear.engine,
            wear.lamps_broken,
            leaks > 0,
            drive.state().lamps,
        );
        assert!(!front.is_empty(), "{kmh} km/h: {blows:?}");
        rows.push((radiator, wear.engine, lamps, leaks));
    }
    // 10 km/h: next to nothing. 30: the radiator starts to leak. 60: it
    // pours, both lamps are gone and the engine has taken a knock.
    assert!(rows[0].0 > 0.95 && rows[0].1 == 1.0 && rows[0].2 == 0 && rows[0].3 == 0);
    assert!((0.6..0.7).contains(&rows[1].0) && rows[1].1 == 1.0 && rows[1].3 == 1);
    // It strikes at 59.4 km/h, just under `lamp_sure`: the near lamp is
    // all but sure and the far one a 59 % chance on the vehicle's own
    // dice, which fall otherwise since the wheels at the wall carry
    // (handoff VT1c). One at least.
    assert!(rows[2].0 < 0.3 && rows[2].1 < 0.95 && rows[2].2 >= 1 && rows[2].3 == 1);
}

/// A 15 cm kerb met at 30 km/h knocks the wheels: each loses some of its
/// tyre and may burst. Climbed at 5 km/h it does nothing.
#[test]
fn a_kerb_at_30_knocks_the_wheels() {
    let before_kerb = Transform::from_xyz(course::KERB_LINE, 0.0, course::KERB_AT + 10.0);
    let mut rows = Vec::new();
    for kmh in [5.0, 30.0] {
        let mut drive = Drive::at(before_kerb);
        drive.launch(kmh);
        let (mut knocks, mut burst) = (Vec::new(), Vec::new());
        for _ in 0..(12.0 * FIXED_HZ as f32) as usize {
            // At a crawl it needs its engine to climb.
            drive.step(|controls| {
                controls.gear = if kmh < 10.0 {
                    Gear::First
                } else {
                    Gear::Neutral
                };
                controls.throttle = if kmh < 10.0 { 0.3 } else { 0.0 };
            });
            knocks.extend(
                drive
                    .told::<ImpactTaken>()
                    .into_iter()
                    .filter(|blow| matches!(blow.zone, Zone::Wheel(_))),
            );
            burst.extend(drive.told::<TyrePunctured>());
            if drive.place().translation.z < course::KERB_AT - 4.0 {
                break;
            }
        }
        let tyres: Vec<f32> = (0..4)
            .map(|wheel| drive.condition(Role::Wheel(wheel)))
            .collect();
        println!(
            "kerb at {kmh} km/h: knocks {:?}, burst {:?}, tyres {tyres:.2?}",
            knocks
                .iter()
                .map(|blow| (blow.zone, blow.strength.round()))
                .collect::<Vec<_>>(),
            burst.iter().map(|tyre| tyre.wheel).collect::<Vec<_>>(),
        );
        assert!(
            drive.place().translation.z < course::KERB_AT - 1.0,
            "it got up"
        );
        rows.push((knocks.len(), burst.len(), tyres));
    }
    assert_eq!((rows[0].0, rows[0].1), (0, 0), "a kerb climbed at a walk");
    assert!(rows[0].2.iter().all(|tyre| *tyre > 0.999));
    assert!(rows[1].0 >= 2, "both axles are knocked");
    assert!(rows[1].2.iter().filter(|tyre| **tyre < 0.95).count() >= 2);
    assert!(rows[1].2.iter().all(|tyre| *tyre > 0.5));
}

/// Come down on a rock that stands higher than its belly: a blow to
/// the underside, which may hole the sump or a tank, and nothing else.
#[test]
fn grounding_strikes_the_underside() {
    let mut drive = Drive::at(lane());
    // Lifted off its wheels, a rock put under its middle, and let go.
    let at = drive.place().translation;
    for _ in 0..2 {
        let mut jeep = drive.app.world_mut().entity_mut(drive.jeep);
        jeep.get_mut::<Transform>().unwrap().translation.y = at.y + 0.9;
        jeep.get_mut::<Position>().unwrap().0.y = at.y + 0.9;
        drive.step(|_| {});
    }
    drive.block(Vec3::new(0.5, 0.7, 0.5), Vec3::new(at.x, 0.35, at.z));
    let mut blows = Vec::new();
    for _ in 0..(3.0 * FIXED_HZ as f32) as usize {
        drive.step(|controls| controls.gear = Gear::Neutral);
        blows.extend(drive.told::<ImpactTaken>());
    }
    let wear = drive.parts().wear.clone();
    println!(
        "grounding: {:?}; oil leak {} L/s, tanks holed {:?}, radiator {:.2}",
        blows
            .iter()
            .map(|blow| (blow.zone, blow.strength.round()))
            .collect::<Vec<_>>(),
        wear.oil_leak,
        wear.fuel_leak,
        drive.condition(Role::Radiator),
    );
    assert!(
        blows.iter().any(|blow| blow.zone == Zone::Under),
        "{blows:?}"
    );
    assert!(
        !blows.iter().any(|blow| blow.zone == Zone::Front),
        "{blows:?}"
    );
    assert_eq!(drive.condition(Role::Radiator), 1.0);
}

/// Turns a stopped engine on the starter until it fires: the seconds it
/// took, if it did within fifteen, and the fastest the starter turned
/// it before.
pub(super) fn crank(
    prepare: impl FnOnce(&mut Parts),
    (engine_c, air_c, choke): (f32, f32, f32),
) -> (Option<f32>, f32, usize) {
    let mut drive = Drive::at(lane());
    let def = jeep_def();
    let chassis = def.chassis.as_ref().unwrap();
    let mut stopped = Drivetrain::new(chassis, def.wheels.nodes.len());
    stopped.temperature = engine_c;
    drive.app.insert_resource(WeatherState {
        temperature: air_c,
        ..Default::default()
    });
    drive.app.world_mut().entity_mut(drive.jeep).insert(stopped);
    prepare(&mut drive.parts());
    drive.run(0.5, |controls| controls.choke = choke);
    let _ = drive.told::<StarterClick>();
    let (mut fastest, mut clicks) = (0.0f32, 0);
    for step in 0..(15.0 * FIXED_HZ as f32) as usize {
        drive.step(|controls| {
            controls.starter = true;
            controls.choke = choke;
        });
        clicks += drive.told::<StarterClick>().len();
        let engine = drive.engine();
        if engine.running {
            return (Some(step as f32 / FIXED_HZ as f32), fastest, clicks);
        }
        fastest = fastest.max(engine.rpm);
    }
    (None, fastest, clicks)
}

pub(super) fn started(found: (Option<f32>, f32, usize)) -> String {
    match found {
        (Some(after), rpm, _) => format!("fires after {after:.1} s, cranked at {rpm:.0} rpm"),
        (None, rpm, 0) => format!("does not fire in 15 s, cranked at {rpm:.0} rpm"),
        (None, _, clicks) => format!("clicks ({clicks}) and does not turn"),
    }
}

/// A cold start at 0 C with the choke and without, and the plugs and the
/// engine as they wear: how long the starter has to turn it.
#[test]
fn starting_takes_longer_cold_without_the_choke_and_worn() {
    let with = crank(|_| {}, (0.0, 0.0, 1.0));
    let without = crank(|_| {}, (0.0, 0.0, 0.0));
    println!("cold start at 0 C with the choke: {}", started(with));
    println!("cold start at 0 C without it: {}", started(without));
    let (with, without) = (with.0.unwrap(), without.0.unwrap());
    assert!(with < 3.0, "{with} s");
    // Nearly twice as long, and under 4 s (handoff VT1c; it was over
    // 2.5 times).
    assert!(without > 1.8 * with && without < 4.0, "{without} s");
    // Warm, by the plugs and by the engine.
    let warm = (85.0, 8.0, 0.0);
    let sound = crank(|_| {}, warm);
    println!("warm, everything new: {}", started(sound));
    assert!(sound.0.unwrap() < 1.5);
    let plugs = |condition: f32| {
        move |parts: &mut Parts| {
            let slot = jeep_def()
                .fittings
                .as_ref()
                .unwrap()
                .role(Role::Plugs)
                .unwrap();
            parts.slots[slot].as_mut().unwrap().condition = 100.0 * condition;
        }
    };
    let (fair, poor) = (crank(plugs(0.4), warm), crank(plugs(0.15), warm));
    println!("warm, plugs at 0.4: {}", started(fair));
    println!("warm, plugs at 0.15: {}", started(poor));
    assert!(fair.0.unwrap() > sound.0.unwrap());
    assert!(poor.0.is_none_or(|poor| poor > fair.0.unwrap()));
    assert!(crank(plugs(0.0), warm).0.is_none(), "dead plugs");
    for condition in [0.5, 0.2] {
        let worn = crank(move |parts| parts.wear.engine = condition, warm);
        println!("warm, engine at {condition}: {}", started(worn));
        assert!(worn.0.unwrap() > sound.0.unwrap());
    }
    assert!(
        crank(|parts| parts.wear.engine = 0.05, warm).0.is_none(),
        "worn out"
    );
    assert!(
        crank(|parts| parts.wear.seized = true, warm).1 == 0.0,
        "seized"
    );
}

/// The battery at 1.0, 0.4 and 0.1, on a mild day and at -10 C: how
/// fast it turns the engine, and whether it starts or clicks.
#[test]
fn a_tired_battery_cranks_slowly_and_a_dead_one_clicks() {
    let battery = |condition: f32| {
        move |parts: &mut Parts| {
            let slot = jeep_def()
                .fittings
                .as_ref()
                .unwrap()
                .role(Role::Battery)
                .unwrap();
            parts.slots[slot].as_mut().unwrap().condition = 100.0 * condition;
        }
    };
    let mut rows = Vec::new();
    for condition in [1.0, 0.4, 0.1] {
        for air_c in [8.0, -10.0] {
            let found = crank(battery(condition), (air_c, air_c, 1.0));
            println!("battery at {condition}, {air_c} C: {}", started(found));
            rows.push(found);
        }
    }
    // New: it starts warm and cold, turning slower in the cold.
    assert!(rows[0].0.is_some() && rows[1].0.is_some());
    assert!(rows[1].1 < rows[0].1 - 30.0);
    // At 0.4: slower again; in the cold too slow to fire.
    assert!(rows[2].1 < rows[0].1 - 30.0 && rows[3].1 < rows[2].1);
    assert!(rows[3].0.is_none() && rows[3].1 > 100.0 && rows[3].2 == 0);
    // At 0.1 the solenoid clicks and nothing turns.
    for dead in &rows[4..] {
        assert_eq!((dead.0, dead.1, dead.2), (None, 0.0, 1));
    }
}

/// 0 to 60 km/h and the idle with the engine at 1.0, 0.5 and 0.2.
#[test]
fn a_worn_engine_is_slower_to_60() {
    let mut times = Vec::new();
    for condition in [1.0, 0.5, 0.2] {
        let worn = move |parts: &mut Parts| parts.wear.engine = condition;
        let accel = run_prepared(Check::Accel, FIXED_HZ, None, &[], &worn);
        let idle = run_prepared(Check::Idle, FIXED_HZ, None, &[], &worn);
        println!(
            "engine at {condition}: 0 to 60 km/h in {:.1} s; idles {:.0} to {:.0} rpm, mean {:.0}",
            value(&accel, "to_60_kmh_s"),
            value(&idle, "idle_low_rpm"),
            value(&idle, "idle_high_rpm"),
            value(&idle, "idle_rpm"),
        );
        times.push((
            value(&accel, "to_60_kmh_s"),
            value(&idle, "idle_high_rpm") - value(&idle, "idle_low_rpm"),
            value(&idle, "stalls"),
        ));
    }
    assert!(times[0].0 > 0.0 && times[1].0 > 1.2 * times[0].0);
    assert!(times[2].0 > 1.2 * times[1].0);
    assert!(times[0].1 < 30.0 && times[1].1 > 40.0 && times[2].1 > times[1].1);
    assert!(
        times.iter().all(|row| row.2 == 0.0),
        "it idles rough, it does not stall"
    );
}

/// The gauges and lamps on the running jeep: no oil is no pressure and
/// the lamp; a boiling engine is the temperature lamp, steam, less
/// power, and water lost; at 125 C it stops and will not start.
#[test]
fn the_gauges_and_lamps_follow_the_failures() {
    let mut drive = Drive::at(lane());
    drive.run(2.0, |_| {});
    let sound = drive.engine();
    assert!(sound.running && sound.oil_pressure > 1.0);
    assert!(!drive.state().oil_low && !drive.state().overheating);
    // No oil.
    drive.parts().oil = 0.0;
    drive.run(1.0, |_| {});
    assert_eq!(drive.engine().oil_pressure, 0.0);
    assert!(drive.state().oil_low);
    drive.parts().oil = 5.8;
    // Boiling.
    let coolant = drive.parts().coolant;
    drive
        .app
        .world_mut()
        .get_mut::<Drivetrain>(drive.jeep)
        .unwrap()
        .temperature = 118.0;
    let mut steam = 0;
    for _ in 0..FIXED_HZ as usize {
        drive.step(|_| {});
        steam += drive.told::<SteamStarted>().len();
    }
    assert_eq!(steam, 1, "steam is told of once");
    let shown = *drive.app.world().get::<WearState>(drive.jeep).unwrap();
    assert!(drive.engine().temperature > 115.0 && drive.state().overheating);
    assert!(shown.overheating && shown.steam > 0.5);
    assert!((drive.state().engine.power - 0.6).abs() < 0.01);
    let lost = coolant - drive.parts().coolant;
    assert!(
        (0.08..=0.12).contains(&lost),
        "{lost} L boiled off in a second"
    );
    // 125 C: it stops by itself and the starter does not bring it back.
    drive
        .app
        .world_mut()
        .get_mut::<Drivetrain>(drive.jeep)
        .unwrap()
        .temperature = 126.0;
    drive.run(3.0, |_| {});
    assert!(!drive.engine().running, "it stops");
    drive.run(5.0, |controls| controls.starter = true);
    assert!(
        !drive.engine().running && drive.engine().cranking,
        "too hot to start"
    );
}
