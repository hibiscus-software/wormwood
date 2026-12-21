/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Thunderstorms (stage 07, docs/decisions/0016-storms.md).
//!
//! - [`cells`]: the storm cells: where they are born, how they travel and
//!   live, and what they do to the weather where the player stands.

pub mod cells;

use bevy::prelude::*;

pub use cells::{StormCells, StormLocal};

pub(super) fn build(app: &mut App) {
    cells::build(app);
}
