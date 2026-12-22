/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Render layers. Everything is on layer 0 unless it says otherwise; rain
//! cover is also on `weather::precipitation::occlusion::COVER_LAYER`.
//!
//! [`OWN_HEAD_LAYER`] holds what the first-person camera must not draw but
//! the light must still see: the head of the body the camera looks out of.
//! Bevy 0.20 has no "shadow only" switch on a mesh, but a light draws into
//! its shadow maps whatever is on one of the light's own layers
//! (`check_dir_light_mesh_visibility` in `bevy_light`), and a camera draws
//! only its own. So the head leaves layer 0 for this one, the lights that
//! cast shadows are on both ([`light_layers`]), and the main camera adds
//! this layer only while it flies free of the body
//! (docs/decisions/0020-character-body.md).

use bevy::camera::visibility::RenderLayers;

/// What the first-person camera leaves out and the lights still see.
pub const OWN_HEAD_LAYER: usize = 6;

/// The layers of a light that casts shadows: the world, and what the
/// first-person camera leaves out.
pub fn light_layers() -> RenderLayers {
    RenderLayers::from_layers(&[0, OWN_HEAD_LAYER])
}
