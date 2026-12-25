/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The water of the map: the Tysna and the mill brook.
//!
//! [`Water`] says where the water is, how deep it is and which way it
//! runs. Everything else (the player, the vehicles, the sound, the plants,
//! the rain) asks it; nothing else reads the water's files.

#[expect(
    dead_code,
    reason = "the surface, the player and the sound read it from the next commits on"
)]
mod data;

pub use data::Water;
