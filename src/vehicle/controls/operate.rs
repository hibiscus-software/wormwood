/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! One function for everything a switch or a lever does. A key press
//! (`super::drive`), the interact key on a control of the dashboard
//! (`player::interact::vehicles`) and the debug panel all come here, so
//! each does exactly what the others do and is refused for the same
//! reasons.

use bevy::prelude::*;

use super::{Control, Said};
use crate::vehicle::{
    EngineState, Panels, Vehicle, VehicleControls,
    definition::{Definitions, VehicleDef},
    dynamics::Turn,
};

/// A use of one of the controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operate {
    /// The ignition switch: on, or off if it is on. (The starter is the
    /// held key only.)
    Ignition,
    /// The light switch, a step on: off, dim, bright, off.
    Lights,
    /// The light switch to a state: 0 off, 1 dim, 2 bright.
    LightsTo(u8),
    Wipers,
    Hazard,
    /// The stalk to a side; to the side it is on already, off.
    Indicator(Turn),
    /// The fuel selector to a tank: 0 left, 1 right.
    Tank(usize),
    Handbrake,
    FrontAxle,
    Range,
    Choke,
    HandThrottle,
}

/// What the function looks at besides the controls.
pub struct Seen<'a> {
    pub def: &'a VehicleDef,
    pub state: &'a EngineState,
    pub panels: &'a Panels,
}

/// Does `what` to the controls. An error is why it was refused, to be
/// shown; what is handed back otherwise is to be told (`Said::tell`).
pub fn operate(
    what: Operate,
    controls: &mut VehicleControls,
    seen: &Seen,
) -> Result<Option<Said>, String> {
    let Some(chassis) = &seen.def.chassis else {
        return Err(String::new());
    };
    let data = &chassis.controls;
    let click = |control| Ok(Some(Said::Switch(control)));
    match what {
        Operate::Ignition => {
            if data.ignition.requires_key {
                return Err(data.ignition.no_key.clone());
            }
            if !controls.ignition
                && let Some(refusal) = key_blocked(seen)
            {
                return Err(refusal.to_owned());
            }
            controls.ignition = !controls.ignition;
            // The cab tells of the switch when it sees it turned.
            Ok(None)
        }
        Operate::Lights => {
            (controls.lights, controls.high_beam) = match (controls.lights, controls.high_beam) {
                (false, _) => (true, false),
                (true, false) => (true, true),
                (true, true) => (false, false),
            };
            click(Control::Lights)
        }
        Operate::LightsTo(state) => {
            let to = (state >= 1, state >= 2);
            if (controls.lights, controls.lights && controls.high_beam) == to {
                return Ok(None);
            }
            (controls.lights, controls.high_beam) = to;
            click(Control::Lights)
        }
        Operate::Wipers => {
            if !controls.wipers && wipers_blocked(seen) {
                return Err(data.wipers.refusal.clone());
            }
            controls.wipers = !controls.wipers;
            click(Control::Wipers)
        }
        Operate::Hazard => {
            controls.hazard = !controls.hazard;
            click(Control::Hazard)
        }
        Operate::Indicator(turn) => {
            controls.indicator = if controls.indicator == turn {
                Turn::Off
            } else {
                turn
            };
            click(Control::Indicator)
        }
        Operate::Tank(tank) => {
            if controls.tank == tank.min(1) {
                return Ok(None);
            }
            controls.tank = tank.min(1);
            click(Control::FuelSelector)
        }
        Operate::Handbrake => {
            controls.handbrake = !controls.handbrake;
            Ok(Some(if controls.handbrake {
                Said::HandbrakeSet
            } else {
                Said::HandbrakeReleased
            }))
        }
        Operate::FrontAxle => {
            // The front axle cannot be let go with low range in.
            if controls.front_drive && seen.state.low_range {
                return Err(data.front_needs_high.clone());
            }
            controls.front_drive = !controls.front_drive;
            Ok(Some(Said::Transfer {
                front_drive: controls.front_drive,
                low_range: controls.low_range,
            }))
        }
        Operate::Range => {
            let transfer = &chassis.powertrain.transfer;
            if seen.state.speed.abs() >= transfer.low_below {
                return Err(data.range_too_fast.clone());
            }
            if !controls.low_range && !(controls.front_drive && seen.state.four_wheel_drive) {
                return Err(data.range_needs_front.clone());
            }
            controls.low_range = !controls.low_range;
            Ok(Some(Said::Transfer {
                front_drive: controls.front_drive,
                low_range: controls.low_range,
            }))
        }
        Operate::Choke => {
            controls.choke = if controls.choke > 0.0 { 0.0 } else { 1.0 };
            click(Control::Choke)
        }
        Operate::HandThrottle => {
            controls.hand_throttle = if controls.hand_throttle > 0.0 {
                0.0
            } else {
                data.switches.hand_throttle_out
            };
            click(Control::HandThrottle)
        }
    }
}

