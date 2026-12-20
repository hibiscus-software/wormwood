/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cursor capture: left click grabs the mouse, Esc or focus loss releases it.

use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

/// Whether the cursor is currently captured for mouse look.
#[derive(Resource, Default, Debug)]
pub struct CursorGrab(pub bool);

pub(super) fn update_cursor_grab(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut grab: ResMut<CursorGrab>,
) {
    let (window, mut cursor) = window.into_inner();
    let wanted = if !window.focused || keys.just_pressed(KeyCode::Escape) {
        false
    } else if mouse.just_pressed(MouseButton::Left) {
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
