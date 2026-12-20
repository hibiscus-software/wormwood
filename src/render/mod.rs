/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Camera render configuration and post-processing. All camera render
//! settings live here; other modules only spawn a [`MainCamera`].

mod camera;
mod lighting;

use bevy::prelude::*;

/// Marks the camera that renders the game view. Render configuration (HDR,
/// tonemapping, anti-aliasing, bloom) is attached to it by this module.
#[derive(Component, Debug, Default)]
pub struct MainCamera;

pub struct RenderSetupPlugin;

impl Plugin for RenderSetupPlugin {
    fn build(&self, app: &mut App) {
        camera::build(app);
        lighting::build(app);
    }
}
