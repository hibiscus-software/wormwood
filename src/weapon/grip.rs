/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The hands on a held rifle (handoff 12, "rifle grips"). While a
//! character has a rifle in its hands, its hand targets
//! (`character::ik::hands`) are filled each frame from where the takes'
//! grips have the wrists on the rifle (`assets/data/grips/brn180.ron`),
//! with the finger poses the takes name:
//!
//! - The right hand carries the rifle: the rifle is its child and goes
//!   where it goes. Its target only takes up drift, with a weight of no
//!   more than 0.3.
//! - The left hand is held to its grip in full while the take has it on
//!   something (a contact window is open), and let go, over a tenth of a
//!   second, while it has not: reaching for a magazine, the arm is the
//!   take's own.
//!
//! The arms are bent after the lean, the look and the feet have moved
//! the body (`AnimationStages::Ik`), so the left hand stays on the rifle
//! whatever the legs and the back are doing, on a body of any
//! proportions. Where it cannot (the grip is further than the arm is
//! long), the take and the moment are logged once and kept for the
//! character panel ([`RifleGrip::unreached`]).

use bevy::prelude::*;

use super::held::HeldRifle;
use crate::character::{
    animation::rifle::{
        Grips, HandPoses, RifleLayer, RifleMotion, RifleSystems, TakeId, layer::Share,
    },
    ik::hands::{HandNote, HandTarget, HandTargets, HandsReached},
    skeleton::Side,
};

/// The most the right hand's target weighs.
pub const RIGHT_WEIGHT: f32 = 0.3;
/// Seconds the left hand takes to let go of its grip and to take it.
pub const RELEASE_S: f32 = 0.1;
/// A hand further than this from its grip has not reached it, metres.
pub const REACHED: f32 = 0.005;

/// A character whose hand targets are a rifle's.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct RifleGrip {
    /// How much the left hand is held to its grip, as it has eased.
    pub left: f32,
    /// The take and the second at which the left hand last could not
    /// reach its grip, and by how far, metres.
    pub unreached: Option<(TakeId, f32, f32)>,
}

/// The take that has most of the pose.
fn leading(shares: &[Share]) -> Option<Share> {
    shares
        .iter()
        .copied()
        .max_by(|a, b| a.weight.total_cmp(&b.weight))
        .filter(|share| share.weight > 0.0)
}

/// Whether a hand is on something at a moment of a take.
pub fn in_contact(grips: &Grips, take: TakeId, side: Side, seconds: f32) -> bool {
    grips.takes[take.0]
        .hand(side)
        .contacts
        .iter()
        .any(|window| (window.start..=window.end).contains(&seconds))
}

/// One hand's target on the rifle at a moment of a take.
fn target(
    (motion, grips, poses): (&RifleMotion, &Grips, &HandPoses),
    rifle: Entity,
    share: Share,
    side: Side,
    weight: f32,
) -> HandTarget {
    let fingers = grips
        .poses(motion, share.take, side, share.time)
        .into_iter()
        .filter_map(|(name, weight)| {
            let index = poses.poses.iter().position(|pose| pose.name == name)?;
            Some((index, weight))
        })
        .collect();
    HandTarget {
        relative_to: Some(rifle),
        grip: grips.wrist(motion, share.take, side, share.time),
        weight,
        fingers,
    }
}

/// The hand targets of a character with `rifle` in its hands, in the
/// takes `shares` with `held` of its upper body theirs; `left` is how
/// much the left hand is held, as it has eased.
pub fn targets(
    data: (&RifleMotion, &Grips, &HandPoses),
    rifle: Entity,
    shares: &[Share],
    held: f32,
    left: f32,
) -> HandTargets {
    let Some(share) = leading(shares) else {
        return HandTargets::default();
    };
    let held = held.clamp(0.0, 1.0);
    HandTargets {
        left: Some(target(data, rifle, share, Side::Left, left * held)),
        right: Some(target(data, rifle, share, Side::Right, RIGHT_WEIGHT * held)),
    }
}

type Holding<'a> = (
    Entity,
    &'a RifleLayer,
    Option<&'a mut RifleGrip>,
    Option<&'a mut HandTargets>,
    Option<&'a HandsReached>,
);

/// Fills the hand targets of every character with a rifle, and gives
/// them back when the rifle is gone.
fn fill(
    time: Res<Time>,
    (motion, grips, poses): (Res<RifleMotion>, Res<Grips>, Res<HandPoses>),
    rifles: Query<(Entity, &HeldRifle)>,
    mut holders: Query<Holding>,
    mut commands: Commands,
) {
    for (holder, layer, grip, hands, reached) in &mut holders {
        let rifle = rifles
            .iter()
            .find(|(_, held)| held.holder == holder)
            .map(|(rifle, _)| rifle);
        let (Some(rifle), Some(share)) = (rifle, leading(&layer.shares)) else {
            // No rifle: the hands are not ours any more.
            if grip.is_some() {
                commands.entity(holder).remove::<RifleGrip>();
                if let Some(mut hands) = hands {
                    *hands = HandTargets::default();
                }
            }
            continue;
        };
        let (Some(mut grip), Some(mut hands)) = (grip, hands) else {
            commands
                .entity(holder)
                .insert((RifleGrip::default(), HandTargets::default()));
            continue;
        };
        let mut next = grip.clone();
        let open = in_contact(&grips, share.take, Side::Left, share.time);
        let step = time.delta_secs() / RELEASE_S;
        next.left = if open {
            (next.left + step).min(1.0)
        } else {
            (next.left - step).max(0.0)
        };
        // What became of last frame's target.
        let short = reached
            .and_then(|reached| reached.left)
            .map_or(0.0, |left| left.short);
        if next.left >= 1.0 && short > REACHED {
            if next.unreached.is_none_or(|(take, ..)| take != share.take) {
                let note = format!(
                    "the left hand was {:.0} mm short of its grip in {} at {:.2} s",
                    short * 1000.0,
                    motion.get(share.take).name,
                    share.time
                );
                warn!("rifle grip: {note}");
                commands.entity(holder).insert(HandNote(note));
            }
            next.unreached = Some((share.take, share.time, short));
        }
        let held = layer.upper + layer.full;
        let wanted = targets(
            (&motion, &grips, &poses),
            rifle,
            &layer.shares,
            held,
            next.left,
        );
        if *hands != wanted {
            *hands = wanted;
        }
        if *grip != next {
            *grip = next;
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        fill.after(RifleSystems).after(super::held::HeldSystems),
    );
}
