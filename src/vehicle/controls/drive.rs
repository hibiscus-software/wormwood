/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The keys of whoever is at the wheel, every frame: pedals pressed at
//! their rates, the wheel turned as far as the speed allows, the key, the
//! horn, the gear lever under the mouse while the shifter is held, and
//! the switches and levers that a press moves (through
//! [`super::operate`]). This is the one writer of a driven vehicle's
//! [`VehicleControls`]; the scripted checks write their own vehicle's.

use avian3d::prelude::AngularVelocity;
use bevy::prelude::*;

use super::{
    AtTheWheel, Cab, HandbrakeReleased, HandbrakeSet, Operate, Said, SwitchClicked,
    TransferShifted, auto, gate, hands,
    operate::{Seen, key_blocked, operate},
};
use crate::{
    core::Settings,
    input::{Actions, Driving},
    vehicle::{
        AutoClutch, Drivetrain, EngineState, Panels, Parts, PartsState, RunningGear, Vehicle,
        VehicleControls, VehicleDef,
        debug::checks::CheckRun,
        definition::{
            Definitions,
            chassis::{Axle, Chassis},
            parts::Role,
            powertrain::Gear,
        },
        dynamics::{Turn, WheelState, steering, wheel_shares},
        powertrain::engine,
    },
    world::terrain::Surface,
};

/// The acceleration of gravity, m/s².
const GRAVITY: f32 = 9.81;

/// What an axle's tyres have where they stand: their side grip, the
/// slip angle they are at their peak at and the slip angle they are at
/// now (radians, positive drifting to the right), each the mean of the
/// wheels that are down. With none down, as on dry tarmac and not
/// slipping.
pub(crate) fn standing(chassis: &Chassis, gear: &RunningGear, axle: &Axle) -> (f32, f32, f32) {
    let down: Vec<&WheelState> = [axle.left, axle.right]
        .into_iter()
        .map(|at| &gear.wheels[at])
        .filter(|wheel| wheel.fitted && wheel.grounded)
        .collect();
    if down.is_empty() {
        let lat = axle.grip(&chassis.tyres.tarmac).lat;
        return (lat.peak, (lat.peak / lat.stiffness).atan(), 0.0);
    }
    let (mut grip, mut peak, mut slip) = (0.0, 0.0, 0.0);
    for wheel in &down {
        let ground = chassis.tyres.grip(wheel.surface.unwrap_or(Surface::Tarmac));
        let lat = axle.grip(ground).lat;
        grip += lat.peak * (1.0 - wheel.wetness * (1.0 - ground.wet_grip)) * wheel.grip;
        peak += (lat.peak / lat.stiffness).atan();
        slip += wheel.slip_angle;
    }
    let count = down.len() as f32;
    (grip / count, peak / count, slip / count)
}

/// What an axle's tyres have of their grip as they are, worn or flat:
/// the mean of the wheels that are down, 1 with none.
fn worn(gear: &RunningGear, axle: &Axle) -> f32 {
    let down: Vec<f32> = [axle.left, axle.right]
        .into_iter()
        .map(|at| &gear.wheels[at])
        .filter(|wheel| wheel.fitted && wheel.grounded)
        .map(|wheel| wheel.grip)
        .collect();
    if down.is_empty() {
        1.0
    } else {
        down.iter().sum::<f32>() / down.len() as f32
    }
}

type Driven<'a> = (
    &'a Vehicle,
    &'a mut VehicleControls,
    &'a mut AutoClutch,
    &'a mut Cab,
    &'a EngineState,
    &'a RunningGear,
    &'a Panels,
    (&'a Transform, &'a AngularVelocity),
    Option<(&'a Drivetrain, &'a PartsState, &'a Parts)>,
);

