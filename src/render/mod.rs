/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Camera render configuration and post-processing. All camera render
//! settings live here; other modules only spawn a [`MainCamera`].

mod camera;
mod grading;
mod layers;
mod progress;
pub mod scale;
mod shadow_reach;
pub mod studio;

use bevy::prelude::*;

pub use layers::{FIRST_PERSON_LAYER, OWN_HEAD_LAYER, SHADOW_ONLY_LAYER, light_layers};
pub use progress::RenderProgress;
pub use shadow_reach::{FarCaster, ShadowReach};

/// Marks the camera that renders the game view. Render configuration (HDR,
/// tonemapping, anti-aliasing, bloom, grading, vignette, grain) is attached
/// to it by this module.
#[derive(Component, Debug, Default)]
pub struct MainCamera;

pub struct RenderSetupPlugin;

impl Plugin for RenderSetupPlugin {
    fn build(&self, app: &mut App) {
        camera::build(app);
        grading::build(app);
        scale::build(app);
        progress::build(app);
        shadow_reach::build(app);
        studio::build(app);
    }
}
