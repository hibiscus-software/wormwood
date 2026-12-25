/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Leaning to the side (handoff 12): what the keys ask for, how much room
//! there is, and the lean the body is in.
//!
//! [`Lean::amount`] runs from -1 (all the way left) to 1 (all the way
//! right). The lean keys lean fully while held (or switch a lean on and
//! off, by the `lean_toggle` setting); the smooth lean key with the strafe
//! keys moves the lean by degrees and leaves it where it is let go, until
//! a lean key clears it. A sprint cancels any lean.
//!
//! The capsule does not move. Before and during a lean a ball the size of
//! a head is cast to that side from where the head is; the lean stops at
//! the most that fits ([`Lean::room`]) and gives way at once when the room
//! shrinks, so the camera is never carried into a wall, a trunk or the
//! edge of a doorway.
//!
//! How far a lean goes in each posture is in `assets/data/movement.ron`.
//! Prone, a lean is a small roll of the upper body: the chest and head
//! turn about the spine, the hips and legs stay flat, and the head moves
//! a few centimetres.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    CameraMode, Facing, Lie, Movement, Player, Posture, Puppet, Stance, body_rotation,
    camera::steady_eye,
    controller,
    locomotion::Locomotion,
    movement::{LeanLimit, LeanTuning},
    stance::smooth_damp,
};
use crate::{
    character::{animation::ClipSet, skeleton::BodyMeasurements},
    core::Settings,
    input::Actions,
    world::terrain::TerrainCollider,
};

/// The lean keys this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Asked {
    /// The lean keys are down.
    pub left: bool,
    pub right: bool,
    /// They were pressed this frame.
    pub left_pressed: bool,
    pub right_pressed: bool,
    /// The smooth lean: 1 to the right, -1 to the left, 0 not asked.
    pub smooth: f32,
}

/// How the player leans.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Lean {
    /// The lean the body is in: -1 all the way left to 1 all the way
    /// right, eased.
    pub amount: f32,
    /// What is asked for, before the room is looked at.
    pub wanted: f32,
    /// The share of a full lean that fits to the left and to the right,
    /// as last looked for: 1 with nothing in the way.
    pub room: [f32; 2],
    /// The lean keys' own: -1, 0 or 1.
    side: f32,
    /// Where the smooth lean was left.
    smooth: f32,
    /// How fast `amount` is changing, a second.
    rate: f32,
}

impl Default for Lean {
    fn default() -> Self {
        Self {
            amount: 0.0,
            wanted: 0.0,
            room: [1.0; 2],
            side: 0.0,
            smooth: 0.0,
            rate: 0.0,
        }
    }
}

impl Lean {
    /// Takes what the keys ask. `toggle`: the lean keys switch a lean on
    /// and off. `sprinting` cancels everything. `step`: how far the
    /// smooth lean may move this frame.
    pub fn ask(&mut self, asked: Asked, toggle: bool, sprinting: bool, step: f32) {
        if sprinting {
            (self.side, self.smooth, self.wanted) = (0.0, 0.0, 0.0);
            return;
        }
        // A lean key clears the smooth lean.
        if asked.left_pressed || asked.right_pressed {
            self.smooth = 0.0;
        }
        if toggle {
            if asked.left_pressed {
                self.side = if self.side < 0.0 { 0.0 } else { -1.0 };
            }
            if asked.right_pressed {
                self.side = if self.side > 0.0 { 0.0 } else { 1.0 };
            }
        } else {
            self.side = f32::from(u8::from(asked.right)) - f32::from(u8::from(asked.left));
        }
        if asked.smooth != 0.0 && self.side == 0.0 {
            self.smooth = (self.smooth + asked.smooth.signum() * step).clamp(-1.0, 1.0);
        }
        self.wanted = if self.side != 0.0 {
            self.side
        } else {
            self.smooth
        };
    }

    /// Moves the lean towards what is asked, no further than there is
    /// room: it eases out and in, and gives way at once to a wall.
    pub fn follow(&mut self, ease_time: f32, dt: f32) {
        let [left, right] = self.room;
        let target = self.wanted.clamp(-left, right);
        self.amount = smooth_damp(self.amount, target, &mut self.rate, ease_time, dt);
        let fits = self.amount.clamp(-left, right);
        if fits != self.amount {
            self.amount = fits;
            self.rate = 0.0;
        }
    }

    /// Whether the last look for room stopped the lean short.
    pub fn stopped(&self) -> bool {
        let [left, right] = self.room;
        self.wanted < -left - 1e-3 || self.wanted > right + 1e-3
    }
}