/// Why the engine has not started, to whoever holds the key: the first
/// that applies, and nothing while it is simply turning and about to
/// fire (handoff VT1c).
fn start_hint(
    def: &VehicleDef,
    chassis: &Chassis,
    (controls, state): (&VehicleControls, &EngineState),
    (drivetrain, supplies, parts): (&Drivetrain, &PartsState, &Parts),
) -> Option<String> {
    let hints = &chassis.controls.ignition.hints;
    if let Some(fittings) = &def.fittings {
        let places: Vec<usize> = fittings.roles(Role::Battery).collect();
        let empty: Vec<usize> = places
            .iter()
            .copied()
            .filter(|&slot| parts.slots.get(slot).is_none_or(Option::is_none))
            .collect();
        if !places.is_empty() && empty.len() == places.len() {
            return Some(hints.no_battery.clone());
        }
        if let Some(&slot) = empty.first() {
            return Some(format!("{} {}", fittings.slots[slot].name, hints.missing));
        }
    }
    if supplies.battery.is_none_or(|charge| charge <= 0.0) || supplies.engine.clicks {
        return Some(hints.battery_flat.clone());
    }
    let train = &chassis.powertrain;
    let tank = controls.tank.min(train.tanks - 1);
    if drivetrain.bowl <= 0.0 && supplies.fuel[tank] <= 0.0 {
        return Some(hints.no_fuel.clone());
    }
    if state.gear != Gear::Neutral && state.clutch > 0.5 {
        return Some(hints.in_gear.clone());
    }
    let starting = drivetrain.starting;
    (controls.starter && starting.needed >= hints.cold_from_s && starting.turned < starting.needed)
        .then(|| hints.cold.clone())
}

type Told<'w> = (
    MessageWriter<'w, SwitchClicked>,
    MessageWriter<'w, HandbrakeSet>,
    MessageWriter<'w, HandbrakeReleased>,
    MessageWriter<'w, TransferShifted>,
);

