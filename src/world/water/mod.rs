/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The water of the map: the Tysna and the mill brook.
//!
//! [`Water`] says where the water is, how deep it is and which way it
//! runs. Everything else (the player, the vehicles, the sound, the plants,
//! the rain) asks it; nothing else reads the water's files. The surface is
//! drawn by [`surface`] from the meshes of [`mesh`].

mod data;
mod mesh;
mod ripples;
pub mod shore;
mod surface;
mod under;
mod waves;

use bevy::prelude::*;

pub use data::Water;
#[cfg(test)]
pub(crate) use data::tests;
pub use under::Submerged;
#[expect(
    unused_imports,
    reason = "the hook for the water's sound: nothing plays it yet (handoff M3)"
)]
pub use under::{Bank, WaterSound};

pub(super) struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        surface::build(app);
        under::build(app);
        waves::build(app);
    }
}
