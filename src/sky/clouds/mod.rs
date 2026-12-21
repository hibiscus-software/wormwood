/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Volumetric clouds (stage 04). The design, and why it is built the way it
//! is, is in docs/decisions/0009-clouds.md.
//!
//! - [`noise`]: the shape and detail volumes, made on the GPU at startup.
//! - [`weather`]: presets and their blend, the weather map, the drift with
//!   the wind aloft and the fog that goes with each sky.
//! - [`render`]: the per-view passes (ray march, resolve, composite) and the
//!   shadow maps.
//! - [`shadows`]: cloud shadows on the sun and moon, and the light under
//!   the clouds.
//! - [`settings`]: the budget of each quality tier.

mod noise;
mod render;
mod settings;
mod shadows;
pub mod weather;

pub use render::CloudDebugView;
pub(in crate::sky) use render::{CloudShadowGpu, CloudShadowLights};

use bevy::prelude::*;

pub(super) fn build(app: &mut App) {
    noise::build(app);
    weather::build(app);
    render::build(app);
    shadows::build(app);
}
