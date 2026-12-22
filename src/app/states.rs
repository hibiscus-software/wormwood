/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Top-level app states.

use bevy::prelude::*;

use crate::{player, world::terrain::Heightmap};

/// `Loading` lasts until the world exists and the player's body has been
/// measured; gameplay entities (player, props) spawn on entering `InGame`
/// so they can sample the terrain height, and the player its own size.
#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Loading,
    InGame,
}

/// Whether play is paused (the pause menu is open). Exists only in game.
/// While paused, `Time<Virtual>` stands still (physics, movement), the
/// world clock stops, player input is ignored and the cursor is free.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(AppState = AppState::InGame)]
pub enum PauseState {
    #[default]
    Running,
    Paused,
}

pub(super) fn build(app: &mut App) {
    app.init_state::<AppState>()
        .add_sub_state::<PauseState>()
        .add_systems(OnEnter(PauseState::Paused), freeze_time)
        .add_systems(OnExit(PauseState::Paused), resume_time)
        .add_systems(
            Update,
            finish_loading
                .run_if(in_state(AppState::Loading))
                .run_if(resource_exists::<Heightmap>)
                .run_if(player::measured),
        );
}

fn finish_loading(mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::InGame);
}

fn freeze_time(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

fn resume_time(mut time: ResMut<Time<Virtual>>) {
    time.unpause();
}

/// True unless the pause menu is open.
pub fn not_paused(state: Option<Res<State<PauseState>>>) -> bool {
    state.is_none_or(|state| *state.get() == PauseState::Running)
}
