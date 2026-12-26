/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Using a vehicle by hand (handoff V4): the panels that open and close
//! (`panels`), who sits where and what they weigh (`seats`), and what a
//! look rests on and is offered (`target`). All of it is read from the
//! vehicle's data file; nothing here names a part of a UAZ, and nothing
//! here knows the player. See `docs/decisions/0029-interaction-seats.md`.

pub mod panels;
#[cfg(test)]
mod play;
pub mod seats;
pub mod target;

use bevy::prelude::*;

use super::{Vehicle, definition::Definitions, lod::LevelSystems};

pub use panels::{PanelClosed, PanelOpened, Panels};
pub use seats::{Occupants, seat_frame};
pub use target::{Deed, Found, Look, WAY_IN, offered, resolve};

/// Moving the panels, before the pose is written to the scenes.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelSystems;

pub(super) fn build(app: &mut App) {
    app.add_message::<PanelOpened>()
        .add_message::<PanelClosed>()
        .add_observer(add_access)
        .add_systems(
            Update,
            (
                panels::move_panels
                    .in_set(PanelSystems)
                    .before(LevelSystems),
                panels::hold_clips.after(LevelSystems),
                seats::carry,
            ),
        );
}

/// Gives a new vehicle its panels, all closed, and its seats, all empty.
fn add_access(
    add: On<Add<Vehicle>>,
    mut commands: Commands,
    defs: Res<Definitions>,
    vehicles: Query<&Vehicle>,
) {
    let Ok(vehicle) = vehicles.get(add.entity) else {
        return;
    };
    let def = defs.get(vehicle.def);
    commands
        .entity(add.entity)
        .insert((Panels::closed(def), Occupants::empty(def)));
}
