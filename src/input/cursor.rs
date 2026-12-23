/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cursor capture: left click grabs the mouse; focus loss, the pause menu
//! (Esc) or a screen that needs the pointer releases it, and leaving the
//! menu or the screen grabs it again. It is free until play begins, and
//! grabbed as the loading screen lifts.

use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use super::actions::PointerFree;
use crate::app::{PauseState, Play};

/// Set by a tool that runs the game with nobody at it (`debug::capture`,
/// `debug::calibrate`): the mouse is the desk's, and is never grabbed.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unattended(pub bool);

/// Whether the cursor is currently captured for mouse look.
#[derive(Resource, Default, Debug)]
pub struct CursorGrab(pub bool);

pub(super) fn update_cursor_grab(
    mouse: Res<ButtonInput<MouseButton>>,
    play: Play,
    mut resumed: MessageReader<StateTransitionEvent<PauseState>>,
    window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut grab: ResMut<CursorGrab>,
    (pointer, unattended): (Res<PointerFree>, Res<Unattended>),
    mut was_free: Local<bool>,
) {
    let (window, mut cursor) = window.into_inner();
    let paused = !play.running();
    // From the pause menu, or from the loading screen.
    let just_resumed = resumed.read().any(|transition| {
        transition.exited != transition.entered && transition.entered == Some(PauseState::Running)
    });
    let handed_back = *was_free && !pointer.0;
    *was_free = pointer.0;
    let wanted = if !window.focused || paused || pointer.0 || unattended.0 {
        false
    } else if just_resumed || handed_back || mouse.just_pressed(MouseButton::Left) {
        true
    } else {
        grab.0
    };
    if wanted == grab.0 {
        return;
    }
    grab.0 = wanted;
    cursor.visible = !wanted;
    cursor.grab_mode = if wanted {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
}
