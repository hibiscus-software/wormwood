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
//! - [`shoulder`]: the right shoulder on the butt of what is held to it,
//!   after the feet (handoff 12c).
//! - [`hands`]: the hands on what they hold, after those.
//!
//! No crate is used: a two-bone limb has a closed answer in a few lines,
//! and the solver must lay turns on the game's own joints, in the
//! character's own space, with its own limits.
//!
//! [`AnimationStages::Ik`]: super::animation::AnimationStages::Ik

pub mod feet;
pub mod hands;
pub mod shoulder;
pub mod two_bone;

use bevy::prelude::*;

pub use feet::{FootPlacement, FootTuning, Footing};

/// The steps of [`AnimationStages::Ik`], in order. What a hand holds is
/// put in its place after the first (`weapon::held`): after the feet
/// have moved the body, before the shoulder is brought to it and the
/// arms are bent to it.
///
/// [`AnimationStages::Ik`]: super::animation::AnimationStages::Ik
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IkSystems {
    Feet,
    Shoulder,
    Hands,
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use bevy::prelude::*;

    use super::{
        feet::{self, Footing, Ground},
        hands::place_hand,
    };
    use crate::character::{
        bench,
        procedural::{Breath, PoseTuning, UpperBody, pose},
        skeleton::{Bone, Joints, Side},
    };

    /// What a frame of all of it costs for one character: the lean, the
    /// look and breathing, both feet and both hands, on a walking pose.
    /// This is the arithmetic on the test bench, timed on whatever else
    /// the machine is doing; it is not a measurement in the game. Run
    /// with `--nocapture` for the figure.
    #[test]
    fn a_frame_of_the_upper_body_is_cheap() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let tuning = PoseTuning::from_repository();
        let flat = Some(Ground {
            height: 0.0,
            normal: Vec3::Y,
        });
        for (name, body) in &bodies {
            let was = clips.pose(body, "walk_f", 0.3);
            let upper = UpperBody {
                lean: 0.3,
                lean_reach: 0.15,
                hips: 1.0,
                pitch: -0.5,
                yaw: 0.2,
                breath_rate: 14.0,
                breath_depth: 0.5,
                ..default()
            };
            let grip = |pose: &bench::Pose, side| {
                let at = pose.position(Bone::Hand(side)).unwrap() + Vec3::new(0.0, 0.1, 0.1);
                (at, pose.rotation(Bone::Hand(side)).unwrap())
            };
            let mut footing = Footing::default();
            let frames = 2000;
            let mut spent = std::time::Duration::ZERO;
            for _ in 0..frames {
                let mut posed = was.clone();
                let started = Instant::now();
                let done = pose(&mut posed, &tuning, &upper, 0.0, Breath::default()).unwrap();
                feet::place(
                    &mut posed,
                    &tuning.feet,
                    body.measurements.ankle_height,
                    done.animated_feet.unwrap(),
                    [flat; 2],
                    &mut footing,
                    1.0,
                    1.0 / 60.0,
                )
                .unwrap();
                for side in [Side::Right, Side::Left] {
                    let target = grip(&posed, side);
                    place_hand(&mut posed, side, target, 1.0).unwrap();
                }
                spent += started.elapsed();
            }
            let each = spent.as_secs_f64() * 1e6 / f64::from(frames);
            println!("{name}: {each:.1} microseconds a frame for the layers, feet and hands");
            // The budget is 250 microseconds a frame; the bench is not
            // the game, so this only catches something badly wrong.
            assert!(each < 2000.0, "{name}: {each} microseconds");
        }
    }
}
