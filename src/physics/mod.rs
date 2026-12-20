/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Avian setup: plugins, gravity, fixed timestep and collision layers.

mod debug_render;
mod layers;

use avian3d::prelude::*;
use bevy::prelude::*;

#[expect(unused_imports, reason = "used once terrain and player land")]
pub use layers::GameLayer;

/// Standard gravity in m/s².
pub const GRAVITY: f32 = 9.81;

/// Fixed simulation rate. Physics and the character controller step at this
/// rate; rendering interpolates between steps.
pub const FIXED_HZ: f64 = 60.0;

pub struct PhysicsSetupPlugin;

impl Plugin for PhysicsSetupPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((PhysicsPlugins::default(), PhysicsDebugPlugin))
            .insert_resource(Gravity(Vec3::NEG_Y * GRAVITY))
            .insert_resource(Time::<Fixed>::from_hz(FIXED_HZ));

        debug_render::build(app);
    }
}
