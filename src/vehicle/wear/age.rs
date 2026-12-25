/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Ageing by a scripted drive: the same step as the game's
//! (`step::tick`), fed what a drive of so many seconds on mixed roads
//! asks of the jeep instead of what the physics says. It is what the
//! checks run for hours of game time in a moment, and what the debug
//! panel's "age" does.

use super::{
    super::{Parts, definition::VehicleDef},
    Event,
    step::{Rolled, Sample, WearRun, tick},
};
use crate::world::terrain::Surface;

/// A stretch of a drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub seconds: f32,
    pub kmh: f32,
    pub rpm: f32,
    /// The throttle, and the engine's power as a share of its peak.
    pub load: f32,
    pub power: f32,
    pub surface: Surface,
}

/// Mixed roads: a gravel track, the tarmac road, a field, and a stop
/// with the engine idling. 39 km/h on average.
pub const MIXED: [Leg; 4] = [
    Leg {
        seconds: 240.0,
        kmh: 35.0,
        rpm: 2000.0,
        load: 0.4,
        power: 0.25,
        surface: Surface::Gravel,
    },
    Leg {
        seconds: 300.0,
        kmh: 60.0,
        rpm: 2500.0,
        load: 0.5,
        power: 0.4,
        surface: Surface::Tarmac,
    },
    Leg {
        seconds: 120.0,
        kmh: 20.0,
        rpm: 2000.0,
        load: 0.5,
        power: 0.3,
        surface: Surface::Grass,
    },
    Leg {
        seconds: 60.0,
        kmh: 0.0,
        rpm: 700.0,
        load: 0.1,
        power: 0.02,
        surface: Surface::Gravel,
    },
];

/// What the weather and the driver's hand are meanwhile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Day {
    pub air_c: f32,
    pub choke: f32,
}

/// What a leg asks of the jeep.
pub fn sample(leg: &Leg, day: &Day, wheels: usize) -> Sample {
    let speed = leg.kmh / 3.6;
    Sample {
        running: true,
        starter: false,
        rpm: leg.rpm,
        load: leg.load,
        power: leg.power,
        speed,
        choke: day.choke,
        air_c: day.air_c,
        hood_open: false,
        slope: 0.0,
        tank: 0,
        turns: 0,
        wheels: vec![
            Rolled {
                speed,
                slip: 0.02,
                surface: Some(leg.surface),
                knock: 0.0,
            };
            wheels
        ],
    }
}

/// Drives `legs` round and round for `seconds`, in steps of `step_s`.
/// Hands back the kilometres covered.
#[allow(clippy::too_many_arguments)]
pub fn drive(
    def: &VehicleDef,
    parts: &mut Parts,
    run: &mut WearRun,
    temperature: &mut f32,
    legs: &[Leg],
    day: &Day,
    (seconds, step_s): (f32, f32),
    events: &mut Vec<Event>,
) -> f32 {
    let wheels = def.wheels.nodes.len();
    let round: f32 = legs.iter().map(|leg| leg.seconds).sum();
    if round <= 0.0 || step_s <= 0.0 {
        return 0.0;
    }
    let (mut gone, mut km) = (0.0, 0.0);
    while gone < seconds {
        let dt = step_s.min(seconds - gone);
        let mut into = gone % round;
        let leg = legs
            .iter()
            .find(|leg| {
                let here = into < leg.seconds;
                if !here {
                    into -= leg.seconds;
                }
                here
            })
            .unwrap_or(&legs[0]);
        tick(
            def,
            parts,
            run,
            temperature,
            &sample(leg, day, wheels),
            dt,
            events,
        );
        km += leg.kmh * dt / 3600.0;
        gone += dt;
    }
    km
}
