/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rifle takes of a character (handoffs 11c and 12c): the takes
//! made on the character's own body with its rifle
//! (`tools/player_motion`), the finger poses of its holds, and where the
//! hands are on the rifle in each.
//!
//! - [`data`]: what is known of each take (`player_motion.ron`).
//! - [`poses`]: the finger poses (`hand_poses.ron`).
//! - [`grips`]: the hands on the rifle over time (`grips/brn180.ron`),
//!   for the hand solver of handoff 12.
//! - [`layer`]: the takes a character is in and how they are laid over
//!   its locomotion.

#![expect(
    dead_code,
    unused_imports,
    reason = "the review mode is the next step, and the grips are for the hand solver of handoff 12"
)]

pub mod data;
pub mod grips;
pub mod layer;
pub mod poses;

use bevy::prelude::*;

pub use data::{Layer, RifleMotion, Take, TakeEvent, TakeId};
pub use grips::Grips;
pub use layer::{PlayAs, RifleDrive, RifleEvent, RifleLayer, RifleSystems, WantsRifle};
pub use poses::{HandPose, HandPoses};

pub(super) fn build(app: &mut App) {
    let motion = RifleMotion::load();
    let poses = HandPoses::load();
    let grips = Grips::load(&motion, &poses);
    app.insert_resource(motion)
        .insert_resource(poses)
        .insert_resource(grips)
        .add_message::<RifleEvent>()
        .add_systems(Update, layer::advance.in_set(RifleSystems));
}
