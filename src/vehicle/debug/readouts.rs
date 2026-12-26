/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the vehicle tab shows of the nearest vehicle and changes nothing
//! by: what the body and each wheel are doing (handoff V2), the
//! powertrain (V3: the engine's speed against its torque curve, the gear,
//! the clutch, the torque at each stage of the driveline and at each
//! wheel, fuel, temperature and battery), what the driver asks and what
//! the cab is doing (V5), and what the player's look rests on (V4).

use bevy::prelude::*;
use imgui::{ProgressBar, Ui};

use crate::player::interact::Interact;

use super::super::{
    Cab, Drivetrain, EngineState, RunningGear, VehicleControls, VehicleDef,
    controls::hands,
    definition::chassis::{Chassis, axle_group},
    dynamics::{StepCost, steering},
    powertrain::engine,
};

/// Begins a table of readings with a column for each of these heads.
/// [`cells`] fills its rows and [`end_table`] ends it.
pub(super) fn begin_table(ui: &Ui, id: &str, heads: &[&str]) {
    ui.columns(heads.len() as i32, id, true);
    for head in heads {
        ui.text_disabled(head);
        ui.next_column();
    }
    ui.separator();
}

/// A row of a table, or the first cells of one.
pub(super) fn cells<const N: usize>(ui: &Ui, cells: [String; N]) {
    for cell in cells {
        ui.text(cell);
        ui.next_column();
    }
}

/// Ends a table: what follows is across the whole width again.
pub(super) fn end_table(ui: &Ui) {
    ui.columns(1, "", false);
}

