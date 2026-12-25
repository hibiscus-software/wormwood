/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Locomotion: how fast the body goes, and when it is in the air.
//!
//! On the fixed step, between the stance and the move ([`drive`]): the
//! keys become a velocity. The top speed follows the posture and the
//! stance (lower is slower), the direction (forward is fastest) and the
//! slope; the body gathers and sheds speed at the rates of
//! `assets/data/movement.ron`. A jump is a standing body's alone. After a
//! short time off the ground the body counts as in the air, and coming
//! down again is a landing, light or heavy by how fast it fell.

pub mod state;

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    CameraMode, Movement, Player, PlayerLook, Puppet,
    controller::CharacterState,
    movement::Air,
    stance::{Posture, STANDING, Stance, ease},
    vitals::Limits,
};
use crate::{input::Actions, world::water::Water};

/// Above this stance height the body is too low to sprint.
const SPRINT_STANCE: f32 = 0.15;
/// How far off straight ahead the keys may point for a sprint.
const SPRINT_SIDEWAYS: f32 = 0.1;

/// A body that treads water does so until the water over its feet is this
/// much less than it floats at, metres: it does not find its feet and
/// lose them again from one step to the next.
const TREAD_SLACK: f32 = 0.04;
/// How far a floating body may rise out of the water above the depth it
/// floats at and still be afloat, metres: it bobs as it settles.
const TREAD_BOB: f32 = 0.5;

/// How the body is moving.
#[derive(Component, Clone, Debug, Default)]
pub struct Locomotion {
    /// The slow walk is on.
    pub walk: bool,
    /// The hands are busy (picking something up): no faster than a walk.
    pub busy: bool,
    /// The body is sprinting: the key is held and nothing stops it.
    pub sprinting: bool,
    /// How many times it has jumped.
    pub jumps: u32,
    /// The last time the body came down hard enough to show.
    pub landed: Option<Landed>,
    /// The water over the feet, metres; zero out of it.
    pub wading: f32,
    /// The water is too deep to stand in: the body treads it.
    pub treading: bool,
    /// What the current added to the body's velocity on the last step.
    pushed: Vec3,
    /// Seconds since the feet were last on the ground.
    off_ground: f32,
    /// The fastest it has fallen since then, m/s.
    fall_speed: f32,
}

/// A landing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landed {
    /// How fast the body was falling, m/s.
    pub speed: f32,
    pub heavy: bool,
    /// Fixed-time seconds when the feet came down.
    pub at: f32,
}

impl Landed {
    /// How hard the landing was: the share of a heavy landing's knee bend
    /// that it shows.
    pub fn strength(&self, air: &Air) -> f32 {
        let hard = (self.speed - air.light_landing) / (air.heavy_landing - air.light_landing);
        air.lightest_bend + (1.0 - air.lightest_bend) * hard.clamp(0.0, 1.0)
    }

    /// How far the view is dipped `since` seconds after the landing,
    /// metres: quickly down, slowly back.
    pub fn dip(&self, air: &Air, since: f32) -> f32 {
        if since < 0.0 || air.camera_dip_down <= 0.0 || air.camera_dip_back <= 0.0 {
            return 0.0;
        }
        let shape = if since < air.camera_dip_down {
            ease(since / air.camera_dip_down)
        } else {
            1.0 - ease((since - air.camera_dip_down) / air.camera_dip_back)
        };
        air.camera_dip * self.strength(air) * shape
    }
}

/// Takes what the player asks for.
pub(super) fn intent(
    actions: Res<Actions>,
    (mode, puppet): (Res<CameraMode>, Res<Puppet>),
    mut locomotion: Single<&mut Locomotion, With<Player>>,
) {
    if super::in_control(*mode, *puppet) && actions.toggle_walk {
        locomotion.walk = !locomotion.walk;
    }
}

type Driven<'a> = (
    &'a Transform,
    &'a mut CharacterState,
    &'a mut LinearVelocity,
    &'a mut Stance,
    &'a mut Posture,
    &'a mut Locomotion,
    &'a Limits,
);

