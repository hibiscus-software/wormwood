/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Vehicle debug tools: the Vehicle tab of the debug panel (`panel`, with
//! its Wear page in `wear`, its readouts in `readouts` and the log of
//! what the vehicles said in `said`), the drawing it switches on
//! (`draw`), scripted placement for captures (`place`), and from handoff
//! V2 the debug drive (`drive`), the test course (`course`) and the
//! checks run on it (`checks`).

pub mod checks;
pub mod course;
mod draw;
mod drive;
pub mod effects;
pub mod panel;
mod place;
mod readouts;
mod said;
mod wear;

use bevy::prelude::*;

pub(super) fn build(app: &mut App) {
    panel::build(app);
    said::build(app);
    wear::build(app);
    draw::build(app);
    place::build(app);
    drive::build(app);
    checks::build(app);
    app.add_systems(Update, checks::start_asked);
}