/// The share of a full lean that fits when the head's ball can travel
/// `free` metres to the side before it touches something.
pub fn room_for(free: Option<f32>, limit: LeanLimit, margin: f32) -> f32 {
    match free {
        Some(free) => ((free - margin) / limit.head_offset).clamp(0.0, 1.0),
        None => 1.0,
    }
}

/// Takes what the player asks for.
pub(super) fn intent(
    time: Res<Time>,
    actions: Res<Actions>,
    settings: Res<Settings>,
    movement: Res<Movement>,
    (mode, puppet): (Res<CameraMode>, Res<Puppet>),
    player: Single<(&mut Lean, &Locomotion), With<Player>>,
) {
    if !super::in_control(*mode, *puppet) {
        return;
    }
    let (mut lean, locomotion) = player.into_inner();
    let asked = Asked {
        left: actions.lean_left,
        right: actions.lean_right,
        left_pressed: actions.lean_left_pressed,
        right_pressed: actions.lean_right_pressed,
        smooth: actions.lean_smooth,
    };
    let mut next = *lean;
    next.ask(
        asked,
        settings.controls.lean_toggle,
        locomotion.sprinting,
        movement.lean.smooth_rate * time.delta_secs(),
    );
    if *lean != next {
        *lean = next;
    }
}

type Leaning<'a> = (
    Entity,
    &'a Transform,
    &'a BodyMeasurements,
    &'a Stance,
    &'a Posture,
    &'a Facing,
    &'a Lie,
    &'a mut Lean,
);

/// The limit of a lean for the body as it holds itself now.
pub fn limit_now(tuning: &LeanTuning, stance: &Stance, posture: Posture) -> LeanLimit {
    tuning.limit(stance.height, posture.lying())
}