fn on(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// What the body and each wheel are doing.
pub(super) fn body(
    ui: &Ui,
    def: &VehicleDef,
    gear: &RunningGear,
    controls: Option<&VehicleControls>,
    cost: &mut ResMut<StepCost>,
) {
    ui.text(format!(
        "Speed {:.1} km/h   g: ahead {:.2}  side {:.2}   roll {:.1}  pitch {:.1} deg",
        gear.speed * 3.6,
        -gear.accel_g.z,
        gear.accel_g.x,
        gear.roll.to_degrees(),
        gear.pitch.to_degrees(),
    ));
    if let Some(controls) = controls {
        ui.text(format!(
            "Throttle {:.2}  steer {:.2}  brake {:.2}  clutch pedal {:.2}  handbrake {}  lever {}",
            controls.throttle,
            gear.steer,
            controls.brake,
            controls.clutch,
            on(controls.handbrake),
            controls.gear.name(),
        ));
    }
    let heads = [
        "wheel", "on", "mm", "load N", "slip", "angle", "rpm", "ground", "wet", "",
    ];
    begin_table(ui, "wheels", &heads);
    for (wheel, state) in def.wheels.nodes.iter().zip(&gear.wheels) {
        let ground = state.surface.map_or("hard", |surface| surface.name());
        cells(
            ui,
            [
                wheel.node.clone(),
                if state.grounded { "yes" } else { "no" }.to_owned(),
                format!("{:.0}", state.travel * 1000.0),
                format!("{:.0}", state.load),
                format!("{:.2}", state.slip_ratio),
                format!("{:.1}", state.slip_angle.to_degrees()),
                format!("{:.0}", state.spin * 60.0 / std::f32::consts::TAU),
                if state.grounded { ground } else { "-" }.to_owned(),
                format!("{:.1}", state.wetness),
                format!(
                    "{}{}",
                    if state.locked { "locked " } else { "" },
                    if state.fitted { "" } else { "off" },
                ),
            ],
        );
    }
    end_table(ui);
    // A wheel that has gone through the ground (handoff VT1c).
    for (wheel, state) in def.wheels.nodes.iter().zip(&gear.wheels) {
        if state.under_ground >= 2.0 {
            ui.text_colored(
                [1.0, 0.25, 0.2, 1.0],
                format!(
                    "{}: wheel under ground for {:.0} s",
                    wheel.node, state.under_ground
                ),
            );
        }
    }
    // What the step cost, averaged since it was last shown.
    if cost.steps > 0 {
        ui.text(format!(
            "Vehicle step: {:.1} us a step for {} awake",
            cost.time.as_secs_f64() * 1e6 / f64::from(cost.steps),
            cost.vehicles / cost.steps,
        ));
        if cost.steps >= 60 {
            **cost = StepCost::default();
        }
    }
}

/// The engine's speed along a bar with its full-throttle torque under it,
/// and what the driveline is doing.
pub(super) fn powertrain(
    ui: &Ui,
    chassis: &Chassis,
    drivetrain: &Drivetrain,
    state: &EngineState,
    auto: bool,
    batteries: &[(String, Option<f32>)],
) {
    const COLUMNS: usize = 46;
    let motor = &chassis.powertrain.engine;
    let top = motor.limit_rpm + 0.5 * motor.limit_band_rpm;
    let at = |column: usize| top * (column as f32 + 0.5) / COLUMNS as f32;
    let curve: Vec<f32> = (0..COLUMNS)
        .map(|column| engine::full_torque(motor, at(column)))
        .collect();
    let peak = curve.iter().copied().fold(1.0, f32::max);
    let engine = match (state.running, state.cranking) {
        (true, _) => "running",
        (false, true) => "cranking",
        (false, false) if state.ignition => "stopped, key on",
        _ => "stopped",
    };
    ui.text(format!(
        "Engine {engine}   throttle {:.2}  load {:.2}  {:.0} N m of {:.0}",
        state.throttle,
        state.load,
        drivetrain.torques.engine,
        engine::full_torque(motor, state.rpm),
    ));
    // The two share a width, so that the engine's speed stands over the
    // torque it has there.
    let width = (ui.content_region_avail()[0] - 110.0).max(120.0);
    ProgressBar::new((state.rpm / top).clamp(0.0, 1.0))
        .size([width, 0.0])
        .overlay_text(format!("{:.0} rpm of {top:.0}", state.rpm))
        .build(ui);
    ui.same_line();
    ui.text("speed");
    ui.plot_lines("torque", &curve)
        .scale_min(0.0)
        .scale_max(peak)
        .graph_size([width, 48.0])
        .overlay_text(format!("full throttle, peak {peak:.0} N m"))
        .build();
    ui.text(format!(
        "Gear {} ({} range, {})  clutch {:.2} {}  slip {:.0} rpm  automatic clutch {}",
        state.gear.name(),
        if state.low_range { "low" } else { "high" },
        if state.four_wheel_drive { "4WD" } else { "2WD" },
        state.clutch,
        if drivetrain.clutch_locked {
            "home"
        } else {
            "slipping"
        },
        drivetrain.slip_rpm,
        on(auto),
    ));
    let torques = &drivetrain.torques;
    ui.text(format!(
        "Torque N m: engine {:.0}  clutch {:.0}  gearbox {:.0}  transfer {:.0}",
        torques.engine, torques.clutch, torques.gearbox, torques.transfer,
    ));
    let wheels: Vec<String> = torques
        .wheels
        .iter()
        .map(|torque| format!("{torque:.0}"))
        .collect();
    let axles: Vec<String> = torques
        .axles
        .iter()
        .enumerate()
        .map(|(at, torque)| format!("{} {torque:.0}", axle_group(torques.axles.len(), at)))
        .collect();
    ui.text(format!(
        "  {}  at the wheels {}",
        axles.join("  "),
        wheels.join("  "),
    ));
    ui.text(format!(
        "Fuel {:.1} + {:.1} l ({} tank, {:.1} l/h)  coolant {:.0} C",
        state.fuel[0],
        state.fuel[1],
        if state.tank == 0 { "left" } else { "right" },
        drivetrain.fuel_lph,
        state.temperature,
    ));
    ui.text(format!(
        "Oil {:.1} kgf/cm2  battery {:.0} % {:+.0} A",
        state.oil_pressure,
        state.battery * 100.0,
        state.amps,
    ));
    // The start (handoff VT1c): the key, what the starter has, how fast
    // it turns against the speed it fires at, and how long it has turned
    // against how long it must.
    let starting = drivetrain.starting;
    ui.text(format!(
        "Start: key {}  starter {:.2}{}  {:.0} rpm of {:.0} to fire  turned {:.1} s of {:.1}  bowl {:.0} ml",
        match (state.ignition, drivetrain.cranking) {
            (false, _) => "off",
            (true, false) => "on",
            (true, true) => "starting",
        },
        starting.starter,
        if state.ignition && state.battery <= 0.0 {
            " (no battery, or one of them missing)"
        } else {
            ""
        },
        state.rpm,
        motor.catch_rpm,
        starting.turned,
        starting.needed,
        drivetrain.bowl * 1000.0,
    ));
    let batteries: Vec<String> = batteries
        .iter()
        .map(|(name, condition)| match condition {
            Some(condition) => format!("{name} fitted ({condition:.0})"),
            None => format!("{name} OUT"),
        })
        .collect();
    ui.text(format!(
        "  batteries: {}  charge {:.0} %",
        batteries.join(", "),
        state.battery * 100.0
    ));
}

/// What the driver asks and what the cab is doing (handoff V5).
pub(super) fn driving(
    ui: &Ui,
    def: &VehicleDef,
    chassis: &Chassis,
    (controls, cab, gear): (&VehicleControls, &Cab, &RunningGear),
    (drivetrain, auto): (&Drivetrain, bool),
) {
    let centres = &def.rig.wheel_centres;
    let front = &chassis.axles[0];
    let wheelbase = chassis.wheelbase(centres);
    let track = (centres[front.right].x - centres[front.left].x).abs();
    let (front_grip, ..) = crate::vehicle::controls::standing(chassis, gear, front);
    let limit = hands::steer_limit(
        &chassis.steering,
        &chassis.controls.steering,
        (gear.speed, front_grip),
        wheelbase,
        track,
    );
    let inner = steering::wheel_angle(
        steering::curvature(&chassis.steering, limit, wheelbase, track),
        wheelbase,
        -0.5 * track,
    );
    // Locks a second: what a step of a second would turn it by.
    let rate = steering::turn_towards(&chassis.steering, 0.0, 1.0, gear.speed, 1.0).min(2.0);
    ui.text(format!(
        "Driver: throttle {:.2}  brake {:.2}  clutch {:.2}  steer asked {:.2} (is {:.2})",
        controls.throttle, controls.brake, controls.clutch, controls.steer, gear.steer,
    ));
    ui.text(format!(
        "  lever {}  key {:?}{}",
        controls.gear.name(),
        cab.key,
        if cab.knob.is_some() {
            "  shifter held"
        } else {
            ""
        },
    ));
    ui.text(format!(
        "Steering: limit {:.2} of lock ({:.1} deg inner wheel), {:.2} locks/s",
        limit,
        inner.to_degrees(),
        rate,
    ));
    ui.text(format!(
        "Automatic clutch {} ({:?})",
        on(auto),
        drivetrain.helper
    ));
    ui.text(format!(
        "Switches: handbrake {}  front axle {}  range {}  lights {}  wipers {} ({:.2})",
        on(controls.handbrake),
        if controls.front_drive { "in" } else { "free" },
        if controls.low_range { "low" } else { "high" },
        ["off", "dim", "bright"][usize::from(cab.head).min(2)],
        on(controls.wipers),
        cab.wiper_sweep,
    ));
    ui.text(format!(
        "  indicator {:?}{}  hazard {}  horn {}",
        controls.indicator,
        if cab.turn_lit.0 || cab.turn_lit.1 {
            " lit"
        } else {
            ""
        },
        on(controls.hazard),
        on(cab.horn),
    ));
    let electrics = &chassis.powertrain.electrics;
    ui.text(format!(
        "Tank {}  choke {:.1}  hand throttle {:.2}  lamps at {:.0} % of full",
        if controls.tank == 0 { "left" } else { "right" },
        controls.choke,
        controls.hand_throttle,
        cab.lamp_share * 100.0,
    ));
    // The cab's lamps follow the charge the supplies have.
    ui.text(format!(
        "Battery {:+.1} A, {:.1} Ah left",
        drivetrain.amps,
        electrics.battery_ah * cab.charge,
    ));
}

/// What the player's look rests on and what the key would do there.
pub(super) fn look(ui: &Ui, interact: &Interact) {
    let Some(target) = &interact.target else {
        ui.text("Look: nothing in reach");
        return;
    };
    ui.text(format!(
        "Look: {} ({}) at {:.2} m",
        target.name, target.kind, target.distance
    ));
    for (at, offer) in target.offers.iter().enumerate() {
        ui.text(format!(
            "{} {}{}",
            if at == interact.highlight { ">" } else { " " },
            offer.verb,
            offer
                .blocked
                .as_ref()
                .map_or(String::new(), |why| format!(" ({why})")),
        ));
    }
}
