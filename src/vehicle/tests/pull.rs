/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The pull to one side (handoff V6, step 0). The jeep is driven down the
//! pad from a standstill to 60 km/h and held there, with nobody aboard,
//! with a driver on the left and with the same mass on the right: first
//! with the steering clamped at exactly nothing, which is the physics
//! alone, then with no key held and the driver's hands keeping the line
//! (`controls::hands::Line`), which is how it is driven. What each wheel
//! does is printed (`cargo test vehicle::tests::pull -- --nocapture`):
//! load, rolling resistance, the force along and across the wheel and the
//! yaw moment each makes about the centre of mass.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    physics::FIXED_HZ,
    vehicle::{
        AutoClutch, Definitions, Drivetrain, EngineState, Occupants, RunningGear, VehicleControls,
        controls::hands::Line, definition::powertrain::Gear, dynamics::steering,
    },
    world::terrain::Surface,
};

use super::course::{course_app, jeep};

const KMH: f32 = 1.0 / 3.6;
/// The speed held, m/s.
const CRUISE: f32 = 60.0 * KMH;
/// Where the run starts on the pad: right of its middle, so that a pull to
/// the left has the room.
const START: Vec3 = Vec3::new(18.0, 0.0, 50.0);
/// The stretch a drift is measured over, metres.
const STRETCH: f32 = 500.0;

/// What a run measured.
struct Run {
    /// Metres to the right of the start's line after [`STRETCH`] from a
    /// standstill.
    from_rest: f32,
    /// Metres moved to the right over [`STRETCH`] at the steady speed.
    at_speed: f32,
    /// The heading at the end, degrees to the left.
    heading: f32,
}

/// The lever for a road speed.
fn gear_for(speed: f32) -> Gear {
    if speed < 6.0 {
        Gear::First
    } else if speed < 10.5 {
        Gear::Second
    } else if speed < 15.5 {
        Gear::Third
    } else {
        Gear::Fourth
    }
}

/// Prints what each wheel is doing.
fn report(app: &App, entity: Entity, label: &str) {
    let world = app.world();
    let defs = world.resource::<Definitions>();
    let def = defs.get(defs.find("uaz469").unwrap());
    let chassis = def.chassis.as_ref().unwrap();
    let rolling = chassis.tyres.grip(Surface::Tarmac).rolling;
    let place = world.get::<Transform>(entity).unwrap();
    let gear = world.get::<RunningGear>(entity).unwrap();
    let turning = world.get::<AngularVelocity>(entity).unwrap().0;
    let velocity = world.get::<LinearVelocity>(entity).unwrap().0;
    // The wheels' forces and contacts are those of the step's start; the
    // body has moved a step on since.
    let centre = place.transform_point(world.get::<ComputedCenterOfMass>(entity).unwrap().0)
        - velocity / FIXED_HZ as f32;
    let (right, forward) = (place.right(), place.forward());
    println!(
        "  {label}: {:.1} km/h, heading {:+.3} deg, yaw rate {:+.5} rad/s, sideways {:+.4} m/s, \
         roll {:+.3} deg, centre of mass {:+.4} m off the centreline",
        velocity.dot(*forward) / KMH,
        forward.x.atan2(-forward.z).to_degrees(),
        turning.y,
        velocity.dot(*right),
        gear.roll.to_degrees(),
        (centre - place.translation).dot(*right),
    );
    println!("    wheel   load N   rolling N   ahead N    aside N   slip deg   yaw N m");
    let mut total = 0.0;
    for (at, wheel) in gear.wheels.iter().enumerate() {
        let heading = place.rotation * Quat::from_rotation_y(wheel.steer) * Vec3::NEG_Z;
        let aside = heading.cross(wheel.normal);
        let moment = (wheel.point - centre).cross(wheel.force).y;
        total += moment;
        println!(
            "    {:<6} {:8.0} {:10.1} {:10.1} {:10.1} {:9.4} {:9.2}",
            def.wheels.nodes[at].node.trim_start_matches("wheel_"),
            wheel.load,
            rolling * wheel.load,
            wheel.force.dot(heading),
            wheel.force.dot(aside),
            wheel.slip_angle.to_degrees(),
            moment,
        );
    }
    println!("    yaw moment of the four: {total:+.2} N m (positive turns left)");
}

/// The pad's edge either side of its middle, less a margin, metres.
const EDGE: f32 = 27.0;

