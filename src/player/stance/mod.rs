/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Stance and posture: how tall the body is holding itself.
//!
//! [`Stance::height`] runs from 0 (standing) to 1 (the full crouch) and is
//! the one value that the capsule, the eye height, the speed and the
//! animation follow. [`Posture`] says whether the body is on its feet at
//! that stance, prone, in the air, or changing between them.
//!
//! What the player asks for is taken each frame ([`intent`]); what the body
//! does about it is worked out on the fixed step ([`update`]), where the
//! shape is changed with the feet where they are:
//!
//! - the capsule follows the stance smoothly, its base staying put;
//! - before it grows, the room above is measured, and it stops at the
//!   highest height that fits and stays there until asked again;
//! - a body lies down, turns while prone, or gets up only where the shape
//!   it would take fits;
//! - a prone body, and its collider, lie along the ground under them
//!   ([`Lie`]): pitched and rolled to the slope.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::carry::Carrying;
use super::{
    CameraMode, Movement, Player, PlayerLook, Puppet,
    controller::{self, BodyShape, CharacterState, Form},
    movement::LookTuning,
};
use crate::{
    character::skeleton::BodyMeasurements, input::Actions, world::terrain::TerrainCollider,
};

/// Below this stance height the body counts as standing.
pub const STANDING: f32 = 0.02;
/// The gap left between the shape and what is above it, metres.
const SKIN: f32 = 0.02;
/// How much thinner than the shape the copy is that asks whether a shape
/// fits: what the body merely touches does not stop it.
const FIT_SHRINK: f32 = 0.85;

/// How tall the body is holding itself while on its feet.
#[derive(Component, Clone, Debug)]
pub struct Stance {
    /// 0 standing to 1 the full crouch, as the body is now.
    pub height: f32,
    /// The height asked for.
    pub wanted: f32,
    /// The last crouch height used; the full crouch until one is.
    pub crouch: f32,
    /// A stoop for something on the ground: the body goes at least this
    /// low while it lasts, whatever is asked for (`interact`).
    pub stoop: f32,
    /// Prone is asked for.
    pub prone: bool,
    /// What the last look for room found.
    pub clearance: Clearance,
    /// How fast `height` is changing, a second.
    rate: f32,
}

impl Default for Stance {
    fn default() -> Self {
        Self {
            height: 0.0,
            wanted: 0.0,
            crouch: 1.0,
            stoop: 0.0,
            prone: false,
            clearance: Clearance::Clear,
            rate: 0.0,
        }
    }
}

/// The result of the last look for room to change shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Clearance {
    /// Nothing was in the way.
    #[default]
    Clear,
    /// Something above stopped the body rising: the capsule can be this
    /// tall, metres.
    Low(f32),
    /// There is no room to lie down here.
    NoRoomToLie,
    /// There is no room to turn any further.
    NoRoomToTurn,
}

/// What the body is doing with itself.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub enum Posture {
    /// On its feet, at any stance.
    #[default]
    Upright,
    /// Going down to prone, `progress` 0 to 1.
    ToProne {
        progress: f32,
        from_crouch: bool,
    },
    Prone,
    /// Getting up from prone, `progress` 0 to 1, to the stance `to`.
    FromProne {
        progress: f32,
        to_crouch: bool,
        to: f32,
    },
    /// Off the ground, having been upright (`locomotion::drive`).
    Airborne,
}

impl Posture {
    /// Lying down or getting up.
    pub fn changing(self) -> bool {
        matches!(self, Self::ToProne { .. } | Self::FromProne { .. })
    }

    /// On the ground along its length, or on the way there or back.
    pub fn low(self) -> bool {
        matches!(self, Self::Prone) || self.changing()
    }

    /// How far the body is laid down: 0 upright, 1 prone, eased between.
    pub fn lying(self) -> f32 {
        match self {
            Self::Prone => 1.0,
            Self::ToProne { progress, .. } => ease(progress),
            Self::FromProne { progress, .. } => 1.0 - ease(progress),
            Self::Upright | Self::Airborne => 0.0,
        }
    }
}

