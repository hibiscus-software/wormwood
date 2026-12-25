/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Inverse kinematics (handoff 12): limbs bent so that their ends are
//! where the world has them. They run in [`AnimationStages::Ik`], after
//! the clips and the procedural layers are on the joints, and know
//! nothing of input or the player: whoever owns a character says what
//! its feet stand on and what its hands hold.
//!
//! - [`two_bone`]: the solver for an arm or a leg.
//! - [`feet`]: the feet on the ground, and the hips over them.
//! - [`hands`]: the hands on what they hold, after the feet.
//!
//! No crate is used: a two-bone limb has a closed answer in a few lines,
//! and the solver must lay turns on the game's own joints, in the
//! character's own space, with its own limits.
//!
//! [`AnimationStages::Ik`]: super::animation::AnimationStages::Ik

pub mod feet;
pub mod hands;
pub mod two_bone;

pub use feet::{FootPlacement, FootTuning, Footing};
