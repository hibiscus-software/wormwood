/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Sound: the audio engine and everything that plays through it.
//!
//! - [`engine`]: bevy_seedling, the buses (master, ambience, weather,
//!   effects) with their volume settings, the sampler pools, the listener
//!   on the main camera, and the sound bank (where each sound's files live,
//!   its playback gain).

pub mod engine;

use bevy::prelude::*;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        engine::build(app);
    }
}
