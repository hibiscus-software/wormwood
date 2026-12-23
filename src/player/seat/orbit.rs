/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The view of the vehicle from outside, for whoever sits in it: the
//! camera turns about a point above the vehicle's origin with the mouse,
//! the bare wheel sets how far off it is (while no selector is showing),
//! a sphere cast from that point keeps it out of the ground and walls,
//! and once the mouse has been still a while it turns after the vehicle,
//! in heading only. The view key swaps it with the view out of the seat;
//! on foot the key does nothing. Every number is the vehicle's data.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{Seated, wrap, yaw_of};
use crate::{
    core::Settings,
    input::Actions,
    physics::GameLayer,
    player::{CameraMode, Player, PlayerCamera, PlayerLook, camera::LOOK_RATE, interact::Interact},
    vehicle::{Definitions, Vehicle, body::VehicleBody},
    world::terrain::Heightmap,
};

/// How high the camera starts above the level of its pivot, degrees.
const START_ELEVATION: f32 = 15.0;
/// How long the camera takes to go back out once what pulled it in is
/// gone, seconds. Coming in, it is where it must be at once.
const EASE_OUT_S: f32 = 0.25;
/// The camera never comes nearer its pivot than this, metres.
const NEAREST: f32 = 0.6;

/// Where the camera is round the vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    /// The way the camera looks, radians around +Y in the world.
    pub yaw: f32,
    /// Radians above the level of the pivot.
    pub elevation: f32,
    /// Metres from the pivot, as asked for.
    pub distance: f32,
    /// Metres from the pivot, as it is: pulled in by what is in the way.
    pub shown: f32,
    /// Seconds since the mouse last moved.
    still: f32,
}

impl Orbit {
    /// Turns the camera there, as the mouse would (the films).
    pub fn turn_to(&mut self, yaw: f32, elevation: f32) {
        self.yaw = wrap(yaw);
        self.elevation = elevation;
        self.still = 0.0;
    }
}

/// The distance after the wheel has turned `notches` (up comes nearer).
pub fn zoomed(distance: f32, notches: f32, step: f32, limits: (f32, f32)) -> f32 {
    (distance - notches * step).clamp(limits.0, limits.1)
}

/// The view key: out of the seat and back into it.
pub(in crate::player) fn toggle(
    mut commands: Commands,
    actions: Res<Actions>,
    mut mode: ResMut<CameraMode>,
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, &Transform), Without<PlayerCamera>>,
    mut players: Query<(Entity, &mut Seated), With<Player>>,
    camera: Single<(Entity, &GlobalTransform, &mut Transform), With<PlayerCamera>>,
) {
    if !actions.view {
        return;
    }
    let Ok((who, mut seated)) = players.single_mut() else {
        return;
    };
    let (entity, global, mut transform) = camera.into_inner();
    match *mode {
        CameraMode::FirstPerson => {
            let Ok((vehicle, place)) = vehicles.get(seated.vehicle) else {
                return;
            };
            let Some(seating) = defs.get(vehicle.def).seating else {
                return;
            };
            // Detach in place; `orbit` puts it where it belongs.
            *transform = global.compute_transform();
            commands.entity(entity).remove::<ChildOf>();
            if seated.orbit.is_none() {
                seated.orbit = Some(Orbit {
                    yaw: yaw_of(place.rotation * Vec3::NEG_Z),
                    elevation: START_ELEVATION.to_radians(),
                    distance: seating.third_person.start,
                    shown: seating.third_person.start,
                    still: 0.0,
                });
            }
            *mode = CameraMode::ThirdPerson;
        }
        CameraMode::ThirdPerson => {
            // `view` puts it at the eyes this frame.
            commands.entity(entity).insert(ChildOf(who));
            *mode = CameraMode::FirstPerson;
        }
        CameraMode::FreeFly => return,
    }
    info!("camera mode: {:?}", *mode);
}

