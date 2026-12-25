/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Characters: the MetaHuman bodies made by `tools/metahuman`
//! (docs/decisions/0009c-metahuman.md, 0009d and 0020-character-body.md).
//!
//! Nothing here knows about the player: the player's body and every other
//! character are put together by the same code.
//!
//! - [`model`]: what a character is made of (`assets/data/characters.ron`),
//!   loading its parts and binding them to one skeleton.
//! - [`skeleton`]: the one place that knows the joints' names, and the
//!   body's measurements taken from them.
//! - [`animation`]: the clip set, the graph every character shares and
//!   the driver that poses a character from its velocity, stance and
//!   posture.
//! - [`procedural`]: the layers laid over the clips: the lean, the spine
//!   following the view, breathing.
//! - [`ik`]: the two-bone solver, the feet on the ground and the hands on
//!   their targets.
//! - [`morphs`]: morph targets by name.
//! - [`wearables`]: the garment a character has on, and the skin it hides.
//! - [`materials`]: the tiered textures a character's materials name.
//! - [`debug`]: the character panel (F5) and the skeleton view.

pub mod animation;
#[cfg(test)]
pub mod bench;
pub mod debug;
pub mod health;
pub mod ik;
pub mod materials;
pub mod model;
pub mod morphs;
pub mod procedural;
pub mod skeleton;
pub mod wearables;

use bevy::prelude::*;

pub struct CharacterPlugin;

impl Plugin for CharacterPlugin {
    fn build(&self, app: &mut App) {
        model::build(app);
        skeleton::build(app);
        animation::build(app);
        morphs::build(app);
        wearables::build(app);
        health::build(app);
        materials::build(app);
        debug::build(app);
    }
}
