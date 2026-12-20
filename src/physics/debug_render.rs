/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Physics debug rendering (collider outlines, contacts), off by default.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::input::Actions;

pub(super) fn build(app: &mut App) {
    // `PhysicsDebugPlugin` registered its gizmo group during `add_plugins`.
    app.world_mut()
        .resource_mut::<GizmoConfigStore>()
        .config_mut::<PhysicsGizmos>()
        .0
        .enabled = false;
    app.add_systems(Update, toggle_debug_render);
}

fn toggle_debug_render(actions: Res<Actions>, mut store: ResMut<GizmoConfigStore>) {
    if actions.toggle_physics_debug {
        let config = store.config_mut::<PhysicsGizmos>().0;
        config.enabled = !config.enabled;
        info!("physics debug render: {}", config.enabled);
    }
}
