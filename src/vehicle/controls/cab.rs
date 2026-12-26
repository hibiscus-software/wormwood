/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle's switches do, whoever moved them: the ignition switch
//! turns, the indicators flash and cancel, the wipers sweep and park, the
//! horn sounds, and every switch moves to where it is stored for its
//! state. Runs for every vehicle, driven or not: hazards left on flash on.
//!
//! [`Cab`] is what the handoffs that follow read: the wipers' phase for
//! the rain on the glass (V10), the lamps' states for whatever draws
//! them, and the messages of `super` for the sounds (V9).

use bevy::prelude::*;

use super::{
    HornStarted, HornStopped, IgnitionTurned, IndicatorTick, WiperPass,
    hands::{self, BrakeFoot, Canceller, Key, KeyHand, Line},
    stalk_way,
};
use crate::vehicle::{
    EngineState, Panels, PartsState, RunningGear, Vehicle, VehicleControls, VehiclePose,
    dash::DashTest,
    definition::powertrain::Gear,
    definition::{
        Definitions,
        controls::{Lamps, LitBy},
        powertrain::Lean,
    },
    dynamics::Turn,
};

/// A part is moved only for a change of more than this.
const FINE: f32 = 0.02;

/// Why the controls last refused something, for the HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub text: String,
    /// When it stops being shown, on the game's clock.
    pub until: f32,
}

/// The state of a vehicle's cab: what the switches have done.
#[derive(Component, Clone, Debug, Default)]
pub struct Cab {
    /// Where the gear lever's knob is held, while the shifter has it.
    pub knob: Option<Lean>,
    /// Where the hand on it has been dragged to, which the gate does not
    /// bound.
    pub grip: Option<Lean>,
    /// The gear whose slot the knob is stopped at the mouth of: asked
    /// for with the lever and refused by the gate, while it is held
    /// there.
    pub stopped: Option<Gear>,
    /// Seconds until the automatic gearbox may change again.
    pub(super) change_in: f32,
    /// Seconds a key has been held at a standstill that asks the
    /// automatic gearbox to turn the vehicle round.
    pub(super) turning_round: f32,
    /// The hand on the key.
    pub(super) hand: KeyHand,
    /// Where the ignition switch is.
    pub key: Key,
    pub(super) canceller: Canceller,
    /// The line the hands keep with no key held.
    pub(super) line: Line,
    /// The foot on the brake key.
    pub(super) foot: BrakeFoot,
    /// The throttle as the automatic gearbox takes it: where the pedal
    /// has been lately, so that a tapped key is a light foot and not a
    /// foot down and up again.
    pub(super) throttle_lately: f32,
    /// Seconds the indicators have flashed.
    flashing_for: Option<f32>,
    /// The indicator lamps that are lit now: left, right.
    pub turn_lit: (bool, bool),
    /// The wipers: how far through a sweep there and back (0 to 1, 0
    /// parked), where the arms are across it (0 parked, 1 the far end),
    /// and whether they are moving.
    pub wiper_phase: f32,
    pub wiper_sweep: f32,
    pub wipers_running: bool,
    /// The horn sounds.
    pub horn: bool,
    /// The share of their brightness the battery gives the lamps, and
    /// the battery's charge, 0 to 1.
    pub lamp_share: f32,
    pub charge: f32,
    /// The headlamps: 0 out, 1 dim, 2 bright. The tail lamps: 0 out, 1
    /// lit, 2 braking.
    pub head: u8,
    pub tail: u8,
    /// The reversing lamps, the fog lamps and the spot lamps are lit
    /// (handoff VT1b): what lights the last two is the data's
    /// (`controls.lamps.fog`, `.spot`).
    pub reverse: bool,
    pub fog: bool,
    pub spot: bool,
    /// The last refusal.
    pub refused: Option<Refused>,
    /// The refusal is a hint that is said while it holds.
    hinting: bool,
    /// Where each switch, the stalk and the wiper arms are shown.
    shown: Vec<f32>,
}

impl Cab {
    /// Says something for as long as it is said again every frame, and
    /// a moment longer: why the engine has not started yet.
    pub fn hint(&mut self, text: String, now: f32) {
        if !text.is_empty() {
            self.refused = Some(Refused {
                text,
                until: now + 0.3,
            });
            self.hinting = true;
        }
    }

