/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! In-game HUD: the status block (top left), the compass (top centre), the
//! minimap (top right) and the weapon block (bottom right).
//! Style rules live in `docs/ui/HUD_STYLE.md`. Each element reads one
//! resource; [`feed`] is the only place that looks at the camera, the
//! clock and the weather to keep those current.

pub mod compass;
mod feed;
mod map_sheet;
pub mod minimap;
pub mod status;
pub mod weapon;

use bevy::prelude::*;

use crate::app::AppState;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            compass::CompassPlugin,
            status::StatusPlugin,
            minimap::MinimapPlugin,
            weapon::WeaponPlugin,
        ))
        .add_systems(Update, show_in_game);
        feed::build(app);
    }
}

/// Z layer for HUD roots; leave room above it for menus.
pub const HUD_Z: i32 = 10;

/// Root node of a HUD element.
#[derive(Component)]
pub struct HudRoot;

/// The HUD is shown in game only, not while the world loads.
fn show_in_game(state: Res<State<AppState>>, mut roots: Query<&mut Visibility, With<HudRoot>>) {
    let shown = if *state.get() == AppState::InGame {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut roots {
        visibility.set_if_neq(shown);
    }
}
