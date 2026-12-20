/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Top-level app states.

use bevy::prelude::*;

use crate::world::terrain::Heightmap;

/// `Loading` lasts until the world exists; gameplay entities (player, props)
/// spawn on entering `InGame` so they can sample the terrain height.
#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Loading,
    InGame,
}

pub(super) fn build(app: &mut App) {
    app.init_state::<AppState>().add_systems(
        Update,
        finish_loading.run_if(in_state(AppState::Loading).and_then(resource_exists::<Heightmap>)),
    );
}

fn finish_loading(mut next: ResMut<NextState<AppState>>) {
    next.set(AppState::InGame);
}
