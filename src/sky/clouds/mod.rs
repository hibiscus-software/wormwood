/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Volumetric clouds (stage 04). The design, and why it is built the way it
//! is, is in docs/decisions/0009-clouds.md.
//!
//! - [`noise`]: the shape and detail volumes, made on the GPU at startup.

mod noise;

use bevy::prelude::*;

pub(super) fn build(app: &mut App) {
    noise::build(app);
}
