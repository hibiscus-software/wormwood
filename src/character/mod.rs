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
//! - [`materials`]: the tiered textures a character's materials name.

pub mod materials;
pub mod model;

use bevy::prelude::*;

pub struct CharacterPlugin;

impl Plugin for CharacterPlugin {
    fn build(&self, app: &mut App) {
        model::build(app);
        materials::build(app);
    }
}
