/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Driving by the keys, headless on the test course with the real
//! UAZ-469 data: the automatic gearbox, the foot on the brake key and
//! both pedals at once. The keys go through the same system as in play
//! (`controls::drive`). Each prints what it measured
//! (`cargo test vehicle::tests::auto -- --nocapture`).

use avian3d::prelude::*;
use bevy::prelude::*;

use super::course::{course_app, jeep};
use crate::{
    core::Settings,
    input::Actions,
    physics::FIXED_HZ,
    vehicle::{
        Cab, Definitions, Drivetrain, EngineState, RunningGear, VehicleControls,
        controls::{self, AtTheWheel},
        debug::course,
        definition::powertrain::Gear,
    },
};

/// The keys held for a while.
#[derive(Clone, Copy, Default)]
struct Keys {
    throttle: bool,
    brake: bool,
    /// 1 left, -1 right.
    steer: f32,
}

const GO: Keys = Keys {
    throttle: true,
    brake: false,
    steer: 0.0,
};
const STOP: Keys = Keys {
    throttle: false,
    brake: true,
    steer: 0.0,
};
const BOTH: Keys = Keys {
    throttle: true,
    brake: true,
    steer: 0.0,
};

struct Rig {
    app: App,
    jeep: Entity,
    time: f32,
    /// Every gear the box has been in, with when it went in.
    gears: Vec<(f32, Gear)>,
}

impl Rig {
    /// A jeep at the start of the strip, its engine running, in neutral,
    /// with the automatic gearbox as the setting has it.
    fn new(automatic: bool) -> Self {
        let mut app = course_app(FIXED_HZ);
        controls::build_keys(&mut app);
        let mut settings = Settings::default();
        settings.controls.automatic_gearbox = automatic;
        settings.controls.automatic_clutch_always = true;
        app.insert_resource(settings)
            .insert_resource(Actions::default());
        let jeep = jeep(&mut app, Transform::from_xyz(course::STRIP_LINE, 0.0, 50.0));
        app.update();
        let world = app.world_mut();
        let def = {
            let defs = world.resource::<Definitions>();
            defs.get(defs.find("uaz469").unwrap()).clone()
        };
        let chassis = def.chassis.as_ref().unwrap();
        world.entity_mut(jeep).insert((
            Drivetrain::running(chassis, def.wheels.nodes.len()),
            Cab::default(),
            VehicleControls {
                ignition: true,
                ..default()
            },
        ));
        world.resource_mut::<AtTheWheel>().debug = Some(jeep);
        Self {
            app,
            jeep,
            time: 0.0,
            gears: Vec::new(),
        }
    }

    fn state(&self) -> EngineState {
        self.app
            .world()
            .get::<EngineState>(self.jeep)
            .unwrap()
            .clone()
    }

    fn kmh(&self) -> f32 {
        self.app
            .world()
            .get::<RunningGear>(self.jeep)
            .unwrap()
            .speed
            * 3.6
    }

    fn yaw_rate(&self) -> f32 {
        self.app
            .world()
            .get::<AngularVelocity>(self.jeep)
            .unwrap()
            .y
    }

    fn controls(&self) -> VehicleControls {
        *self.app.world().get::<VehicleControls>(self.jeep).unwrap()
    }

    fn at(&self) -> Vec3 {
        self.app
            .world()
            .get::<Transform>(self.jeep)
            .unwrap()
            .translation
    }

    fn step(&mut self, keys: Keys) {
        self.time += 1.0 / FIXED_HZ as f32;
        let mut actions = self.app.world_mut().resource_mut::<Actions>();
        actions.vehicle.throttle = keys.throttle;
        actions.vehicle.brake = keys.brake;
        actions.vehicle.steer = keys.steer;
        self.app.update();
        let gear = self.state().gear;
        if gear != Gear::Neutral && self.gears.last().map(|(_, last)| *last) != Some(gear) {
            println!(
                "{:6.2} s  {} went in at {:.1} km/h, {:.0} rpm",
                self.time,
                gear.name(),
                self.kmh(),
                self.state().rpm
            );
            self.gears.push((self.time, gear));
        }
    }

    /// Holds the keys for that long.
    fn hold(&mut self, keys: Keys, seconds: f32) {
        for _ in 0..(seconds * FIXED_HZ as f32) as usize {
            self.step(keys);
        }
    }

    /// Holds the keys until the jeep is at that speed, a minute at most.
    fn hold_until(&mut self, keys: Keys, mut done: impl FnMut(&Self) -> bool) {
        for _ in 0..(60.0 * FIXED_HZ as f32) as usize {
            if done(self) {
                return;
            }
            self.step(keys);
        }
        panic!("still at {:.1} km/h after a minute", self.kmh());
    }

    fn changes(&self) -> Vec<Gear> {
        self.gears.iter().map(|(_, gear)| *gear).collect()
    }
}

