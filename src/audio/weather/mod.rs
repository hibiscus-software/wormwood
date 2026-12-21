/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weather sound, read from the weather and the wind field.
//!
//! - [`wind`]: the wind ladder, buffeting and howl, grass rustle and gust
//!   swells.
//! - [`rain`]: the rain ladder, the surfaces it falls on, single drops,
//!   the distant wash, shelter and the dripping afterwards.
//! - [`thunder`]: what each lightning flash is heard as, after its sound
//!   has travelled to the listener.

pub mod rain;
pub mod thunder;
pub mod wind;

use bevy::prelude::*;

pub(super) fn build(app: &mut App) {
    wind::build(app);
    rain::build(app);
    thunder::build(app);
}
