/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Key bindings and the per-frame action state derived from them.

use bevy::{input::mouse::AccumulatedMouseMotion, prelude::*};

use super::cursor::CursorGrab;

/// Which physical keys drive which actions.
#[derive(Resource, Clone, Debug)]
pub struct KeyBindings {
    pub forward: KeyCode,
    pub back: KeyCode,
    pub left: KeyCode,
    pub right: KeyCode,
    pub sprint: KeyCode,
    pub jump: KeyCode,
    pub descend: KeyCode,
    pub toggle_free_fly: KeyCode,
    pub toggle_physics_debug: KeyCode,
    pub toggle_overlay: KeyCode,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            forward: KeyCode::KeyW,
            back: KeyCode::KeyS,
            left: KeyCode::KeyA,
            right: KeyCode::KeyD,
            sprint: KeyCode::ShiftLeft,
            jump: KeyCode::Space,
            descend: KeyCode::ControlLeft,
            toggle_free_fly: KeyCode::F1,
            toggle_physics_debug: KeyCode::F2,
            toggle_overlay: KeyCode::F3,
        }
    }
}

/// Action state for the current frame. Updated in `PreUpdate`.
#[derive(Resource, Default, Debug)]
pub struct Actions {
    /// Movement intent: `x` is right, `y` is forward. Length at most 1.
    pub movement: Vec2,
    /// Mouse motion in pixels this frame. Zero while the cursor is free.
    pub look: Vec2,
    pub sprint: bool,
    /// Jump (or free-fly up) is held.
    pub jump_held: bool,
    /// Elapsed time (seconds) of the most recent jump press, for buffering.
    /// The fixed-step controller clears it once the jump is used.
    pub jump_pressed_at: Option<f64>,
    /// Free-fly down is held.
    pub descend: bool,
    pub toggle_free_fly: bool,
    pub toggle_physics_debug: bool,
    pub toggle_overlay: bool,
}

pub(super) fn collect_actions(
    keys: Res<ButtonInput<KeyCode>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    bindings: Res<KeyBindings>,
    grab: Res<CursorGrab>,
    time: Res<Time>,
    mut actions: ResMut<Actions>,
) {
    let axis = |positive: KeyCode, negative: KeyCode| {
        keys.pressed(positive) as i8 as f32 - keys.pressed(negative) as i8 as f32
    };
    actions.movement = Vec2::new(
        axis(bindings.right, bindings.left),
        axis(bindings.forward, bindings.back),
    )
    .clamp_length_max(1.0);
    actions.look = if grab.0 {
        mouse_motion.delta
    } else {
        Vec2::ZERO
    };
    actions.sprint = keys.pressed(bindings.sprint);
    actions.jump_held = keys.pressed(bindings.jump);
    if keys.just_pressed(bindings.jump) {
        actions.jump_pressed_at = Some(time.elapsed_secs_f64());
    }
    actions.descend = keys.pressed(bindings.descend);
    actions.toggle_free_fly = keys.just_pressed(bindings.toggle_free_fly);
    actions.toggle_physics_debug = keys.just_pressed(bindings.toggle_physics_debug);
    actions.toggle_overlay = keys.just_pressed(bindings.toggle_overlay);
}
