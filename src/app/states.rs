/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Top-level app states, and when the game is being played.
//!
//! A launch goes: `AppState::Loading` (the world is generated and the
//! player's body measured, behind the boot field), then
//! `AppState::InGame` with `PauseState::Entering` (the world is spawned
//! and drawn behind the loading screen while its files load), then
//! `PauseState::Running` (play). Nothing is saved yet, so there is no
//! menu before it. See docs/decisions/0025-menus-loading-presence.md.

use bevy::{ecs::system::SystemParam, prelude::*};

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

/// Whether the game is being played. Exists only in game.
///
/// Play runs in `Running` alone. In the other two `Time<Virtual>` stands
/// still (physics, movement, the weather), the world clock stops, player
/// input is ignored, the HUD is hidden and the cursor is free.
#[derive(SubStates, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[source(AppState = AppState::InGame)]
pub enum PauseState {
    /// The world is there but still loading behind the loading screen
    /// (`ui::menus::loading`), which ends this state. Nothing is heard.
    #[default]
    Entering,
    Running,
    /// The pause menu is open.
    Paused,
}

/// Where the game stands, for systems that behave differently in play.
#[derive(SystemParam)]
pub struct Play<'w> {
    app: Option<Res<'w, State<AppState>>>,
    pause: Option<Res<'w, State<PauseState>>>,
}

impl Play<'_> {
    /// True while the game is played: in the world, the loading screen
    /// gone, the pause menu shut. Also true where there are no states at
    /// all (a headless test).
    pub fn running(&self) -> bool {
        running(
            self.app.as_deref().map(State::get),
            self.pause.as_deref().map(State::get),
        )
    }

    /// True once play has begun, paused or not: the loading screen has
    /// lifted.
    pub fn begun(&self) -> bool {
        begun(self.pause.as_deref().map(State::get))
    }
}

fn running(app: Option<&AppState>, pause: Option<&PauseState>) -> bool {
    match (app, pause) {
        (None, _) => true,
        (Some(_), pause) => pause == Some(&PauseState::Running),
    }
}

fn begun(pause: Option<&PauseState>) -> bool {
    pause.is_some_and(|pause| *pause != PauseState::Entering)
}

pub(super) fn build(app: &mut App) {
    app.init_state::<AppState>()
        .add_sub_state::<PauseState>()
        .add_systems(Startup, freeze_time)
        .add_systems(OnEnter(PauseState::Running), resume_time)
        .add_systems(OnExit(PauseState::Running), freeze_time)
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

/// Nothing moves until play begins, and nothing while it is paused.
fn freeze_time(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

fn resume_time(mut time: ResMut<Time<Virtual>>) {
    time.unpause();
}

/// True while the game is played ([`Play::running`]).
pub fn not_paused(play: Play) -> bool {
    play.running()
}

/// True once play has begun ([`Play::begun`]).
pub fn play_begun(play: Play) -> bool {
    play.begun()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_runs_only_in_the_world_with_no_screen_over_it() {
        use {AppState::*, PauseState::*};
        // A headless test has no states: its systems run.
        assert!(running(None, None));
        // The boot: the world is not there yet.
        assert!(!running(Some(&Loading), None));
        assert!(!running(Some(&InGame), Some(&Entering)));
        assert!(running(Some(&InGame), Some(&Running)));
        assert!(!running(Some(&InGame), Some(&Paused)));
    }

    #[test]
    fn play_has_begun_once_the_loading_screen_lifts() {
        use PauseState::*;
        assert!(!begun(None));
        assert!(!begun(Some(&Entering)));
        assert!(begun(Some(&Running)));
        assert!(begun(Some(&Paused)));
    }
}