/// Looks for room beside the head and moves the lean.
pub(super) fn update(
    time: Res<Time>,
    movement: Res<Movement>,
    set: Res<ClipSet>,
    spatial: SpatialQuery,
    ground: Query<Entity, With<TerrainCollider>>,
    player: Single<Leaning, With<Player>>,
) {
    let (entity, transform, body, stance, posture, facing, lie, mut lean) = player.into_inner();
    let tuning = &movement.lean;
    let limit = limit_now(tuning, stance, *posture);
    let mut next = *lean;

    let turned = body_rotation(*facing, *posture, *lie);
    // The middle of the head: a little under the eyes.
    let head = steady_eye(&set, body, stance.height, *posture) - Vec3::Y * 0.02;
    let from = transform.translation + turned * head;
    // Lying down the ball would rest on the ground the body lies on.
    let mut filter = controller::query_filter(entity);
    if posture.low() {
        filter = filter.with_excluded_entities(ground.iter().chain([entity]));
    }
    // The body faces +Z with its left along +X.
    for (side, toward) in [(0, Vec3::X), (1, Vec3::NEG_X)] {
        let sign = if side == 0 { -1.0 } else { 1.0 };
        // Only the side that is leaned to, or asked for, is looked at.
        if lean.wanted * sign <= 0.0 && lean.amount * sign <= 0.0 {
            next.room[side] = 1.0;
            continue;
        }
        let Ok(direction) = Dir3::new(turned * toward) else {
            continue;
        };
        let reach = limit.head_offset + tuning.margin;
        let hit = spatial.cast_shape(
            &Collider::sphere(tuning.head_radius),
            from,
            Quat::IDENTITY,
            direction,
            &ShapeCastConfig::from_max_distance(reach),
            &filter,
        );
        next.room[side] = room_for(hit.map(|hit| hit.distance), limit, tuning.margin);
    }
    next.follow(tuning.ease_time, time.delta_secs());
    if *lean != next {
        *lean = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELD_LEFT: Asked = Asked {
        left: true,
        right: false,
        left_pressed: false,
        right_pressed: false,
        smooth: 0.0,
    };

    fn settle(lean: &mut Lean) {
        for _ in 0..120 {
            lean.follow(0.14, 1.0 / 60.0);
        }
    }

    /// Held, a lean key leans all the way and lets go again; the lean
    /// eases both ways and never overshoots.
    #[test]
    fn a_held_key_leans_and_returns() {
        let mut lean = Lean::default();
        lean.ask(HELD_LEFT, false, false, 0.0);
        assert_eq!(lean.wanted, -1.0);
        let mut last = 0.0;
        for _ in 0..120 {
            lean.follow(0.14, 1.0 / 60.0);
            assert!(lean.amount <= last && lean.amount >= -1.0);
            last = lean.amount;
        }
        assert_eq!(lean.amount, -1.0);
        // Not there at once: a third of a second in it is still moving.
        let mut early = Lean::default();
        early.ask(HELD_LEFT, false, false, 0.0);
        for _ in 0..6 {
            early.follow(0.14, 1.0 / 60.0);
        }
        assert!(
            early.amount < -0.1 && early.amount > -0.9,
            "{}",
            early.amount
        );

        lean.ask(Asked::default(), false, false, 0.0);
        settle(&mut lean);
        assert_eq!(lean.amount, 0.0);
        // Both keys: neither.
        lean.ask(
            Asked {
                right: true,
                ..HELD_LEFT
            },
            false,
            false,
            0.0,
        );
        assert_eq!(lean.wanted, 0.0);
    }

    /// With the toggle setting a press switches the lean on, another
    /// switches it off, and the other key goes straight over.
    #[test]
    fn the_toggle_switches_a_lean() {
        let press_left = Asked {
            left: true,
            left_pressed: true,
            ..default()
        };
        let press_right = Asked {
            right: true,
            right_pressed: true,
            ..default()
        };
        let mut lean = Lean::default();
        lean.ask(press_left, true, false, 0.0);
        lean.ask(Asked::default(), true, false, 0.0);
        assert_eq!(lean.wanted, -1.0);
        lean.ask(press_right, true, false, 0.0);
        assert_eq!(lean.wanted, 1.0);
        lean.ask(press_right, true, false, 0.0);
        assert_eq!(lean.wanted, 0.0);
    }

    /// The smooth lean moves while its keys are held, stays where it is
    /// left, and is cleared by a lean key.
    #[test]
    fn the_smooth_lean_stays_where_it_is_left() {
        let mut lean = Lean::default();
        let right = Asked {
            smooth: 1.0,
            ..default()
        };
        for _ in 0..20 {
            lean.ask(right, false, false, 1.4 / 60.0);
        }
        let left_at = lean.wanted;
        assert!((left_at - 20.0 * 1.4 / 60.0).abs() < 1e-4, "{left_at}");
        for _ in 0..30 {
            lean.ask(Asked::default(), false, false, 1.4 / 60.0);
        }
        assert_eq!(lean.wanted, left_at);
        // It goes no further than a whole lean.
        for _ in 0..200 {
            lean.ask(right, false, false, 1.4 / 60.0);
        }
        assert_eq!(lean.wanted, 1.0);
        // A lean key clears it: held it leans, let go the body is upright.
        lean.ask(
            Asked {
                left: true,
                left_pressed: true,
                ..default()
            },
            false,
            false,
            0.0,
        );
        assert_eq!(lean.wanted, -1.0);
        lean.ask(Asked::default(), false, false, 0.0);
        assert_eq!(lean.wanted, 0.0);
    }

    /// A sprint cancels a lean of either kind.
    #[test]
    fn a_sprint_cancels_a_lean() {
        let mut lean = Lean::default();
        lean.ask(
            Asked {
                smooth: -1.0,
                ..default()
            },
            false,
            false,
            0.5,
        );
        assert_eq!(lean.wanted, -0.5);
        lean.ask(HELD_LEFT, false, true, 0.0);
        assert_eq!(lean.wanted, 0.0);
        lean.ask(Asked::default(), false, false, 0.0);
        assert_eq!(lean.wanted, 0.0);
    }

    /// The lean stops at the most that fits, and gives way at once when
    /// the room shrinks.
    #[test]
    fn a_lean_stops_at_the_room_there_is() {
        let limit = LeanLimit {
            angle: 15.0,
            head_offset: 0.25,
        };
        // Nothing in reach: all of it. A wall the ball touches 14 cm
        // away: the head stops 4 cm short of it.
        assert_eq!(room_for(None, limit, 0.04), 1.0);
        assert!((room_for(Some(0.14), limit, 0.04) - 0.4).abs() < 1e-5);
        assert_eq!(room_for(Some(0.02), limit, 0.04), 0.0);

        let mut lean = Lean {
            room: [1.0, 0.4],
            ..default()
        };
        lean.ask(
            Asked {
                right: true,
                ..default()
            },
            false,
            false,
            0.0,
        );
        settle(&mut lean);
        assert!((lean.amount - 0.4).abs() < 1e-5, "{}", lean.amount);
        assert!(lean.stopped());
        // The wall comes nearer (the body walks towards it).
        lean.room = [1.0, 0.1];
        lean.follow(0.14, 1.0 / 60.0);
        assert!((lean.amount - 0.1).abs() < 1e-5);
        // And is gone.
        lean.room = [1.0; 2];
        settle(&mut lean);
        assert_eq!(lean.amount, 1.0);
        assert!(!lean.stopped());
    }
}
