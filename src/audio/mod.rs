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
//! - [`ambience`]: the rural bed by time of day and weather, and sparse
//!   distant details.
//! - [`weather`]: weather sound (wind and rain now; thunder and snow later).
//! - [`vehicle`]: what a vehicle sounds like, from its `audio` block.
//! - [`weapon`]: what a weapon sounds like, from `weapon_audio.ron`.

pub mod ambience;
pub mod engine;
pub mod vehicle;
pub mod weapon;
pub mod weather;

use bevy::prelude::*;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        engine::build(app);
        ambience::build(app);
        weather::build(app);
        vehicle::build(app);
        weapon::build(app);
    }
}