/// Which way the body faces: radians around +Y, 0 facing -Z, as
/// [`PlayerLook::yaw`]. On its feet the body faces the view; prone, it
/// turns after the view as fast as it can and only where it fits.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Facing {
    pub yaw: f32,
    /// Standing still, the body is turning on the spot to the view.
    pub turning: bool,
}

impl Facing {
    /// A body facing `yaw`.
    pub fn toward(yaw: f32) -> Self {
        Self {
            yaw,
            turning: false,
        }
    }

    /// How far the body turns in `dt` seconds toward a view `off`
    /// radians round from the way it faces (to its left above zero).
    ///
    /// Moving, it turns to the view as fast as a body does. Standing
    /// still (`still`) it stays as it is while the head and upper body
    /// can make the look, and once the view is further round than they
    /// start to turn at, it turns on the spot until it faces the view.
    /// It is never left further behind than the upper body can turn.
    pub fn follow(&mut self, off: f32, still: bool, tuning: &LookTuning, dt: f32) -> f32 {
        let step = if still {
            if off.abs() > tuning.turn_start.to_radians() {
                self.turning = true;
            }
            if self.turning {
                let reach = tuning.turn_rate.to_radians() * dt;
                off.clamp(-reach, reach)
            } else {
                0.0
            }
        } else {
            self.turning = false;
            let reach = tuning.moving_turn_rate.to_radians() * dt;
            off.clamp(-reach, reach)
        };
        // A view thrown round faster than that takes the body with it.
        let limit = tuning.turn.to_radians();
        let left = off - step;
        let step = step + (left - left.clamp(-limit, limit));
        if (off - step).abs() < 1e-3 {
            self.turning = false;
        }
        step
    }

    /// Characters face +Z; a yaw of 0 looks down -Z.
    pub fn rotation(self) -> Quat {
        Quat::from_rotation_y(self.yaw + std::f32::consts::PI)
    }
}

/// How a body on the ground lies: along the slope under it.
#[derive(Component, Clone, Copy, Debug)]
pub struct Lie {
    /// Away from the ground under the body, settled over a moment.
    pub normal: Vec3,
}

impl Default for Lie {
    fn default() -> Self {
        Self { normal: Vec3::Y }
    }
}

impl Lie {
    /// The turn that lays an upright body along the ground.
    pub fn tilt(self) -> Quat {
        Quat::from_rotation_arc(Vec3::Y, self.normal)
    }
}

/// Which way the body is turned, all told: facing, and as far along the
/// ground as its posture has it lying.
pub fn body_rotation(facing: Facing, posture: Posture, lie: Lie) -> Quat {
    Quat::IDENTITY.slerp(lie.tilt(), posture.lying()) * facing.rotation()
}

/// Takes what the player asks for.
pub(super) fn intent(
    actions: Res<Actions>,
    (mode, puppet): (Res<CameraMode>, Res<Puppet>),
    movement: Res<Movement>,
    player: Single<(&mut Stance, &Posture, &Carrying), With<Player>>,
) {
    if !super::in_control(*mode, *puppet) {
        return;
    }
    let (mut stance, posture, carrying) = player.into_inner();
    // With both hands full the body does not lie down.
    let hands_full = carrying.0.is_some();
    if hands_full && stance.prone {
        stance.prone = false;
    }
    let upright = !posture.low() && !stance.prone;
    let steps = movement.stance.steps as f32;

    if actions.crouch_scroll != 0.0 && upright {
        // A notch at a time, whatever the device reports; the wheel turned
        // up stands the body taller.
        let notches = actions.crouch_scroll.signum() * actions.crouch_scroll.abs().round().max(1.0);
        let step = ((stance.wanted * steps).round() - notches).clamp(0.0, steps);
        stance.wanted = step / steps;
        if stance.wanted > 0.0 {
            stance.crouch = stance.wanted;
        }
    }
    if actions.crouch_tap {
        if stance.prone {
            stance.prone = false;
            stance.wanted = stance.crouch;
        } else if stance.wanted > 0.0 {
            stance.wanted = 0.0;
        } else {
            stance.wanted = stance.crouch;
        }
    }
    if actions.prone && !hands_full {
        stance.prone = !stance.prone;
    }
    // Sprinting is done standing.
    if actions.sprint && actions.movement.y > 0.0 && upright && stance.wanted > 0.0 {
        stance.wanted = 0.0;
    }
}