    /// Ends what [`Cab::hint`] was saying.
    pub fn unhint(&mut self) {
        if std::mem::take(&mut self.hinting) {
            self.refused = None;
        }
    }

    pub fn refuse(&mut self, text: String, now: f32) {
        if !text.is_empty() {
            self.hinting = false;
            self.refused = Some(Refused {
                text,
                until: now + 2.0,
            });
        }
    }
}

impl Cab {
    /// Whether what lights a lamp is on now, by the lamps' states as
    /// they stand. Nothing is lit without the battery.
    pub fn lit_by(&self, by: LitBy) -> bool {
        self.lamp_share > 0.0
            && match by {
                LitBy::Lights => self.head > 0,
                LitBy::Bright => self.head > 1,
                LitBy::Brake => self.tail == 2,
                LitBy::Reverse => self.reverse,
                LitBy::Fog => self.fog,
                LitBy::Spot => self.spot,
                LitBy::Nothing => false,
            }
    }

    /// Lights the fog and the spot lamps by what the data names for
    /// each. After the other lamps: they may be lit by any of them.
    pub fn light_the_rest(&mut self, fog: LitBy, spot: LitBy) {
        (self.fog, self.spot) = (false, false);
        self.fog = self.lit_by(fog);
        self.spot = self.lit_by(spot);
    }
}

/// The share of their brightness the lamps have from the battery.
pub fn lamp_share(lamps: &Lamps, battery: Option<f32>) -> f32 {
    let Some(charge) = battery else {
        return 0.0;
    };
    let (out, full) = lamps.charge;
    let share = ((charge - out) / (full - out).max(1e-3)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

type Cabs<'a> = (
    Entity,
    &'a Vehicle,
    &'a mut VehicleControls,
    &'a EngineState,
    &'a PartsState,
    &'a RunningGear,
    &'a Panels,
    &'a mut Cab,
    &'a mut VehiclePose,
);

type Told<'w> = (
    MessageWriter<'w, IgnitionTurned>,
    MessageWriter<'w, IndicatorTick>,
    MessageWriter<'w, WiperPass>,
    MessageWriter<'w, HornStarted>,
    MessageWriter<'w, HornStopped>,
);