/// Turns the keys into velocity.
#[allow(clippy::too_many_arguments)]
pub(super) fn drive(
    time: Res<Time>,
    virtual_time: Res<Time<Virtual>>,
    gravity: Res<Gravity>,
    (mode, puppet): (Res<CameraMode>, Res<Puppet>),
    look: Res<PlayerLook>,
    movement: Res<Movement>,
    water: Option<Res<Water>>,
    mut actions: ResMut<Actions>,
    mut query: Query<Driven, With<Player>>,
) {
    let wading = &movement.wading;
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let in_control = super::in_control(*mode, *puppet);
    let input = if in_control {
        actions.movement
    } else {
        Vec2::ZERO
    };
    // Seconds since the last unused jump press.
    let jump_age = actions
        .jump_pressed_at
        .map(|at| (virtual_time.elapsed_secs_f64() - at) as f32);
    let (speeds, rates, air) = (&movement.speeds, &movement.acceleration, &movement.air);

    for (transform, mut state, mut velocity, mut stance, mut posture, mut locomotion, limits) in
        &mut query
    {
        state.jumping = false;

        // The water round the body: how far it comes up from the feet,
        // and which way it runs. Deeper than a body can stand in, the
        // feet leave the bed and the body treads water.
        let feet = transform.translation;
        let around = water
            .as_deref()
            .and_then(|water| water.at(feet.xz()))
            .filter(|around| around.surface > feet.y);
        let depth = around.map_or(0.0, |around| around.surface - feet.y);
        // It floats only over a bed its feet cannot reach. Held at its
        // depth over a bed that had risen to its feet, it was pressed
        // into the bank and never came out of the river.
        // Afloat, it stays so while it bobs about that depth.
        let (out_of_reach, least) = if locomotion.treading {
            (wading.tread + TREAD_SLACK, wading.tread - TREAD_BOB)
        } else {
            (wading.tread + 3.0 * TREAD_SLACK, wading.tread - TREAD_SLACK)
        };
        let afloat = around.filter(|around| depth >= least && around.depth >= out_of_reach);
        if afloat.is_some() {
            state.grounded = false;
        }
        locomotion.wading = depth;
        locomotion.treading = afloat.is_some();

        // In the air after a short time off the ground; down again is a
        // landing.
        if afloat.is_some() {
            // Not a fall, and coming into the water is no landing.
            if *posture == Posture::Airborne {
                *posture = Posture::Upright;
            }
            locomotion.off_ground = 0.0;
            locomotion.fall_speed = 0.0;
        } else if state.grounded {
            if *posture == Posture::Airborne {
                *posture = Posture::Upright;
                if locomotion.fall_speed >= air.light_landing {
                    locomotion.landed = Some(Landed {
                        speed: locomotion.fall_speed,
                        heavy: locomotion.fall_speed >= air.heavy_landing,
                        at: now,
                    });
                }
            }
            locomotion.off_ground = 0.0;
            locomotion.fall_speed = 0.0;
        } else {
            locomotion.off_ground += dt;
            locomotion.fall_speed = locomotion.fall_speed.max(-velocity.y);
            if locomotion.off_ground > air.grace && *posture == Posture::Upright {
                *posture = Posture::Airborne;
            }
        }

        // Only a standing body jumps. The key stands a crouched one up and
        // raises a prone one to the crouch.
        let mut jump_requested =
            in_control && jump_age.is_some_and(|age| age <= movement.jump.buffer + dt);
        if jump_requested {
            let standing = stance.wanted <= 0.0 && stance.height < STANDING;
            match *posture {
                Posture::Upright | Posture::Airborne if standing => {}
                Posture::Upright | Posture::Airborne => {
                    stance.wanted = 0.0;
                    jump_requested = false;
                }
                Posture::Prone => {
                    stance.prone = false;
                    stance.wanted = stance.crouch;
                    jump_requested = false;
                }
                Posture::ToProne { .. } | Posture::FromProne { .. } => jump_requested = false,
            }
            if !jump_requested {
                actions.jump_pressed_at = None;
            }
        }

        // The top speed: by posture and stance, then direction, slope and
        // a heavy landing just made.
        let on_feet = matches!(*posture, Posture::Upright | Posture::Airborne);
        let walking = locomotion.walk || locomotion.busy;
        let sprinting = actions.sprint
            && in_control
            && limits.can_sprint
            && !locomotion.busy
            && on_feet
            && input.y > 0.0
            && input.x.abs() < SPRINT_SIDEWAYS
            && stance.height < SPRINT_STANCE
            && depth <= wading.no_sprint;
        locomotion.sprinting = sprinting;
        // What the body's condition takes off each pace.
        let pace = if sprinting {
            limits.sprint
        } else {
            limits.walk
        };
        let mut top = limits.speed
            * pace
            * match *posture {
                Posture::ToProne { .. } | Posture::FromProne { .. } => 0.0,
                Posture::Prone if walking => speeds.crawl_walk,
                Posture::Prone => speeds.crawl,
                Posture::Upright | Posture::Airborne => {
                    let (tall, low) = if sprinting {
                        (speeds.sprint, speeds.crouch)
                    } else if walking {
                        (speeds.walk, speeds.crouch_walk)
                    } else {
                        (speeds.jog, speeds.crouch)
                    };
                    tall + (low - tall) * stance.height.clamp(0.0, 1.0).powf(speeds.stance_curve)
                }
            };
        // Water takes from all of them by its depth; treading it, the
        // body goes at that pace whatever it was doing.
        top = if afloat.is_some() {
            wading.tread_speed * limits.speed
        } else {
            top * wading.pace(depth)
        };
        let wish = Quat::from_rotation_y(look.yaw) * Vec3::new(input.x, 0.0, -input.y);
        if let Some(heading) = input.try_normalize() {
            let along = if heading.y >= 0.0 {
                1.0
            } else {
                speeds.backward
            };
            top *= Vec2::new(heading.x * speeds.sideways, heading.y * along).length();
        }
        if state.grounded
            && let Some(heading) = wish.try_normalize()
        {
            // Metres climbed for each metre travelled that way.
            let normal = state.ground_normal;
            let gradient = -normal.dot(heading) / normal.y.max(0.1);
            let lost = if gradient > 0.0 {
                speeds.uphill * gradient
            } else {
                speeds.downhill * -gradient
            };
            top *= 1.0 - lost.min(speeds.slope_limit);
        }
        if let Some(landed) = locomotion.landed.filter(|landed| landed.heavy) {
            let back = ((now - landed.at) / air.recovery).clamp(0.0, 1.0);
            top *= air.heavy_slow + (1.0 - air.heavy_slow) * back;
        }

        // The body's own speed: what the current added last step is not
        // it. The current carries the body by how much of it is in the
        // water.
        let moving = Vec3::new(velocity.x, 0.0, velocity.z) - locomotion.pushed;
        let push = around.map_or(Vec3::ZERO, |around| {
            Vec3::new(around.flow.x, 0.0, around.flow.y) * wading.carried(depth)
        });
        locomotion.pushed = push;
        let wanted = wish * top;
        let horizontal = if afloat.is_some() {
            moving.move_towards(wanted, wading.tread_acceleration * dt)
        } else if !state.grounded {
            // Nothing to push against: the keys steer a little, and
            // letting go of them does not brake.
            if input == Vec2::ZERO {
                moving
            } else {
                moving.move_towards(wanted, rates.air * dt)
            }
        } else {
            let rate = if posture.low() {
                rates.prone
            } else if wanted.length() < moving.length() {
                rates.stop
            } else {
                rates.ground
            };
            moving.move_towards(wanted, rate * dt)
        };

        let horizontal = horizontal + push;

        let can_jump = state.grounded || now - state.last_grounded_at <= movement.jump.coyote_time;
        if jump_requested && (!limits.can_jump || depth > wading.no_jump) {
            actions.jump_pressed_at = None;
            jump_requested = false;
        }
        if jump_requested && can_jump && now - state.jumped_at > 0.25 {
            let height = movement.jump.height * limits.jump;
            let jump_speed = (2.0 * gravity.0.length() * height).sqrt();
            locomotion.jumps += 1;
            velocity.0 = horizontal + Vec3::Y * jump_speed;
            state.jumped_at = now;
            state.jumping = true;
            state.grounded = false;
            *posture = Posture::Airborne;
            locomotion.off_ground = air.grace;
            actions.jump_pressed_at = None;
        } else if jump_age.is_some_and(|age| age > movement.jump.buffer + dt) {
            // Too old to buffer any longer.
            actions.jump_pressed_at = None;
        }

        if state.jumping {
            continue;
        }
        if afloat.is_some() {
            // The water lifts the body to its depth, or lets it down to
            // it, and drags on it: what it came in with takes it under
            // before it comes up.
            let lift = wading.buoyancy * (depth - wading.tread) - wading.drag * velocity.y;
            let vertical =
                (velocity.y + lift * dt).clamp(-movement.terminal_speed, movement.terminal_speed);
            velocity.0 = horizontal + Vec3::Y * vertical;
        } else if state.grounded {
            // Follow the ground plane, keeping the speed and the heading
            // over the map: the climb or the drop is added to them. (Laid
            // onto the plane instead, the velocity lost its share along
            // the normal and turned towards the contour at every step,
            // and the next step began from what was left: a third of the
            // speed gone each step on a 45 degree bank, which was felt
            // as something holding the body back.)
            let normal = state.ground_normal;
            let climb = -horizontal.dot(normal) / normal.y.max(0.1);
            velocity.0 = horizontal + Vec3::Y * climb;
        } else {
            let vertical = (velocity.y + gravity.0.y * dt).max(-movement.terminal_speed);
            velocity.0 = horizontal + Vec3::Y * vertical;
        }
    }
}