/// Drives the stretch: with the steering clamped at nothing, or with no
/// key held and the `hands` keeping the line.
fn drive(aboard: &[(&str, f32)], label: &str, hands: bool) -> Run {
    let mut app = course_app(FIXED_HZ);
    let entity = jeep(&mut app, Transform::from_translation(START));
    app.update();
    let world = app.world_mut();
    let def = {
        let defs = world.resource::<Definitions>();
        defs.get(defs.find("uaz469").unwrap()).clone()
    };
    for (seat, kg) in aboard {
        let who = world.spawn_empty().id();
        let seat = def.seat(seat).unwrap();
        assert!(
            world
                .get_mut::<Occupants>(entity)
                .unwrap()
                .take(seat, who, *kg)
        );
    }
    let chassis = def.chassis.as_ref().unwrap();
    let centres = &def.rig.wheel_centres;
    let (front, rear) = (&chassis.axles[0], &chassis.axles[1]);
    let wheelbase = (centres[rear.left].z - centres[front.left].z).abs();
    let track = (centres[front.right].x - centres[front.left].x).abs();
    let tightest = steering::curvature(&chassis.steering, 1.0, wheelbase, track);
    let (mut line, mut steer, mut most) = (Line::default(), 0.0_f32, 0.0_f32);
    world.entity_mut(entity).insert((
        Drivetrain::running(chassis, def.wheels.nodes.len()),
        AutoClutch(true),
    ));
    println!("{label}:");
    let mut run = Run {
        from_rest: f32::NAN,
        at_speed: f32::NAN,
        heading: 0.0,
    };
    // Where the steady stretch began.
    let mut steady: Option<Vec3> = None;
    let (mut settled, mut said) = (0.0, [false; 2]);
    for _ in 0..(120.0 * FIXED_HZ) as usize {
        let world = app.world_mut();
        let speed = world.get::<EngineState>(entity).unwrap().speed;
        let short = CRUISE - speed;
        if hands {
            let ahead = world.get::<Transform>(entity).unwrap().forward();
            let turning = world.get::<AngularVelocity>(entity).unwrap().0.y;
            steer = line.step(
                &chassis.steering,
                &chassis.controls.steering,
                (steer, 0.0),
                (speed, 1.0),
                ((-ahead.x).atan2(-ahead.z), turning),
                (
                    1.0,
                    tightest,
                    crate::vehicle::controls::hands::Slide::default(),
                ),
                1.0 / FIXED_HZ as f32,
            );
            most = most.max(steer.abs());
        }
        *world.get_mut::<VehicleControls>(entity).unwrap() = VehicleControls {
            ignition: true,
            gear: gear_for(speed),
            throttle: (0.15 + 3.0 * short).clamp(0.0, 1.0),
            steer,
            ..default()
        };
        app.update();
        let place = *app.world().get::<Transform>(entity).unwrap();
        let gone = START.z - place.translation.z;
        if !said[0] && speed > 30.0 * KMH {
            said[0] = true;
            report(&app, entity, "pulling through 30 km/h");
        }
        settled = if short.abs() < 0.5 * KMH {
            settled + 1.0 / FIXED_HZ as f32
        } else {
            0.0
        };
        if steady.is_none() && settled > 3.0 {
            steady = Some(place.translation);
        }
        if let Some(from) = steady {
            if !said[1] && from.z - place.translation.z > 0.5 * STRETCH {
                said[1] = true;
                report(&app, entity, "steady");
            }
            if run.at_speed.is_nan() && from.z - place.translation.z >= STRETCH {
                run.at_speed = place.translation.x - from.x;
            }
        }
        if run.from_rest.is_nan() && gone >= STRETCH {
            run.from_rest = place.translation.x - START.x;
        }
        let done = !run.from_rest.is_nan() && !run.at_speed.is_nan();
        if done || place.translation.x.abs() > EDGE {
            let forward = place.forward();
            run.heading = forward.x.atan2(-forward.z).to_degrees();
            // A heading to the left is a turn towards -X.
            run.heading = -run.heading;
            break;
        }
    }
    if hands {
        let angle = steering::wheel_angle(most * tightest, wheelbase, 0.0).to_degrees();
        println!("  the hands used at most {most:.4} of the lock, {angle:.3} deg at the wheels");
    }
    println!(
        "  drift over {STRETCH} m: {:+.2} m from rest, {:+.2} m at 60 km/h (positive to the \
         right); heading at the end {:+.3} deg to the left",
        run.from_rest, run.at_speed, run.heading
    );
    run
}

/// With the steering straight the jeep keeps its line: less than 2 m of
/// drift in 500 m at 60 km/h with a driver alone (handoff V6), and no more
/// with the same mass on the other side or with nobody aboard.
#[test]
fn keeps_its_line_with_the_wheel_straight() {
    // The wheel clamped: what the physics alone does. Nobody aboard it
    // runs true; someone on one side turns it their way (a not-a-number
    // is a run that reached the pad's edge first).
    let empty = drive(&[], "nobody aboard, the wheel clamped", false);
    let left = drive(
        &[("driver", 80.0)],
        "a driver of 80 kg, the wheel clamped",
        false,
    );
    let right = drive(
        &[("passenger", 80.0)],
        "80 kg in the passenger's seat, the wheel clamped",
        false,
    );
    assert!(empty.from_rest.abs() < 0.5 && empty.at_speed.abs() < 0.5);
    assert!(
        left.from_rest < -5.0,
        "the driver's side: {}",
        left.from_rest
    );
    assert!(
        right.heading < -1.0,
        "the passenger's side: {}",
        right.heading
    );
    // Driven: no key held, the hands on the wheel.
    let empty = drive(&[], "nobody aboard, the hands on the wheel", true);
    let left = drive(
        &[("driver", 80.0)],
        "a driver of 80 kg, the hands on the wheel",
        true,
    );
    let right = drive(
        &[("passenger", 80.0)],
        "80 kg in the passenger's seat, the hands on the wheel",
        true,
    );
    for (run, who) in [(&empty, "empty"), (&left, "driver"), (&right, "passenger")] {
        assert!(
            run.at_speed.abs() < 2.0 && run.from_rest.abs() < 2.0,
            "{who}: it drifted {} m from rest and {} m at 60 km/h in {STRETCH} m",
            run.from_rest,
            run.at_speed
        );
    }
}