type Shaped<'a> = (
    Entity,
    &'a Transform,
    &'a BodyMeasurements,
    &'a CharacterState,
    &'a Facing,
    &'a mut Stance,
    &'a mut Posture,
    &'a mut Lie,
    &'a mut BodyShape,
);

/// Moves the stance towards what is asked for and gives the body the
/// shape of it, as far as there is room.
pub(super) fn update(
    mut commands: Commands,
    time: Res<Time>,
    movement: Res<Movement>,
    spatial: SpatialQuery,
    ground: Query<Entity, With<TerrainCollider>>,
    mut players: Query<Shaped, With<Player>>,
) {
    let dt = time.delta_secs();
    let tuning = &movement.stance;
    for (entity, transform, body, state, facing, mut stance, mut posture, mut lie, mut shape) in
        &mut players
    {
        let feet = transform.translation;
        let room = Room {
            spatial: &spatial,
            entity,
            ground: &ground,
            movement: &movement,
            body,
        };
        let stance = &mut *stance;
        // The slope under a body that is down, or about to be.
        if posture.low() || stance.prone {
            if let Some(normal) = room.ground_normal(feet, *facing) {
                let settled = if posture.low() {
                    1.0 - (-dt / tuning.prone_settle_time).exp()
                } else {
                    1.0
                };
                lie.normal = lie.normal.lerp(normal, settled).normalize();
            }
        } else {
            lie.normal = Vec3::Y;
        }
        let lying = Form::Prone {
            rotation: lie.tilt() * facing.rotation(),
        };
        let form = match *posture {
            Posture::Upright | Posture::Airborne => {
                if stance.prone && *posture == Posture::Upright && state.grounded {
                    if room.fits(feet, lying) {
                        stance.clearance = Clearance::Clear;
                        *posture = Posture::ToProne {
                            progress: 0.0,
                            from_crouch: stance.height > 0.5,
                        };
                    } else {
                        stance.prone = false;
                        stance.clearance = Clearance::NoRoomToLie;
                    }
                }
                if posture.low() {
                    lying
                } else {
                    let next = smooth_damp(
                        stance.height,
                        stance.wanted.max(stance.stoop),
                        &mut stance.rate,
                        tuning.change_time,
                        dt,
                    );
                    let now = stance.height;
                    let height = room.rise(feet, stance, now, next);
                    Form::Upright { height }
                }
            }
            Posture::ToProne {
                progress,
                from_crouch,
            } => {
                let time = if from_crouch {
                    tuning.crouch_to_prone
                } else {
                    tuning.stand_to_prone
                };
                let progress = progress + dt / time;
                *posture = if progress >= 1.0 {
                    Posture::Prone
                } else {
                    Posture::ToProne {
                        progress,
                        from_crouch,
                    }
                };
                shape.form
            }
            Posture::Prone => {
                // The collider follows the body as it turns (`turn`) and
                // as the slope changes.
                if stance.prone {
                    lying
                } else {
                    // Up to where it was before, or as high as fits; not
                    // at all where even the full crouch does not.
                    let crouched = movement.capsule_height(body, 1.0);
                    let wanted = movement.capsule_height(body, stance.wanted);
                    let fits = room.headroom(feet, 2.0 * movement.capsule_radius, wanted);
                    if fits + 1e-3 < crouched {
                        stance.prone = true;
                        stance.clearance = Clearance::Low(fits);
                        lying
                    } else {
                        if fits + 1e-3 < wanted {
                            stance.wanted = movement.stance_of(body, fits);
                            stance.clearance = Clearance::Low(fits);
                        } else {
                            stance.clearance = Clearance::Clear;
                        }
                        stance.height = 1.0;
                        stance.rate = 0.0;
                        *posture = Posture::FromProne {
                            progress: 0.0,
                            to_crouch: stance.wanted >= 0.5,
                            to: stance.wanted,
                        };
                        Form::Upright { height: crouched }
                    }
                }
            }
            Posture::FromProne {
                progress,
                to_crouch,
                to,
            } => {
                let time = if to_crouch {
                    tuning.prone_to_crouch
                } else {
                    tuning.prone_to_stand
                };
                let progress = (progress + dt / time).min(1.0);
                // The capsule grows from the full crouch as the body
                // straightens.
                let next = 1.0 + (to - 1.0) * ease(progress);
                let now = stance.height;
                let height = room.rise(feet, stance, now, next);
                *posture = if progress >= 1.0 {
                    Posture::Upright
                } else {
                    Posture::FromProne {
                        progress,
                        to_crouch,
                        // Stopped by something above: no further than that.
                        to: to.max(stance.wanted),
                    }
                };
                Form::Upright { height }
            }
        };
        if differs(shape.form, form) {
            *shape = BodyShape::new(&movement, body, form);
            // The spatial query holds the colliders: the new one goes in
            // once this system is done.
            commands.entity(entity).insert(shape.collider());
        }
    }
}

