/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Driving by hand (handoff V5): the keys of whoever is at the wheel
//! become the pedals, the wheel, the gear lever and the switches of
//! [`VehicleControls`], and the cab answers: switches move, lamps light,
//! indicators flash, wipers sweep.
//!
//! - `hands`: pedals, steering by keys, the key and the indicator, as
//!   functions of numbers.
//! - `gate`: the gear lever's gate.
//! - `operate`: one function for each thing a switch or a lever does; a
//!   key and the interact key both go through it.
//! - `drive`: the keys of whoever is [`AtTheWheel`], every frame.
//! - `cab`: what the switches then do, for every vehicle.
//! - `lamps`: the lights in the world and the lenses that glow.
//!
//! Nothing here knows the player: the player's seat says which vehicle it
//! drives (`AtTheWheel::seated`), and the debug drive says which one it
//! drives when nobody does (`AtTheWheel::debug`). What comes out, for the
//! handoffs that follow, is [`Cab`] and the messages below.

pub mod auto;
pub mod cab;
mod drive;
pub mod gate;
pub mod hands;
mod lamps;
pub mod operate;

use bevy::prelude::*;

use super::{dynamics::Turn, lod::LevelSystems};

pub use cab::Cab;
pub(crate) use drive::standing;
pub use hands::Key;
pub use operate::{Operate, operate_in_world};

/// Which vehicle the keys drive.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AtTheWheel {
    /// The vehicle the player sits in the driving seat of.
    pub seated: Option<Entity>,
    /// The vehicle the debug drive has, while nobody is in its driving
    /// seat.
    pub debug: Option<Entity>,
    /// A film's script holds the controls itself (`drive`, `set`): the
    /// keys drive nothing.
    pub scripted: bool,
}

impl AtTheWheel {
    pub fn vehicle(&self) -> Option<Entity> {
        if self.scripted {
            return None;
        }
        self.seated.or(self.debug)
    }
}

/// A switch or a lever that clicks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Lights,
    Wipers,
    Hazard,
    Indicator,
    FuelSelector,
    Choke,
    HandThrottle,
}

/// The horn began to sound.
#[derive(Message, Clone, Copy, Debug)]
pub struct HornStarted {
    pub vehicle: Entity,
}

/// The horn stopped.
#[derive(Message, Clone, Copy, Debug)]
pub struct HornStopped {
    pub vehicle: Entity,
}

/// A switch was moved.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchClicked {
    pub vehicle: Entity,
    pub control: Control,
}

/// The indicators' relay clicked: the lamps went on or off.
#[derive(Message, Clone, Copy, Debug)]
pub struct IndicatorTick {
    pub vehicle: Entity,
    pub lit: bool,
}

/// The wipers reached an end of their sweep.
#[derive(Message, Clone, Copy, Debug)]
pub struct WiperPass {
    pub vehicle: Entity,
    /// At the parked end.
    pub parked: bool,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandbrakeSet {
    pub vehicle: Entity,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandbrakeReleased {
    pub vehicle: Entity,
}

/// The ignition switch was turned.
#[derive(Message, Clone, Copy, Debug)]
pub struct IgnitionTurned {
    pub vehicle: Entity,
    pub to: Key,
}

/// A lever of the transfer case was moved.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransferShifted {
    pub vehicle: Entity,
    pub front_drive: bool,
    pub low_range: bool,
}

/// What a use of the controls has to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Switch(Control),
    HandbrakeSet,
    HandbrakeReleased,
    Transfer { front_drive: bool, low_range: bool },
}

impl Said {
    /// Sends it as its message.
    pub fn tell(self, vehicle: Entity, world: &mut World) {
        match self {
            Said::Switch(control) => {
                world.write_message(SwitchClicked { vehicle, control });
            }
            Said::HandbrakeSet => {
                world.write_message(HandbrakeSet { vehicle });
            }
            Said::HandbrakeReleased => {
                world.write_message(HandbrakeReleased { vehicle });
            }
            Said::Transfer {
                front_drive,
                low_range,
            } => {
                world.write_message(TransferShifted {
                    vehicle,
                    front_drive,
                    low_range,
                });
            }
        }
    }
}

/// The systems that read the keys, before the cab answers.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DriveSystems;

pub(super) fn build(app: &mut App) {
    app.init_resource::<AtTheWheel>()
        .add_message::<HornStarted>()
        .add_message::<HornStopped>()
        .add_message::<SwitchClicked>()
        .add_message::<IndicatorTick>()
        .add_message::<WiperPass>()
        .add_message::<HandbrakeSet>()
        .add_message::<HandbrakeReleased>()
        .add_message::<IgnitionTurned>()
        .add_message::<TransferShifted>()
        .add_systems(
            Update,
            (
                drive::drive.in_set(DriveSystems),
                cab::run.after(DriveSystems).before(LevelSystems),
            ),
        );
    lamps::build(app);
}

/// The driver's keys alone, for tests that drive by them: no lamps, no
/// cab.
#[cfg(test)]
pub(crate) fn build_keys(app: &mut App) {
    app.init_resource::<AtTheWheel>()
        .init_resource::<crate::input::Driving>()
        .add_message::<SwitchClicked>()
        .add_message::<HandbrakeSet>()
        .add_message::<HandbrakeReleased>()
        .add_message::<TransferShifted>()
        .add_systems(Update, drive::drive.in_set(DriveSystems));
}

/// The stalk's way for a turn: 1 left, -1 right.
pub(crate) fn stalk_way(turn: Turn) -> f32 {
    match turn {
        Turn::Off => 0.0,
        Turn::Left => 1.0,
        Turn::Right => -1.0,
    }
}