/// The panel that stops the wipers is not shut.
pub fn wipers_blocked(seen: &Seen) -> bool {
    seen.def
        .rig
        .controls
        .as_ref()
        .and_then(|rig| rig.blocked_by)
        .is_some_and(|panel| seen.panels.fraction(panel) > 0.0)
}

/// Why the key does not turn on: a panel that must be shut is not.
pub fn key_blocked<'a>(seen: &Seen<'a>) -> Option<&'a str> {
    seen.def
        .rig
        .controls
        .as_ref()?
        .key_blocked
        .iter()
        .find(|(panel, _)| seen.panels.fraction(*panel) > 0.0)
        .map(|(_, refusal)| refusal.as_str())
}

/// [`operate`] on a vehicle in the world, its messages sent.
pub fn operate_in_world(world: &mut World, vehicle: Entity, what: Operate) -> Result<(), String> {
    let gone = String::new;
    let def = world.get::<Vehicle>(vehicle).ok_or_else(gone)?.def;
    let said = world.resource_scope(|world, defs: Mut<Definitions>| {
        let mut vehicle = world.get_entity_mut(vehicle).map_err(|_| gone())?;
        let state = *vehicle.get::<EngineState>().ok_or_else(gone)?;
        let panels = vehicle.get::<Panels>().ok_or_else(gone)?.clone();
        let mut controls = vehicle.get_mut::<VehicleControls>().ok_or_else(gone)?;
        let mut next = *controls;
        let seen = Seen {
            def: defs.get(def),
            state: &state,
            panels: &panels,
        };
        let said = operate(what, &mut next, &seen)?;
        if *controls != next {
            *controls = next;
        }
        Ok::<_, String>(said)
    })?;
    if let Some(said) = said {
        said.tell(vehicle, world);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    fn seen<'a>(state: &'a EngineState, panels: &'a Panels) -> Seen<'a> {
        Seen {
            def: jeep_def(),
            state,
            panels,
        }
    }

    #[test]
    fn the_light_switch_steps_round() {
        let (state, panels) = (EngineState::default(), Panels::closed(jeep_def()));
        let seen = seen(&state, &panels);
        let mut controls = VehicleControls::default();
        let mut states = Vec::new();
        for _ in 0..4 {
            let said = operate(Operate::Lights, &mut controls, &seen).unwrap();
            assert_eq!(said, Some(Said::Switch(Control::Lights)));
            states.push((controls.lights, controls.high_beam));
        }
        assert_eq!(
            states,
            [(true, false), (true, true), (false, false), (true, false)]
        );
        // To a state it is in already: nothing clicks.
        assert_eq!(
            operate(Operate::LightsTo(1), &mut controls, &seen),
            Ok(None)
        );
        operate(Operate::LightsTo(2), &mut controls, &seen).unwrap();
        assert!(controls.lights && controls.high_beam);
        operate(Operate::LightsTo(0), &mut controls, &seen).unwrap();
        assert!(!controls.lights && !controls.high_beam);
    }

    /// Low range is refused with the front axle free and on the move, and
    /// the front axle's lever with low range in; a refusal moves nothing.
    #[test]
    fn the_transfer_levers_are_refused_with_their_reasons() {
        let def = jeep_def();
        let data = &def.chassis.as_ref().unwrap().controls;
        let panels = Panels::closed(def);
        let mut state = EngineState::default();
        let mut controls = VehicleControls::default();
        let range = |controls: &mut VehicleControls, state: &EngineState| {
            operate(Operate::Range, controls, &seen(state, &panels))
        };
        assert_eq!(
            range(&mut controls, &state),
            Err(data.range_needs_front.clone())
        );
        assert!(!controls.low_range);
        // The front axle in: at 20 km/h still refused, standing not.
        operate(Operate::FrontAxle, &mut controls, &seen(&state, &panels)).unwrap();
        state.four_wheel_drive = true;
        state.speed = 20.0 / 3.6;
        assert_eq!(
            range(&mut controls, &state),
            Err(data.range_too_fast.clone())
        );
        state.speed = -20.0 / 3.6;
        assert!(range(&mut controls, &state).is_err());
        state.speed = 1.0;
        assert_eq!(
            range(&mut controls, &state),
            Ok(Some(Said::Transfer {
                front_drive: true,
                low_range: true
            }))
        );
        state.low_range = true;
        assert_eq!(
            operate(Operate::FrontAxle, &mut controls, &seen(&state, &panels)),
            Err(data.front_needs_high.clone())
        );
        assert!(controls.front_drive);
        // Back to high needs it slow too.
        state.speed = 6.0;
        assert!(range(&mut controls, &state).is_err());
        state.speed = 0.0;
        range(&mut controls, &state).unwrap();
        assert!(!controls.low_range);
    }

    #[test]
    fn the_wipers_are_refused_with_the_windshield_down() {
        let def = jeep_def();
        let state = EngineState::default();
        let mut panels = Panels::closed(def);
        let mut controls = VehicleControls::default();
        operate(Operate::Wipers, &mut controls, &seen(&state, &panels)).unwrap();
        assert!(controls.wipers);
        operate(Operate::Wipers, &mut controls, &seen(&state, &panels)).unwrap();
        let screen = def.panel("windshield").unwrap();
        panels.0[screen].set(true);
        panels.0[screen].step(0.1, 1.5);
        assert_eq!(
            operate(Operate::Wipers, &mut controls, &seen(&state, &panels)),
            Err("Windshield is down".to_owned())
        );
        assert!(!controls.wipers);
    }

    #[test]
    fn the_handbrake_the_stalk_and_the_knobs() {
        let (state, panels) = (EngineState::default(), Panels::closed(jeep_def()));
        let seen = seen(&state, &panels);
        let mut controls = VehicleControls::default();
        assert_eq!(
            operate(Operate::Handbrake, &mut controls, &seen),
            Ok(Some(Said::HandbrakeSet))
        );
        assert_eq!(
            operate(Operate::Handbrake, &mut controls, &seen),
            Ok(Some(Said::HandbrakeReleased))
        );
        operate(Operate::Indicator(Turn::Left), &mut controls, &seen).unwrap();
        assert_eq!(controls.indicator, Turn::Left);
        operate(Operate::Indicator(Turn::Right), &mut controls, &seen).unwrap();
        assert_eq!(controls.indicator, Turn::Right);
        operate(Operate::Indicator(Turn::Right), &mut controls, &seen).unwrap();
        assert_eq!(controls.indicator, Turn::Off);
        operate(Operate::Tank(1), &mut controls, &seen).unwrap();
        assert_eq!(controls.tank, 1);
        assert_eq!(operate(Operate::Tank(1), &mut controls, &seen), Ok(None));
        operate(Operate::Choke, &mut controls, &seen).unwrap();
        operate(Operate::HandThrottle, &mut controls, &seen).unwrap();
        assert_eq!(controls.choke, 1.0);
        assert!(controls.hand_throttle > 0.0);
        operate(Operate::Ignition, &mut controls, &seen).unwrap();
        assert!(controls.ignition);
    }
}