/// From a standstill in neutral the throttle alone takes the jeep up
/// through all four gears, one at a time and never back, with the engine
/// held to near its power before each change.
#[test]
fn the_automatic_gearbox_goes_up_through_the_gears() {
    let mut rig = Rig::new(true);
    let mut most_rpm: f32 = 0.0;
    rig.hold_until(GO, |rig| {
        most_rpm = most_rpm.max(rig.state().rpm);
        rig.kmh() >= 80.0
    });
    println!("80 km/h after {:.1} s, most {most_rpm:.0} rpm", rig.time);
    assert_eq!(
        rig.changes(),
        [Gear::First, Gear::Second, Gear::Third, Gear::Fourth]
    );
    assert!(rig.state().running);
    assert!(most_rpm < 4300.0, "{most_rpm} rpm");
    // Third is held past 60 km/h with the foot down.
    let fourth_at = rig.gears[3].0;
    assert!(rig.time < 40.0, "80 km/h took {} s", rig.time);
    assert!(fourth_at > 8.0, "fourth as early as {fourth_at} s");
}

/// Braked to a stop from speed it comes down through the gears, does
/// not stall, ends in first, and pulls away again on the throttle.
#[test]
fn the_automatic_gearbox_comes_down_and_pulls_away_again() {
    let mut rig = Rig::new(true);
    rig.hold_until(GO, |rig| rig.kmh() >= 70.0);
    let before = rig.gears.len();
    rig.hold_until(STOP, |rig| rig.kmh().abs() < 0.5);
    // The brake key let go at the stop: held on, it would take reverse.
    rig.hold(Keys::default(), 2.0);
    let down: Vec<Gear> = rig.changes()[before..].to_vec();
    assert_eq!(down, [Gear::Third, Gear::Second, Gear::First]);
    assert!(rig.state().running, "it stalled");
    rig.hold(GO, 4.0);
    assert!(rig.kmh() > 15.0, "{} km/h four seconds on", rig.kmh());
    assert!(rig.state().running);
}

/// The brake key held on through a stop takes reverse and backs the jeep
/// up; the throttle key then stops it, takes first and drives it off
/// forwards. The engine runs throughout.
#[test]
fn the_brake_key_held_at_a_standstill_reverses() {
    let mut rig = Rig::new(true);
    rig.hold_until(GO, |rig| rig.kmh() >= 30.0);
    rig.hold_until(STOP, |rig| rig.kmh() <= -5.0);
    println!("backing at {:.1} km/h after {:.1} s", rig.kmh(), rig.time);
    assert_eq!(rig.state().gear, Gear::Reverse);
    assert!(rig.state().running, "it stalled going into reverse");
    // In reverse the brake key is the throttle and the throttle key the
    // brake.
    let controls = rig.controls();
    assert!(controls.throttle > 0.9 && controls.brake == 0.0);
    rig.hold_until(GO, |rig| rig.kmh() >= -0.5);
    assert_eq!(rig.state().gear, Gear::Reverse, "first before it stood");
    rig.hold_until(GO, |rig| rig.kmh() >= 10.0);
    assert_eq!(rig.state().gear, Gear::First);
    assert!(rig.state().running);
    // From rest in neutral the brake key alone backs it up too.
    let mut parked = Rig::new(true);
    parked.hold(STOP, 3.0);
    assert_eq!(parked.state().gear, Gear::Reverse);
    assert!(parked.kmh() < -5.0, "{} km/h", parked.kmh());
    // Without the setting the brake key is only the brake.
    let mut manual = Rig::new(false);
    manual.hold(STOP, 3.0);
    assert_eq!(manual.controls().gear, Gear::Neutral);
    assert!(manual.kmh().abs() < 0.5);
}

/// With the clutch helper at work the engine is not stalled by a
/// gearbox that stops dead under it: the handbrake pulled on at speed in
/// gear with the brake key held.
#[test]
fn the_helped_engine_does_not_stall() {
    let mut rig = Rig::new(true);
    rig.hold_until(GO, |rig| rig.kmh() >= 40.0);
    rig.app
        .world_mut()
        .resource_mut::<Actions>()
        .vehicle
        .handbrake = true;
    rig.step(STOP);
    rig.app
        .world_mut()
        .resource_mut::<Actions>()
        .vehicle
        .handbrake = false;
    assert!(rig.controls().handbrake, "the handbrake is not on");
    let mut least: f32 = f32::MAX;
    for _ in 0..(8.0 * FIXED_HZ as f32) as usize {
        // The key is let go at the stop: held on, it would take reverse.
        let keys = if rig.kmh() > 1.0 {
            STOP
        } else {
            Keys::default()
        };
        rig.step(keys);
        least = least.min(rig.state().rpm);
        assert!(rig.state().running, "stalled at {:.1} s", rig.time);
    }
    println!("handbrake at 40 km/h in gear: least {least:.0} rpm");
    assert!(rig.kmh().abs() < 1.0, "{} km/h", rig.kmh());
    assert!(rig.state().rpm > 500.0, "{} rpm at rest", rig.state().rpm);
}