type Turned<'a> = (
    Entity,
    &'a Transform,
    &'a BodyMeasurements,
    &'a Posture,
    &'a Lie,
    &'a mut Stance,
    &'a mut Facing,
    &'a LinearVelocity,
);

/// Turns the body after the view. On its feet and moving it faces the
/// view; standing still the head and upper body look first and the body
/// turns on the spot when the view is far round ([`Facing::follow`]);
/// prone, it turns no faster than a body can and no further than there
/// is room.
pub(super) fn turn(
    time: Res<Time>,
    (mode, puppet): (Res<CameraMode>, Res<Puppet>),
    look: Res<PlayerLook>,
    movement: Res<Movement>,
    spatial: SpatialQuery,
    ground: Query<Entity, With<TerrainCollider>>,
    player: Single<Turned, With<Player>>,
) {
    if !super::in_control(*mode, *puppet) {
        return;
    }
    let (entity, transform, body, posture, lie, mut stance, mut facing, velocity) =
        player.into_inner();
    match *posture {
        Posture::Upright | Posture::Airborne => {
            let off = angle_between(facing.yaw, look.yaw);
            let still = *posture == Posture::Upright
                && velocity.0.xz().length() < movement.look.still_below;
            let mut next = *facing;
            let step = next.follow(off, still, &movement.look, time.delta_secs());
            next.yaw = (next.yaw + step).rem_euclid(std::f32::consts::TAU);
            if next.yaw != facing.yaw || next.turning != facing.turning {
                *facing = next;
            }
        }
        Posture::ToProne { .. } | Posture::FromProne { .. } => {}
        Posture::Prone => {
            let reach = movement.stance.prone_turn_rate.to_radians() * time.delta_secs();
            let step = angle_between(facing.yaw, look.yaw).clamp(-reach, reach);
            if step.abs() < 1e-5 {
                return;
            }
            let turned = Facing::toward((facing.yaw + step).rem_euclid(std::f32::consts::TAU));
            let room = Room {
                spatial: &spatial,
                entity,
                ground: &ground,
                movement: &movement,
                body,
            };
            let lying = Form::Prone {
                rotation: lie.tilt() * turned.rotation(),
            };
            if room.fits(transform.translation, lying) {
                *facing = turned;
                if stance.clearance == Clearance::NoRoomToTurn {
                    stance.clearance = Clearance::Clear;
                }
            } else if stance.clearance != Clearance::NoRoomToTurn {
                stance.clearance = Clearance::NoRoomToTurn;
            }
        }
    }
}

/// The room around a body, for asking what shape fits.
struct Room<'a, 'w, 's> {
    spatial: &'a SpatialQuery<'w, 's>,
    entity: Entity,
    ground: &'a Query<'w, 's, Entity, With<TerrainCollider>>,
    movement: &'a Movement,
    body: &'a BodyMeasurements,
}