#[allow(clippy::too_many_arguments)]
pub(super) fn drive(
    time: Res<Time>,
    defs: Res<Definitions>,
    actions: Res<Actions>,
    settings: Option<Res<Settings>>,
    at: Res<AtTheWheel>,
    mut routed: ResMut<Driving>,
    mut vehicles: Query<Driven, Without<CheckRun>>,
    (mut clicked, mut set, mut released, mut shifted): Told,
    mut had: Local<Option<Entity>>,
) {
    let (dt, now) = (time.delta_secs(), time.elapsed_secs());
    let driven = at.vehicle().filter(|&vehicle| vehicles.contains(vehicle));
    if routed.0 != driven.is_some() {
        routed.0 = driven.is_some();
    }
    // Whoever had the wheel has let go of it: the pedals come up, the
    // starter and the horn are let go and the clutch is the pedal's
    // again, so that an engine left running in gear stalls as it would.
    // The levers, the key and the switches stay as they were left; but
    // a driver for whom the helper worked the clutch (the automatic
    // gearbox, or the automatic clutch at all times) never learnt that
    // a gear left in stalls the engine, so for them the lever is put in
    // neutral first (handoff VT1c).
    if *had != driven {
        // A script that takes the controls over is not a driver leaving.
        let helped = !at.scripted
            && settings.as_ref().is_none_or(|settings| {
                settings.controls.automatic_gearbox || settings.controls.automatic_clutch_always
            });
        if let Some((_, mut controls, mut auto, mut cab, ..)) =
            had.and_then(|vehicle| vehicles.get_mut(vehicle).ok())
        {
            if helped {
                controls.gear = Gear::Neutral;
            }
            controls.throttle = 0.0;
            controls.steer = 0.0;
            controls.brake = 0.0;
            controls.clutch = 0.0;
            controls.starter = false;
            controls.horn = false;
            auto.0 = false;
            cab.knob = None;
            cab.grip = None;
            cab.hand = default();
            cab.line = default();
            cab.foot = default();
            cab.throttle_lately = 0.0;
            cab.turning_round = 0.0;
        }
        *had = driven;
    }
    let Some((
        kind,
        mut controls,
        mut auto,
        mut cab,
        state,
        gear,
        panels,
        (place, turning),
        fitted,
    )) = driven.and_then(|vehicle| vehicles.get_mut(vehicle).ok())
    else {
        return;
    };
    let vehicle = driven.unwrap_or(Entity::PLACEHOLDER);
    let def = defs.get(kind.def);
    let Some(chassis) = &def.chassis else {
        return;
    };
    let data = &chassis.controls;
    let keys = actions.vehicle;
    let mut next = *controls;
    let automatic = settings
        .as_ref()
        .is_some_and(|settings| settings.controls.automatic_gearbox);

    // The pedals. With the automatic gearbox in reverse the brake key is
    // the way the vehicle goes: the feet change keys (`auto::Keys`).
    let go_stop = auto::Keys {
        throttle: keys.throttle,
        brake: keys.brake,
    };
    let (throttle_key, brake_key) = if automatic {
        go_stop.feet(next.gear)
    } else {
        (keys.throttle, keys.brake)
    };
    let pedals = &data.pedals;
    next.throttle = hands::pedal(
        next.throttle,
        throttle_key,
        pedals.throttle_press,
        pedals.throttle_release,
        dt,
    );
    // The foot on the brake stops short of locking the front wheels.
    let front_axle = &chassis.axles[0];
    let locking = gear.speed.abs() > pedals.brake_lock_speed
        && [front_axle.left, front_axle.right].into_iter().any(|at| {
            let wheel = &gear.wheels[at];
            wheel.fitted && wheel.grounded && wheel.locked
        });
    let mut foot = cab.foot;
    next.brake = foot.step(pedals, next.brake, brake_key, locking, dt);
    if cab.foot != foot {
        cab.foot = foot;
    }
    next.clutch = hands::pedal(
        next.clutch,
        keys.clutch,
        pedals.clutch_press,
        pedals.clutch_release,
        dt,
    );

    // The wheel.
    let centres = &def.rig.wheel_centres;
    // The rear, for a slide, is the axle furthest back.
    let (front, rear) = (&chassis.axles[0], &chassis.axles[chassis.axles.len() - 1]);
    let wheelbase = chassis.wheelbase(centres);
    let track = (centres[front.right].x - centres[front.left].x).abs();
    let (front_grip, ..) = standing(chassis, gear, front);
    // The grip the limit is worked out from is the ground's as the tyres
    // have it: worn or flat tyres at either end lower it (handoff V7).
    let front_grip = front_grip * (worn(gear, rear) / worn(gear, front)).min(1.0);
    let limit = hands::steer_limit(
        &chassis.steering,
        &data.steering,
        (gear.speed, front_grip),
        wheelbase,
        track,
    );
    let tightest = steering::curvature(&chassis.steering, 1.0, wheelbase, track);
    // A slide of the rear, going forward at more than a crawl.
    let help = settings
        .as_ref()
        .is_none_or(|settings| settings.controls.steering_help);
    let slide = if gear.speed > data.steering.line_speed {
        let (_, peak, rear_slip) = standing(chassis, gear, rear);
        hands::Slide::of(
            &data.steering,
            (rear_slip, peak),
            help,
            (wheelbase, tightest),
        )
    } else {
        hands::Slide::default()
    };
    let shares = wheel_shares(def);
    let at_rest = (shares[front.left] + shares[front.right]) * GRAVITY;
    let carried = gear.wheels[front.left].load + gear.wheels[front.right].load;
    let ahead = place.forward();
    let mut line = cab.line;
    next.steer = line.step(
        &chassis.steering,
        &data.steering,
        (next.steer, keys.steer),
        (gear.speed, carried / at_rest.max(1.0)),
        ((-ahead.x).atan2(-ahead.z), turning.y),
        (limit, tightest, slide),
        dt,
    );
    if cab.line != line {
        cab.line = line;
    }

    // The key and the horn.
    let blocked = key_blocked(&Seen { def, state, panels });
    if keys.key && data.ignition.requires_key {
        cab.refuse(data.ignition.no_key.clone(), now);
    } else if let Some(refusal) = blocked.filter(|_| keys.key && !state.running) {
        cab.refuse(refusal.to_owned(), now);
    } else {
        (next.ignition, next.starter) = cab.hand.step(
            (next.ignition, state.running),
            keys.key,
            data.ignition.hold_s,
            dt,
        );
    }
    next.horn = keys.horn;
    // Why it has not started, while the key is held.
    let hint = fitted
        .filter(|_| keys.key && !state.running && !data.ignition.requires_key && blocked.is_none())
        .and_then(|fitted| start_hint(def, chassis, (&next, state), fitted));
    match hint {
        Some(text) => cab.hint(text, now),
        None => cab.unhint(),
    }

    // What a press moves.
    let pressed = [
        (keys.handbrake, Operate::Handbrake),
        (keys.lights, Operate::Lights),
        (keys.wipers, Operate::Wipers),
        (keys.indicator_left, Operate::Indicator(Turn::Left)),
        (keys.indicator_right, Operate::Indicator(Turn::Right)),
        (keys.front_axle, Operate::FrontAxle),
        (keys.range, Operate::Range),
    ];
    let seen = Seen { def, state, panels };
    for (_, what) in pressed.into_iter().filter(|(pressed, _)| *pressed) {
        match operate(what, &mut next, &seen) {
            Ok(Some(Said::Switch(control))) => {
                clicked.write(SwitchClicked { vehicle, control });
            }
            Ok(Some(Said::HandbrakeSet)) => {
                set.write(HandbrakeSet { vehicle });
            }
            Ok(Some(Said::HandbrakeReleased)) => {
                released.write(HandbrakeReleased { vehicle });
            }
            Ok(Some(Said::Transfer {
                front_drive,
                low_range,
            })) => {
                shifted.write(TransferShifted {
                    vehicle,
                    front_drive,
                    low_range,
                });
            }
            Ok(None) => {}
            Err(why) => cab.refuse(why, now),
        }
    }

    // The gear lever, under the mouse while the shifter is held. First
    // and reverse have no synchromesh: on the move the knob stops at the
    // mouth of their slots.
    let always = settings
        .as_ref()
        .is_none_or(|settings| settings.controls.automatic_clutch_always);
    if keys.shifter {
        let shape = gate::Shape::of(&chassis.dash.gear);
        let sensitivity = settings
            .as_ref()
            .map_or(1.0, |settings| settings.controls.shifter_sensitivity);
        let per_count = shape.per_count(&data.gate) * sensitivity;
        let grip = cab.grip.unwrap_or_else(|| shape.rest(next.gear));
        // The mouse to the right leans the lever to the right, which is
        // negative across; towards the player is back.
        let by = Vec2::new(-keys.shift.x, keys.shift.y) * per_count;
        let fast = gear.speed.abs() > chassis.powertrain.gearbox.crash_speed;
        let held = next.gear;
        let (grip, knob, stopped) = shape.dragged(&data.gate, grip, by, |gear| {
            fast && gear != held && matches!(gear, Gear::First | Gear::Reverse)
        });
        cab.grip = Some(grip);
        if stopped.is_some() {
            cab.refuse(data.gate.too_fast.clone(), now);
        }
        if cab.stopped != stopped {
            cab.stopped = stopped;
        }
        next.gear = shape.asked(&data.gate, knob, next.gear);
        if cab.knob != Some(knob) {
            cab.knob = Some(knob);
        }
    } else if cab.knob.is_some() {
        // Let go: the gear that is asked for stays, and a lever between
        // slots falls back to neutral. A gear that the box refused is
        // not held against it any longer.
        cab.knob = None;
        cab.grip = None;
        cab.stopped = None;
        if next.clutch > 0.0 && state.gear != next.gear {
            next.gear = state.gear;
        }
    }
    // The automatic gearbox, if the setting has it: with the lever let
    // go it changes up and down by the road speed and the throttle
    // (`auto`), and takes first out of neutral when the throttle is
    // pressed; the helper works the clutch. The brake key held at a
    // standstill takes reverse, and the throttle key held at a standstill
    // in reverse takes first again (`auto::turn_round`).
    cab.change_in = (cab.change_in - dt).max(0.0);
    cab.throttle_lately +=
        (next.throttle - cab.throttle_lately) * (1.0 - (-dt / auto::FOOT_TIME).exp());
    if state.gear != next.gear {
        // The wait is from when a change has gone in.
        cab.change_in = data.gate.auto_dwell_s;
        cab.turning_round = 0.0;
    } else if automatic && !keys.shifter && next.clutch == 0.0 && state.running {
        let train = &chassis.powertrain;
        let round = auto::turn_round(next.gear, gear.speed, go_stop);
        cab.turning_round = if round.is_some() {
            cab.turning_round + dt
        } else {
            0.0
        };
        if let Some(round) = round.filter(|_| cab.turning_round >= auto::TURN_ROUND) {
            next.gear = round;
            cab.turning_round = 0.0;
            cab.change_in = data.gate.auto_dwell_s;
        }
        let range = if state.low_range {
            train.transfer.low
        } else {
            train.transfer.high
        };
        let turns = range * train.transfer.final_drive * gear.speed / def.wheels.radius;
        let seen = auto::Seen {
            lever: next.gear,
            throttle: cab.throttle_lately,
            speed: gear.speed,
            crash_speed: train.gearbox.crash_speed,
            top: train.gearbox.top(),
        };
        let wanted = auto::choose(&data.gate, &seen, |gear| {
            engine::rpm(train.gearbox.ratio(gear) * turns)
        });
        if wanted != next.gear && cab.change_in == 0.0 {
            next.gear = wanted;
            cab.change_in = data.gate.auto_dwell_s;
        }
    }
    // The helper works the clutch while the shifter is held, and always
    // if the setting says so; a foot on the pedal takes it over. With
    // the automatic gearbox the helper never lets go, so that the engine
    // cannot be stalled: the pedal only holds the clutch further out.
    let helped = automatic || ((keys.shifter || always) && next.clutch == 0.0);
    if auto.0 != helped {
        auto.0 = helped;
    }
    if *controls != next {
        *controls = next;
    }
}