/// Turns, zooms and places the camera round the vehicle.
#[allow(clippy::too_many_arguments)]
pub(in crate::player) fn orbit(
    time: Res<Time>,
    (actions, settings, mode): (Res<Actions>, Res<Settings>, Res<CameraMode>),
    defs: Res<Definitions>,
    spatial: SpatialQuery,
    heightmap: Option<Res<Heightmap>>,
    vehicles: Query<(Entity, &Vehicle, &Transform, &VehicleBody), Without<PlayerCamera>>,
    mut players: Query<(Entity, &mut Seated, &Interact), With<Player>>,
    mut look: ResMut<PlayerLook>,
    mut camera: Single<&mut Transform, With<PlayerCamera>>,
) {
    if *mode != CameraMode::ThirdPerson {
        return;
    }
    let Ok((who, mut seated, interact)) = players.single_mut() else {
        return;
    };
    let Ok((entity, vehicle, place, body)) = vehicles.get(seated.vehicle) else {
        return;
    };
    let (Some(seating), Some(mut orbit)) = (defs.get(vehicle.def).seating, seated.orbit) else {
        return;
    };
    let third = seating.third_person;
    let dt = time.delta_secs();

    let controls = &settings.controls;
    let mut delta = actions.look * (LOOK_RATE * controls.mouse_sensitivity);
    if controls.invert_y {
        delta.y = -delta.y;
    }
    if delta == Vec2::ZERO {
        orbit.still += dt;
    } else {
        orbit.still = 0.0;
        orbit.yaw = wrap(orbit.yaw - delta.x);
        // Pushing the mouse away looks down on the vehicle from higher.
        orbit.elevation = (orbit.elevation + delta.y)
            .clamp(third.pitch.0.to_radians(), third.pitch.1.to_radians());
    }
    // (A film may have turned it past them.)
    orbit.elevation = orbit
        .elevation
        .clamp(third.pitch.0.to_radians(), third.pitch.1.to_radians());
    // Left alone, the camera comes round behind the vehicle, in heading
    // only and a little late.
    if orbit.still >= third.follow_after {
        let heading = yaw_of(place.rotation * Vec3::NEG_Z);
        let follow = 1.0 - (-dt * 3.0 / third.follow_seconds).exp();
        orbit.yaw = wrap(orbit.yaw + wrap(heading - orbit.yaw) * follow);
    }
    // The wheel is the selector's while that shows.
    if actions.scroll != 0.0 && !interact.selecting() {
        orbit.distance = zoomed(orbit.distance, actions.scroll, third.step, third.distance);
    }

    let pivot = place.transform_point(Vec3::Y * third.pivot_height);
    let rotation = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.elevation, 0.0);
    let back = rotation * Vec3::Z;
    let mut excluded = body.colliders.clone();
    excluded.extend([entity, who]);
    let filter = SpatialQueryFilter::from_mask(GameLayer::player_query_mask())
        .with_excluded_entities(excluded);
    let room = Dir3::new(back)
        .ok()
        .and_then(|dir| {
            spatial.cast_shape(
                &Collider::sphere(third.clearance),
                pivot,
                Quat::IDENTITY,
                dir,
                &ShapeCastConfig::from_max_distance(orbit.distance),
                &filter,
            )
        })
        .map_or(orbit.distance, |hit| hit.distance);
    // The cast has let the camera through the ground at a shallow angle
    // (found on the meadow's slope, 0.1 m under it): the terrain's own
    // height is asked as well.
    let room = heightmap
        .map_or(room, |heightmap| {
            over_ground(pivot, back, room, third.clearance, |x, z| {
                heightmap.height_at(x, z)
            })
        })
        .max(NEAREST);
    orbit.shown = if room < orbit.shown {
        room
    } else {
        orbit.shown + (room - orbit.shown) * (1.0 - (-dt / EASE_OUT_S).exp())
    };

    camera.translation = pivot + back * orbit.shown;
    camera.rotation = rotation;

    look.yaw = orbit.yaw.rem_euclid(std::f32::consts::TAU);
    look.pitch = -orbit.elevation;
    seated.orbit = Some(orbit);
}

/// How far the camera's ray is stepped when it is tried against the
/// ground, metres.
const GROUND_STEP: f32 = 0.1;

/// How far from `pivot` along `back` the camera may go, up to `room`,
/// and stay `clearance` over the ground whose height `ground` gives.
fn over_ground(
    pivot: Vec3,
    back: Vec3,
    room: f32,
    clearance: f32,
    ground: impl Fn(f32, f32) -> f32,
) -> f32 {
    let clear = |distance: f32| {
        let at = pivot + back * distance;
        at.y >= ground(at.x, at.z) + clearance
    };
    let steps = (room / GROUND_STEP).ceil() as usize;
    let mut reached = 0.0;
    for step in 1..=steps {
        let distance = (step as f32 * GROUND_STEP).min(room);
        if !clear(distance) {
            return reached;
        }
        reached = distance;
    }
    reached
}

/// Back to the body's own eyes and field of view, when the ride ends.
pub(super) fn restore(world: &mut World, who: Entity) {
    if *world.resource::<CameraMode>() == CameraMode::ThirdPerson {
        *world.resource_mut::<CameraMode>() = CameraMode::FirstPerson;
        let mut cameras = world.query_filtered::<Entity, With<PlayerCamera>>();
        if let Ok(camera) = cameras.single(world) {
            world.entity_mut(camera).insert(ChildOf(who));
        }
    }
    let fov = world.resource::<Settings>().video.fov_degrees.to_radians();
    let mut projections = world.query_filtered::<&mut Projection, With<PlayerCamera>>();
    for mut projection in projections.iter_mut(world) {
        if let Projection::Perspective(perspective) = projection.as_mut() {
            perspective.fov = fov;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The camera stops short of ground that rises to meet it, and goes
    /// all the way out over ground that does not.
    #[test]
    fn the_camera_stays_over_the_ground() {
        let pivot = Vec3::new(0.0, 1.2, 0.0);
        let back = Vec3::new(0.0, -0.17364818, 0.98480775);
        // Level: 0.25 m over it is reached 5.47 m out.
        let level = over_ground(pivot, back, 5.5, 0.25, |_, _| 0.0);
        assert!((5.3..=5.5).contains(&level), "{level}");
        // Rising 1 in 5 behind the vehicle: sooner.
        let rising = over_ground(pivot, back, 5.5, 0.25, |_, z| 0.2 * z);
        assert!((2.4..=2.6).contains(&rising), "{rising}");
        // Falling away: nothing stops it.
        let falling = over_ground(pivot, back, 5.5, 0.25, |_, z| -0.5 * z);
        assert_eq!(falling, 5.5);
    }

    /// The wheel brings the camera nearer and farther a step a notch and
    /// stops at the limits.
    #[test]
    fn the_wheel_sets_the_distance() {
        let limits = (3.0, 9.0);
        assert_eq!(zoomed(5.5, 1.0, 0.5, limits), 5.0);
        assert_eq!(zoomed(5.5, -2.0, 0.5, limits), 6.5);
        assert_eq!(zoomed(3.2, 3.0, 0.5, limits), 3.0);
        assert_eq!(zoomed(8.8, -3.0, 0.5, limits), 9.0);
    }
}
