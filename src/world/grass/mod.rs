/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Short autumn grass over the terrain, drawn as procedural blades.
//!
//! - `generation`: the deterministic blade recipe and its GPU inputs.
//! - `settings`: density, thinning, LOD and shadow range per quality tier.
//! - `render`: the material, the patches and the per-frame data.
//! - `tufts`: the meadow plants that stand over the blades.
//!
//! The approach is recorded in `docs/decisions/0003-grass.md`.

pub mod generation;
pub mod render;
pub mod settings;
pub mod tufts;

use bevy::prelude::*;

pub struct GrassPlugin;

impl Plugin for GrassPlugin {
    fn build(&self, app: &mut App) {
        settings::build(app);
        generation::build(app);
        render::build(app);
        tufts::build(app);
    }
}