/// Holding a steady 50 km/h on a light throttle it does not hunt, and
/// the foot put down takes third.
#[test]
fn the_automatic_gearbox_holds_a_gear_and_kicks_down() {
    let mut rig = Rig::new(true);
    rig.hold_until(GO, |rig| rig.kmh() >= 50.0);
    // Feathered: on and off the throttle about 50 km/h for 20 s.
    let settled = rig.time + 3.0;
    for _ in 0..(20.0 * FIXED_HZ as f32) as usize {
        let keys = if rig.kmh() < 50.0 {
            GO
        } else {
            Keys::default()
        };
        rig.step(keys);
    }
    let after: Vec<Gear> = rig
        .gears
        .iter()
        .filter(|(at, _)| *at > settled)
        .map(|(_, gear)| *gear)
        .collect();
    assert!(after.len() <= 1, "it hunted: {after:?}");
    assert_eq!(rig.state().gear, Gear::Fourth);
    // Let it fall to 40 km/h, then floor it.
    rig.hold_until(Keys::default(), |rig| rig.kmh() <= 40.0);
    assert_eq!(rig.state().gear, Gear::Fourth);
    rig.hold(GO, 2.5);
    assert_eq!(rig.state().gear, Gear::Third, "no kickdown");
}

/// With the setting off the lever is left where it is.
#[test]
fn without_the_setting_the_lever_is_the_drivers() {
    let mut rig = Rig::new(false);
    rig.hold(GO, 3.0);
    assert_eq!(rig.controls().gear, Gear::Neutral);
    assert!(rig.kmh().abs() < 1.0);
}

/// The brake key held with a steering key at 50 km/h: the jeep turns,
/// because the foot stops short of locking the front wheels, and it
/// stops in little more road than with the pedal stamped flat.
#[test]
fn the_jeep_steers_while_the_brake_key_is_held() {
    let mut turned = Rig::new(true);
    turned.hold_until(GO, |rig| rig.kmh() >= 50.0);
    let mut most_yaw: f32 = 0.0;
    let mut least_pedal: f32 = 1.0;
    let keys = Keys { steer: 1.0, ..STOP };
    for frame in 0..(1.5 * FIXED_HZ as f32) as usize {
        turned.step(keys);
        most_yaw = most_yaw.max(turned.yaw_rate());
        if frame > FIXED_HZ as usize / 2 {
            least_pedal = least_pedal.min(turned.controls().brake);
        }
    }
    println!("braking and steering: {most_yaw:.2} rad/s, pedal down to {least_pedal:.2}");
    assert!(most_yaw > 0.25, "it turned at {most_yaw} rad/s at the most");
    assert!(turned.controls().brake > 0.2, "the foot came right off");

    // In a straight line: the key against the pedal held flat.
    let stop = |flat: bool| {
        let mut rig = Rig::new(true);
        rig.hold_until(GO, |rig| rig.kmh() >= 60.0);
        let from = rig.at();
        let began = rig.time;
        for _ in 0..(20.0 * FIXED_HZ as f32) as usize {
            if rig.kmh() < 1.0 {
                break;
            }
            if flat {
                // What the key did before: the pedal to the floor.
                rig.app.world_mut().resource_mut::<AtTheWheel>().scripted = true;
                let mut controls = rig.controls();
                controls.brake = 1.0;
                controls.throttle = 0.0;
                *rig.app
                    .world_mut()
                    .get_mut::<VehicleControls>(rig.jeep)
                    .unwrap() = controls;
                rig.step(Keys::default());
            } else {
                rig.step(STOP);
            }
        }
        (rig.at().distance(from), rig.time - began)
    };
    let (by_key, key_time) = stop(false);
    let (flat, flat_time) = stop(true);
    println!(
        "60 km/h to rest: {by_key:.1} m in {key_time:.1} s by the key, {flat:.1} m in {flat_time:.1} s flat"
    );
    // The key's pedal takes 0.2 s to go down, which is 1.7 m at this
    // speed; the rest is what the foot gives away to keep the wheels
    // turning.
    assert!(by_key < 1.15 * flat, "{by_key} m by the key, {flat} m flat");
}

/// Both pedals at a standstill: the engine revs against an open clutch
/// and the jeep stays put; the brake let go, it goes.
#[test]
fn both_pedals_rev_the_engine_and_the_brake_let_go_launches() {
    let mut rig = Rig::new(true);
    rig.hold(BOTH, 2.5);
    let (rpm, clutch) = (rig.state().rpm, rig.state().clutch);
    println!(
        "both pedals standing: {rpm:.0} rpm, clutch {clutch:.2}, {} {:.1} km/h",
        rig.state().gear.name(),
        rig.kmh()
    );
    assert_eq!(rig.state().gear, Gear::First);
    assert!(rpm > 2500.0, "the engine is held at {rpm} rpm");
    assert!(clutch < 0.05, "the clutch drags at {clutch}");
    assert!(rig.kmh().abs() < 0.5);
    rig.hold(GO, 3.0);
    assert!(rig.kmh() > 12.0, "{} km/h three seconds on", rig.kmh());
    assert!(rig.state().running);
    // On the move both pedals slow it; neither key is lost.
    rig.hold_until(GO, |rig| rig.kmh() >= 40.0);
    rig.hold(BOTH, 1.0);
    let controls = rig.controls();
    assert!(controls.throttle > 0.9 && controls.brake > 0.2);
    assert!(rig.kmh() < 38.0);
}