impl Room<'_, '_, '_> {
    /// How tall a capsule standing at `feet` can be: from `from` metres,
    /// which is known to fit, up to `to`.
    fn headroom(&self, feet: Vec3, from: f32, to: f32) -> f32 {
        if to <= from {
            return to;
        }
        let radius = self.movement.capsule_radius;
        // A ball in the capsule's top, a little thinner so that a wall the
        // body leans on is not taken for a roof, cast up. It may start in
        // the slope the body stands on; that is not what is looked for.
        let ball = radius * 0.95;
        let hit = self.spatial.cast_shape(
            &Collider::sphere(ball),
            feet + Vec3::Y * (from - ball),
            Quat::IDENTITY,
            Dir3::Y,
            &ShapeCastConfig {
                ignore_origin_penetration: true,
                ..ShapeCastConfig::from_max_distance(to - from + SKIN)
            },
            &controller::query_filter(self.entity),
        );
        match hit {
            Some(hit) => (from + hit.distance - SKIN).clamp(from, to),
            None => to,
        }
    }

    /// Takes the stance from `now` to `next`, as far as there is room
    /// above, and gives the capsule's height. Stopped, the stance stays
    /// where it got to.
    fn rise(&self, feet: Vec3, stance: &mut Stance, now: f32, next: f32) -> f32 {
        let from = self.movement.capsule_height(self.body, now);
        let to = self.movement.capsule_height(self.body, next);
        let fits = self.headroom(feet, from, to);
        if fits + 1e-4 < to {
            stance.height = self.movement.stance_of(self.body, fits);
            stance.wanted = stance.height;
            stance.rate = 0.0;
            stance.clearance = Clearance::Low(fits);
            fits
        } else {
            if next < now && matches!(stance.clearance, Clearance::Low(_)) {
                stance.clearance = Clearance::Clear;
            }
            stance.height = next;
            to
        }
    }

    /// Which way is away from the ground under a body lying at `feet`,
    /// from where the ground is under its chest, its legs and either side
    /// of it. `None` where some of that is over nothing.
    fn ground_normal(&self, feet: Vec3, facing: Facing) -> Option<Vec3> {
        let tuning = &self.movement.stance;
        let tall = self.body.capsule_height();
        let reach = self.movement.step_height + tall * 0.5;
        let filter = controller::query_filter(self.entity);
        let ground = |along: f32, aside: f32| {
            let above = feet + facing.rotation() * Vec3::new(aside, 0.0, along) + Vec3::Y * reach;
            self.spatial
                .cast_ray(above, Dir3::NEG_Y, 2.0 * reach, true, &filter)
                .map(|hit| above - Vec3::Y * hit.distance)
        };
        let middle = (tuning.prone_feel_ahead - tuning.prone_feel_behind) * tall * 0.5;
        let along = ground(tuning.prone_feel_ahead * tall, 0.0)?
            - ground(-tuning.prone_feel_behind * tall, 0.0)?;
        // The body's left is its +X.
        let across =
            ground(middle, tuning.prone_feel_aside)? - ground(middle, -tuning.prone_feel_aside)?;
        let normal = along.cross(across).try_normalize()?;
        // No steeper than can be stood on.
        let steepest = self.movement.max_slope.to_radians();
        let steep = normal.angle_between(Vec3::Y);
        (normal.y > 0.0).then(|| {
            if steep > steepest {
                Vec3::Y.slerp(normal, steepest / steep)
            } else {
                normal
            }
        })
    }

    /// True if the body can take `form` at `feet`: nothing but the ground
    /// it lies on is in the shape's place.
    fn fits(&self, feet: Vec3, form: Form) -> bool {
        let shape = BodyShape::new(self.movement, self.body, form);
        let filter = controller::query_filter(self.entity)
            .with_excluded_entities(self.ground.iter().chain([self.entity]));
        self.spatial
            .shape_intersections(
                &shape.slimmer(FIT_SHRINK),
                feet + shape.centre,
                shape.rotation,
                &filter,
            )
            .is_empty()
    }
}

