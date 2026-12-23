/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Vehicle debug tools: scripted placement for captures (`place`).

mod place;

use bevy::prelude::*;

pub(super) fn build(app: &mut App) {
    place::build(app);
}