pub(super) fn run(
    time: Res<Time>,
    defs: Res<Definitions>,
    test: Res<DashTest>,
    mut vehicles: Query<Cabs>,
    (mut turned, mut tick, mut pass, mut horn_on, mut horn_off): Told,
) {
    let dt = time.delta_secs();
    for (vehicle, kind, mut controls, state, supplies, gear, panels, mut cab, mut pose) in
        &mut vehicles
    {
        let def = defs.get(kind.def);
        let (Some(chassis), Some(rig)) = (&def.chassis, &def.rig.controls) else {
            continue;
        };
        let data = &chassis.controls;
        let cab = &mut *cab;

        // The ignition switch.
        let key = hands::key_position(controls.ignition, controls.starter);
        if cab.key != key {
            cab.key = key;
            turned.write(IgnitionTurned { vehicle, to: key });
        }

        // The lamps.
        cab.lamp_share = lamp_share(&data.lamps, supplies.battery);
        cab.charge = supplies.battery.unwrap_or(0.0);
        let alive = cab.lamp_share > 0.0;
        cab.head = match (controls.lights && alive, controls.high_beam) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        };
        cab.tail = if !alive {
            0
        } else if controls.brake > data.lamps.brake_above {
            2
        } else {
            u8::from(controls.lights)
        };
        cab.reverse = alive && state.ignition && state.gear == Gear::Reverse;
        cab.light_the_rest(data.lamps.fog, data.lamps.spot);

        // The indicators: cancelled by the wheel, flashing with the key
        // on; the hazard switch flashes both without it.
        let stalk = cab
            .canceller
            .step(&data.indicators, controls.indicator, gear.steer);
        if controls.indicator != stalk {
            controls.indicator = stalk;
        }
        let sides = if controls.hazard {
            (true, true)
        } else if state.ignition {
            (stalk == Turn::Left, stalk == Turn::Right)
        } else {
            (false, false)
        };
        let lit = if alive && (sides.0 || sides.1) {
            let since = cab.flashing_for.map_or(0.0, |since| since + dt);
            cab.flashing_for = Some(since);
            hands::flashing(since, data.indicators.hz)
        } else {
            cab.flashing_for = None;
            false
        };
        let turn_lit = (sides.0 && lit, sides.1 && lit);
        if (cab.turn_lit.0 || cab.turn_lit.1) != lit {
            tick.write(IndicatorTick { vehicle, lit });
        }
        cab.turn_lit = turn_lit;

        // The wipers: they sweep with the key on and finish the sweep
        // they are in when switched off. Folding the windshield switches
        // them off.
        let blocked = rig
            .blocked_by
            .is_some_and(|panel| panels.fraction(panel) > 0.0);
        if controls.wipers && blocked {
            controls.wipers = false;
        }
        let wanted = controls.wipers && state.ignition && alive;
        if wanted || cab.wiper_phase > 0.0 {
            let before = cab.wiper_phase;
            let mut phase = before + dt * data.wipers.per_minute / 60.0;
            if before < 0.5 && phase >= 0.5 {
                pass.write(WiperPass {
                    vehicle,
                    parked: false,
                });
            }
            if phase >= 1.0 {
                pass.write(WiperPass {
                    vehicle,
                    parked: true,
                });
                phase = if wanted { phase - 1.0 } else { 0.0 };
            }
            cab.wiper_phase = phase;
        }
        cab.wipers_running = cab.wiper_phase > 0.0;
        cab.wiper_sweep = hands::wiper_sweep(cab.wiper_phase);

        // The horn.
        let horn = controls.horn && cab.lamp_share > 0.0;
        if cab.horn != horn {
            cab.horn = horn;
            if horn {
                horn_on.write(HornStarted { vehicle });
            } else {
                horn_off.write(HornStopped { vehicle });
            }
        }

        // Every switch to where it is stored for its state.
        let switches = &data.switches;
        let states = [
            key as usize,
            match (controls.lights, controls.high_beam) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => 2,
            },
            usize::from(controls.wipers),
            usize::from(controls.hazard),
            controls.tank.min(chassis.powertrain.tanks - 1),
            usize::from(controls.choke > 0.0),
            usize::from(controls.hand_throttle > 0.0),
            usize::from(controls.horn),
        ];
        let moved = switches
            .all()
            .into_iter()
            .zip(states)
            .zip(rig.switches)
            .filter_map(|((switch, state), part)| Some((switch?, state, part?)))
            .map(|(switch, state, part)| {
                let span = switch
                    .poses
                    .iter()
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), &pose| {
                        (low.min(pose), high.max(pose))
                    });
                (part, switch.poses[state], span.1 - span.0)
            })
            .chain(std::iter::once((
                rig.stalk,
                data.indicators.stalk_angle * stalk_way(stalk),
                2.0 * data.indicators.stalk_angle.abs(),
            )));
        // With the dashboard left alone the parts are the panel's to
        // pose: that is how the stored poses are found.
        let posed = *test != DashTest::Free;
        let first = cab.shown.is_empty();
        for (at, (part, wanted, span)) in moved.enumerate() {
            if first {
                cab.shown.push(wanted);
            }
            let shown = &mut cab.shown[at];
            let step = span.abs().max(1e-3) * dt / switches.seconds;
            *shown += (wanted - *shown).clamp(-step, step);
            if posed && (pose.parts[part] - *shown).abs() > FINE {
                pose.set_part(def, part, *shown);
            }
        }
        for (&part, (_, parked, far)) in rig.wipers.iter().zip(&data.wipers.arms) {
            let angle = parked + (far - parked) * cab.wiper_sweep;
            if posed && (pose.parts[part] - angle).abs() > FINE {
                pose.set_part(def, part, angle);
            }
        }
        if cab
            .refused
            .as_ref()
            .is_some_and(|refused| time.elapsed_secs() > refused.until)
        {
            cab.refused = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    /// The lamps are full above a quarter charge, dim below it and out
    /// near flat; without a battery they are out.
    #[test]
    fn a_flat_battery_dims_the_lamps_and_then_kills_them() {
        let lamps = &jeep_def().chassis.as_ref().unwrap().controls.lamps;
        let at = |charge: f32| lamp_share(lamps, Some(charge));
        assert_eq!(at(1.0), 1.0);
        assert_eq!(at(0.25), 1.0);
        assert!(at(0.15) < 1.0 && at(0.15) > at(0.08));
        assert!(at(0.08) > 0.0);
        assert_eq!(at(0.03), 0.0);
        assert_eq!(at(0.0), 0.0);
        assert_eq!(lamp_share(lamps, None), 0.0);
    }
}
