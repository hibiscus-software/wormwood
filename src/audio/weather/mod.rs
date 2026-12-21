/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weather sound, read from the weather and the wind field.
//!
//! - [`wind`]: the wind ladder, buffeting and howl, grass rustle and gust
//!   swells.

pub mod wind;

use bevy::prelude::*;

pub(super) fn build(app: &mut App) {
    wind::build(app);
}