/// True if a shape has to be rebuilt to become `to`.
fn differs(from: Form, to: Form) -> bool {
    match (from, to) {
        (Form::Upright { height: a }, Form::Upright { height: b }) => (a - b).abs() > 1e-4,
        (Form::Prone { rotation: a }, Form::Prone { rotation: b }) => a.angle_between(b) > 1e-4,
        _ => true,
    }
}

/// The shortest way round from one yaw to another, radians.
fn angle_between(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Moves `current` towards `target` like a critically damped spring that
/// takes about `time` seconds to get there: no step at either end.
pub fn smooth_damp(current: f32, target: f32, rate: &mut f32, time: f32, dt: f32) -> f32 {
    let omega = 2.0 / time;
    let x = omega * dt;
    let decay = 1.0 / (1.0 + x + 0.48 * x * x + 0.235 * x * x * x);
    let change = current - target;
    let carried = (*rate + omega * change) * dt;
    *rate = (*rate - omega * carried) * decay;
    let next = target + (change + carried) * decay;
    // Never past the target.
    if (target - current > 0.0) == (next > target) || (next - target).abs() < 1e-4 {
        *rate = 0.0;
        return target;
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Standing still the body leaves a small look to the head, turns on
    /// the spot to a large one until it faces it, and is never left
    /// further behind than the upper body turns; moving, it follows.
    #[test]
    fn the_body_turns_after_the_head() {
        let tuning = Movement::from_repository().look;
        let dt = 1.0 / 60.0;
        let run = |facing: &mut Facing, view: f32, still: bool, frames: usize| {
            let mut furthest = 0.0_f32;
            for _ in 0..frames {
                let off = angle_between(facing.yaw, view);
                facing.yaw += facing.follow(off, still, &tuning, dt);
                furthest = furthest.max(angle_between(facing.yaw, view).abs());
            }
            furthest
        };
        let mut facing = Facing::toward(0.0);
        // A look inside the limit is the head's.
        let near = (tuning.turn_start - 5.0).to_radians();
        run(&mut facing, near, true, 120);
        assert_eq!(facing.yaw, 0.0);
        assert!(!facing.turning);
        // Past it the body turns, at its rate, all the way.
        let far = (tuning.turn_start + 10.0).to_radians();
        run(&mut facing, far, true, 1);
        assert!(facing.turning);
        let step = tuning.turn_rate.to_radians() * dt;
        assert!((facing.yaw - step).abs() < 1e-5, "{}", facing.yaw);
        run(&mut facing, far, true, 120);
        assert!((facing.yaw - far).abs() < 2e-3 && !facing.turning);
        // And stays until the view is far round again, either way.
        run(&mut facing, far - near, true, 60);
        assert!((facing.yaw - far).abs() < 2e-3);
        // A view thrown right round takes the body with it.
        let mut facing = Facing::toward(0.0);
        let furthest = run(&mut facing, -3.0, true, 1);
        assert!(furthest <= tuning.turn.to_radians() + 1e-4, "{furthest}");
        run(&mut facing, -3.0, true, 120);
        assert!((facing.yaw + 3.0).abs() < 2e-3);
        // Moving, it faces the view within a few frames.
        let mut facing = Facing::toward(0.0);
        run(&mut facing, 0.6, false, 10);
        assert!((facing.yaw - 0.6).abs() < 2e-3 && !facing.turning);
    }

    #[test]
    fn the_stance_eases_without_overshoot() {
        let (mut height, mut rate) = (0.0, 0.0);
        let mut largest = 0.0f32;
        for tick in 0..60 {
            let next = smooth_damp(height, 1.0, &mut rate, 0.11, 1.0 / 60.0);
            assert!(next >= height && next <= 1.0, "tick {tick}: {next}");
            largest = largest.max(next - height);
            height = next;
        }
        assert_eq!(height, 1.0);
        // No tick takes more than a seventh of the way.
        assert!(largest < 0.15, "a step of {largest}");
    }

    #[test]
    fn yaw_turns_the_short_way() {
        assert!((angle_between(0.1, 6.2) + 0.1832).abs() < 1e-3);
        assert!((angle_between(6.2, 0.1) - 0.1832).abs() < 1e-3);
    }
}
