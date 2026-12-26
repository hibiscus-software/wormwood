/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player in a vehicle's seat (handoff V4): getting in, riding,
//! changing seat and getting out.
//!
//! A seated player is carried: its physics body is switched off, and its
//! transform is the vehicle's times the seat's, written after the
//! vehicle's has been eased for the frame and again after the frame's
//! pose is on the joints, so that the hips rest on the seat's socket
//! exactly, at any frame rate. Getting in and out are blends in the
//! vehicle's frame. The view out of the seat is `view`; the one round
//! the vehicle is `orbit`. See `docs/decisions/0029-interaction-seats.md`.

mod exit;
pub mod orbit;
mod view;

use avian3d::prelude::*;
use bevy::{ecs::query::QueryFilter, prelude::*};

use super::carry::Carrying;
use super::{
    CameraMode, Eye, Facing, Locomotion, Player, PlayerCamera, PlayerLook, Posture,
    body::PlayerBody,
    camera::posed_point,
    interact::{self, InteractTuning},
    stance::{Stance, ease},
    vitals::load::Burden,
};
use crate::{
    character::skeleton::{Bone, CharacterSkeleton},
    core::Settings,
    vehicle::{
        AtTheWheel, Cab, Definitions, EngineState, Occupants, Panels, Vehicle, VehicleControls,
        VehicleDef, access::seat_frame,
    },
};

pub use orbit::Orbit;
pub(super) use view::{look, view};

/// How long a door is waited for before getting in or out that way is
/// given up, seconds.
const DOOR_WAIT_S: f32 = 3.0;
/// Someone whose feet are no more than this below a floor aboard stands
/// on it, metres.
const ABOARD_BELOW: f32 = 0.3;
/// Where the hips are taken to be before the body has been posed, from
/// the point under the feet.
const HIPS: Vec3 = Vec3::new(0.0, 0.95, 0.0);

/// How far along someone is in a seat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Standing outside while the way in opens: a panel, since when.
    Opening {
        door: usize,
        since: f32,
    },
    /// Being carried from standing to the seat.
    Entering,
    Riding,
    /// Being carried from another seat.
    Moving,
    /// Still in the seat while the way out opens: which of the seat's
    /// doors, where the feet will be (in the vehicle's frame), since when.
    Leaving {
        way: usize,
        to: Vec3,
        since: f32,
    },
    /// Being carried from the seat to standing there.
    Exiting {
        to: Vec3,
    },
}

/// The player is in, or on the way into or out of, a vehicle's seat.
#[derive(Component, Clone, Debug)]
pub struct Seated {
    pub vehicle: Entity,
    /// Index into the vehicle's `seats`.
    pub seat: usize,
    pub phase: Phase,
    /// The view from the way the seat faces, radians: x turned to the
    /// left, y up.
    pub look: Vec2,
    /// The view round the vehicle, once it has been asked for.
    pub orbit: Option<Orbit>,
    /// Where the body was when it began to be carried, in the vehicle's
    /// frame.
    from: Transform,
    /// How far it has been carried, 0 to 1.
    through: f32,
    /// The eye point as it has settled, from the point under the body.
    eye: Option<Vec3>,
}

impl Seated {
    /// In the seat and staying.
    pub fn riding(&self) -> bool {
        self.phase == Phase::Riding
    }

    /// The body is sitting, or sitting down.
    pub fn sitting(&self) -> bool {
        !matches!(self.phase, Phase::Opening { .. } | Phase::Exiting { .. })
    }
}

/// True while nobody is being carried: the player walks.
pub fn on_foot(seated: Query<(), (With<Player>, With<Seated>)>) -> bool {
    seated.is_empty()
}

/// The heading of a direction: radians around +Y, 0 down -Z, as
/// [`PlayerLook::yaw`].
pub fn yaw_of(forward: Vec3) -> f32 {
    (-forward.x).atan2(-forward.z)
}

/// An angle brought into -pi to pi.
pub(super) fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

/// Where the body's root is in the vehicle's frame, given where its
/// posed hips are from the root: on the seat, or on the way.
fn root_in_vehicle(def: &VehicleDef, place: &Transform, seated: &Seated, hips: Vec3) -> Transform {
    let frame = seat_frame(def, seated.seat);
    let sat = Transform {
        translation: frame.translation - frame.rotation * hips,
        rotation: frame.rotation,
        scale: Vec3::ONE,
    };
    let blend = |from: &Transform, to: &Transform| {
        let t = ease(seated.through);
        Transform {
            translation: from.translation.lerp(to.translation, t),
            rotation: from.rotation.slerp(to.rotation, t),
            scale: Vec3::ONE,
        }
    };
    match seated.phase {
        Phase::Opening { .. } => seated.from,
        Phase::Entering | Phase::Moving => blend(&seated.from, &sat),
        Phase::Riding | Phase::Leaving { .. } => sat,
        Phase::Exiting { to } => {
            // Standing upright in the world, facing the way the seat did.
            let ahead = place.rotation * frame.rotation * Vec3::NEG_Z;
            let upright = Quat::from_rotation_y(yaw_of(ahead));
            let stand = Transform {
                translation: to,
                rotation: place.rotation.inverse() * upright,
                scale: Vec3::ONE,
            };
            blend(&sat, &stand)
        }
    }
}

/// The joints of the body: everything but the player and the camera.
type Joints = (Without<Player>, Without<PlayerCamera>);

/// Where the posed hips are from the point under the body.
fn posed_hips<F: QueryFilter>(
    body: Option<(Entity, &CharacterSkeleton)>,
    parents: &Query<&ChildOf>,
    joints: &Query<&Transform, F>,
) -> Vec3 {
    body.and_then(|(body, skeleton)| posed_point(skeleton, Bone::Pelvis, body, parents, joints))
        .unwrap_or(HIPS)
}

type Carried<'a> = (
    &'a mut Transform,
    &'a mut Position,
    &'a mut Rotation,
    &'a Seated,
);

/// Keeps the seated body on its seat. Runs once the vehicle has been
/// placed for the frame, and again once the frame's pose is on the
/// joints.
pub(super) fn follow(
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, &Transform), Joints>,
    mut players: Query<Carried, With<Player>>,
    body: Option<Single<(Entity, &CharacterSkeleton), With<PlayerBody>>>,
    parents: Query<&ChildOf>,
    joints: Query<&Transform, Joints>,
) {
    let Ok((mut transform, mut position, mut rotation, seated)) = players.single_mut() else {
        return;
    };
    let Ok((vehicle, place)) = vehicles.get(seated.vehicle) else {
        return;
    };
    let hips = posed_hips(body.as_deref().copied(), &parents, &joints);
    let local = root_in_vehicle(defs.get(vehicle.def), place, seated, hips);
    let world = *place * local;
    if *transform != world {
        *transform = world;
    }
    // The body is switched off, but is kept where it is seen for
    // whatever asks the physics where the player is.
    position.0 = world.translation;
    *rotation = Rotation::from(world.rotation);
}

/// Gets someone into a seat: from outside through the nearest of its
/// doors, which opens first; from another seat of the same vehicle
/// straight across.
pub fn board(world: &mut World, who: Entity, vehicle: Entity, seat: usize) -> Result<(), String> {
    let gone = String::new;
    let now = world.resource::<Time>().elapsed_secs();
    let def = world.get::<Vehicle>(vehicle).ok_or_else(gone)?.def;
    let place = *world.get::<Transform>(vehicle).ok_or_else(gone)?;
    let already = world.get::<Seated>(who).cloned();
    match &already {
        Some(seated) if seated.vehicle != vehicle || !seated.riding() => return Err(gone()),
        None if world
            .get::<Posture>(who)
            .is_some_and(|posture| posture.low()) =>
        {
            return Err("Stand up first".to_owned());
        }
        // Nothing is carried into a seat in both hands.
        None if world
            .get::<Carrying>(who)
            .is_some_and(|carrying| carrying.0.is_some()) =>
        {
            return Err("Hands full".to_owned());
        }
        _ => {}
    }
    let mass = world.resource::<InteractTuning>().body_kg
        + world.get::<Burden>(who).map_or(0.0, |burden| burden.weight);
    let (frame, was, doors) = world.resource_scope(|world, defs: Mut<Definitions>| {
        let def = defs.get(def);
        if def.seating.is_none() || seat >= def.seats.len() {
            return Err(gone());
        }
        if let Some(refusal) = world
            .get::<Panels>(vehicle)
            .and_then(|panels| panels.seat_refusal(def, seat))
        {
            return Err(refusal.to_owned());
        }
        let mut occupants = world.get_mut::<Occupants>(vehicle).ok_or_else(gone)?;
        if !occupants.take(seat, who, mass) {
            return Err("Seat is taken".to_owned());
        }
        let was = already.as_ref().map(|seated| seat_frame(def, seated.seat));
        let rig = &def.access.seats[seat];
        Ok((
            seat_frame(def, seat),
            was,
            rig.doors
                .iter()
                .zip(&rig.kinds)
                .map(|(&(panel, stand), kind)| (panel, stand, kind.floor))
                .collect::<Vec<_>>(),
        ))
    })?;
    let into = place.compute_affine().inverse();
    let transform = *world.get::<Transform>(who).ok_or_else(gone)?;
    if let (Some(mut seated), Some(was)) = (already, was) {
        // The view stays where it was looking.
        let turned = (was.rotation.inverse() * frame.rotation)
            .to_euler(EulerRot::YXZ)
            .0;
        seated.look.x = wrap(seated.look.x - turned);
        seated.from = Transform {
            translation: into.transform_point3(transform.translation),
            rotation: place.rotation.inverse() * transform.rotation,
            scale: Vec3::ONE,
        };
        seated.seat = seat;
        seated.phase = Phase::Moving;
        seated.through = 0.0;
        world.entity_mut(who).insert(seated);
        return Ok(());
    }
    let facing = world.get::<Facing>(who).map_or(0.0, |facing| facing.yaw);
    let view = *world.resource::<PlayerLook>();
    let turned = Quat::from_rotation_y(facing);
    let ahead = place.rotation * frame.rotation * Vec3::NEG_Z;
    // The nearest way in: of those aboard for someone who stands aboard
    // (in a bed, handoff VT1), of the others otherwise.
    let feet = into.transform_point3(transform.translation);
    let aboard = |floor: Option<f32>| floor.is_some_and(|floor| feet.y > floor - ABOARD_BELOW);
    let stands_aboard = doors.iter().any(|&(_, _, floor)| aboard(floor));
    let (door, opens) = doors
        .iter()
        .filter(|&&(_, _, floor)| aboard(floor) == stands_aboard)
        .map(|&(panel, stand, floor)| {
            let at = Vec3::new(stand.x, floor.unwrap_or(0.0), stand.y);
            (panel, floor.is_none(), at.distance_squared(feet))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(panel, opens, _)| (panel, opens))
        .ok_or_else(gone)?;
    // From here the root carries the body's heading and the body faces
    // ahead in it: the same pose, in a frame that can tilt with the seat.
    let mut eye = None;
    if let Some(mut point) = world.get_mut::<Eye>(who) {
        point.point = turned.inverse() * point.point;
        eye = Some(point.point);
    }
    if let Some(mut facing) = world.get_mut::<Facing>(who) {
        facing.yaw = 0.0;
    }
    if let Some(mut velocity) = world.get_mut::<LinearVelocity>(who) {
        velocity.0 = Vec3::ZERO;
    }
    // The controller stops running here: a sprint it was in the middle of
    // would otherwise stay on for the whole ride.
    if let Some(mut locomotion) = world.get_mut::<Locomotion>(who) {
        locomotion.sprinting = false;
    }
    if let Some(mut root) = world.get_mut::<Transform>(who) {
        root.rotation = turned;
    }
    world
        .entity_mut(who)
        .insert((
            Seated {
                vehicle,
                seat,
                // Nothing opens for someone already aboard.
                phase: if opens {
                    Phase::Opening { door, since: now }
                } else {
                    Phase::Entering
                },
                look: Vec2::new(wrap(view.yaw - yaw_of(ahead)), view.pitch),
                orbit: None,
                from: Transform {
                    translation: into.transform_point3(transform.translation),
                    rotation: place.rotation.inverse() * turned,
                    scale: Vec3::ONE,
                },
                through: 0.0,
                eye,
            },
            // Carried from here on: nothing collides with the body, and
            // the door it stands before does not stop against it.
            RigidBodyDisabled,
            ColliderDisabled,
        ))
        .remove::<TransformInterpolation>();
    Ok(())
}

/// Puts someone in a seat without the door (the debug panel, the films).
pub fn put_in(world: &mut World, who: Entity, vehicle: Entity, seat: usize) -> Result<(), String> {
    board(world, who, vehicle, seat)?;
    if let Some(mut seated) = world.get_mut::<Seated>(who)
        && matches!(seated.phase, Phase::Opening { .. })
    {
        seated.phase = Phase::Entering;
    }
    Ok(())
}

/// Starts getting out: the first of the seat's ways out with room to
/// stand opens, and the body follows once it has.
pub fn get_out(world: &mut World, who: Entity) -> Result<(), String> {
    let gone = String::new;
    let seated = world
        .get::<Seated>(who)
        .filter(|seated| seated.riding())
        .cloned()
        .ok_or_else(gone)?;
    let def = world.get::<Vehicle>(seated.vehicle).ok_or_else(gone)?.def;
    let limit = world
        .resource::<Definitions>()
        .get(def)
        .seating
        .map_or(f32::INFINITY, |seating| seating.exit_below_kmh);
    let speed = world
        .get::<EngineState>(seated.vehicle)
        .map(|state| state.speed)
        .or_else(|| {
            world
                .get::<LinearVelocity>(seated.vehicle)
                .map(|velocity| velocity.0.length())
        })
        .unwrap_or(0.0);
    if speed.abs() * 3.6 > limit {
        return Err("Moving too fast".to_owned());
    }
    leave_by(world, who, 0)
}

/// Looks for a way out from the `start`th of the seat's doors on.
fn leave_by(world: &mut World, who: Entity, start: usize) -> Result<(), String> {
    let now = world.resource::<Time>().elapsed_secs();
    let seated = world.get::<Seated>(who).cloned().ok_or(String::new())?;
    let found = world
        .run_system_cached_with(exit::find, (who, seated.vehicle, seated.seat, start))
        .ok()
        .flatten();
    let mut seated = world.get_mut::<Seated>(who).ok_or(String::new())?;
    match found {
        Some((way, to)) => {
            seated.phase = Phase::Leaving {
                way,
                to,
                since: now,
            };
            Ok(())
        }
        None => {
            seated.phase = Phase::Riding;
            Err("No room to get out".to_owned())
        }
    }
}

/// Puts someone out at once, beside the vehicle where there is room and
/// where they are otherwise (the debug panel; a vehicle that is gone).
pub fn eject(world: &mut World, who: Entity) {
    let Some(seated) = world.get::<Seated>(who).cloned() else {
        return;
    };
    let found = world
        .run_system_cached_with(exit::find, (who, seated.vehicle, seated.seat, 0))
        .ok()
        .flatten();
    let feet = match (found, world.get::<Transform>(seated.vehicle)) {
        (Some((_, to)), Some(place)) => place.transform_point(to),
        // Where they were: the ground is the controller's to find.
        _ => world
            .get::<Transform>(who)
            .map_or(Vec3::ZERO, |transform| transform.translation),
    };
    unseat(world, who, feet);
}

/// Ends the ride: the body stands at `feet`, its own again.
fn unseat(world: &mut World, who: Entity, feet: Vec3) {
    let Ok(mut player) = world.get_entity_mut(who) else {
        return;
    };
    let Some(seated) = player.take::<Seated>() else {
        return;
    };
    let root = player
        .get::<Transform>()
        .map_or(Quat::IDENTITY, |t| t.rotation);
    let yaw = yaw_of(root * Vec3::NEG_Z);
    if let Some(mut eye) = player.get_mut::<Eye>() {
        eye.point = root * eye.point;
    }
    if let Some(mut facing) = player.get_mut::<Facing>() {
        facing.yaw = yaw.rem_euclid(std::f32::consts::TAU);
    }
    if let Some(mut velocity) = player.get_mut::<LinearVelocity>() {
        velocity.0 = Vec3::ZERO;
    }
    player
        .insert((
            Transform::from_translation(feet),
            Position(feet),
            Rotation::default(),
            TransformInterpolation,
        ))
        .remove::<(RigidBodyDisabled, ColliderDisabled)>();
    if let Some(mut occupants) = world.get_mut::<Occupants>(seated.vehicle) {
        occupants.leave(who);
    }
    // Under something low (a bed's cover) the body comes off the seat
    // crouched.
    if world
        .run_system_cached_with(exit::upright, (who, feet))
        .is_ok_and(|room| !room)
        && let Some(mut stance) = world.get_mut::<Stance>(who)
    {
        stance.height = 1.0;
        stance.wanted = 1.0;
    }
    orbit::restore(world, who);
}

/// Carries the phases on: waits for doors, counts the blends, and ends
/// the ride when the body stands outside.
pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<Definitions>,
    mut vehicles: Query<(&Vehicle, &mut Panels)>,
    mut players: Query<(Entity, &mut Seated), With<Player>>,
) {
    let Ok((who, mut seated)) = players.single_mut() else {
        return;
    };
    let Ok((vehicle, mut panels)) = vehicles.get_mut(seated.vehicle) else {
        // The vehicle is gone from under them.
        commands.queue(move |world: &mut World| eject(world, who));
        return;
    };
    let def = defs.get(vehicle.def);
    let Some(seating) = def.seating else {
        return;
    };
    let (now, dt) = (time.elapsed_secs(), time.delta_secs());
    let carry = |seated: &mut Seated, seconds: f32| {
        seated.through = (seated.through + dt / seconds).min(1.0);
        seated.through >= 1.0
    };
    match seated.phase {
        Phase::Opening { door, since } => {
            if panels.open_through(def, door) {
                seated.phase = Phase::Entering;
                seated.through = 0.0;
            } else if now - since > DOOR_WAIT_S {
                commands.queue(move |world: &mut World| {
                    let feet = world
                        .get::<Transform>(who)
                        .map_or(Vec3::ZERO, |transform| transform.translation);
                    unseat(world, who, feet);
                    interact::refuse(world, who, "No room to get in");
                });
            }
        }
        Phase::Entering => {
            if carry(&mut seated, seating.enter_seconds) {
                seated.phase = Phase::Riding;
            }
        }
        Phase::Moving => {
            if carry(&mut seated, seating.move_seconds) {
                seated.phase = Phase::Riding;
            }
        }
        Phase::Riding => {}
        Phase::Leaving { way, to, since } => {
            let rig = &def.access.seats[seated.seat];
            let (door, _) = rig.doors[way];
            // A way aboard is through nothing, and one that does not
            // open by itself was open when it was chosen.
            let kind = rig.kinds[way];
            if kind.floor.is_some() || !kind.opens || panels.open_through(def, door) {
                seated.phase = Phase::Exiting { to };
                seated.through = 0.0;
            } else if now - since > DOOR_WAIT_S {
                // That door will not open: the next way out.
                commands.queue(move |world: &mut World| {
                    if let Err(why) = leave_by(world, who, way + 1) {
                        interact::refuse(world, who, why);
                    }
                });
            }
        }
        Phase::Exiting { to } => {
            if carry(&mut seated, seating.exit_seconds) {
                let vehicle = seated.vehicle;
                commands.queue(move |world: &mut World| {
                    let feet = world
                        .get::<Transform>(vehicle)
                        .map_or(to, |place| place.transform_point(to));
                    unseat(world, who, feet);
                });
            }
        }
    }
}

/// Says which vehicle the player drives: the one whose driving seat it
/// rides in (handoff V5). In any other seat, and while getting in or
/// out, it drives nothing. What the controls of the vehicle the keys
/// drive refuse is passed on to the prompt.
#[allow(clippy::too_many_arguments)]
pub(super) fn at_the_wheel(
    time: Res<Time>,
    defs: Res<Definitions>,
    tuning: Res<InteractTuning>,
    mut at: ResMut<AtTheWheel>,
    settings: Option<Res<Settings>>,
    vehicles: Query<(&Vehicle, &Cab)>,
    engines: Query<(&VehicleControls, &EngineState)>,
    mut players: Query<(Option<&Seated>, &mut interact::Interact), With<Player>>,
    mut told_until: Local<f32>,
) {
    let Ok((seated, mut prompt)) = players.single_mut() else {
        if at.seated.is_some() {
            at.seated = None;
        }
        return;
    };
    let driving = seated.filter(|seated| seated.riding()).and_then(|seated| {
        let (vehicle, _) = vehicles.get(seated.vehicle).ok()?;
        let def = defs.get(vehicle.def);
        (def.chassis.is_some() && def.driving_seat() == Some(seated.seat)).then_some(seated.vehicle)
    });
    if at.seated != driving {
        // Sitting down at the wheel of an engine that is off, the driver
        // is told which key starts it; getting out with the handbrake
        // off, that it is off (handoff VT1c).
        let hints = |vehicle: Entity| {
            let (kind, _) = vehicles.get(vehicle).ok()?;
            let chassis = defs.get(kind.def).chassis.as_ref()?;
            let (controls, state) = engines.get(vehicle).ok()?;
            Some((&chassis.controls.ignition.hints, controls, state))
        };
        if let Some((hints, _, state)) = driving.and_then(hints)
            && !state.running
        {
            let key = settings.as_ref().map_or(KeyCode::KeyI, |settings| {
                settings.controls.vehicle_keys.ignition
            });
            let text = hints
                .hold_to_start
                .replace("{key}", &crate::ui::menus::settings::key_name(key));
            prompt.refuse(text, time.elapsed_secs(), &tuning);
        } else if let Some((hints, controls, _)) = at.seated.and_then(hints)
            && driving.is_none()
            && !controls.handbrake
        {
            prompt.refuse(hints.handbrake_off.clone(), time.elapsed_secs(), &tuning);
        }
        at.seated = driving;
    }
    let refused = at
        .vehicle()
        .and_then(|vehicle| vehicles.get(vehicle).ok())
        // With the shifter held the overlay says it itself.
        .filter(|(_, cab)| cab.knob.is_none())
        .and_then(|(_, cab)| cab.refused.as_ref());
    if let Some(refused) = refused
        && refused.until != *told_until
    {
        *told_until = refused.until;
        prompt.refuse(refused.text.clone(), time.elapsed_secs(), &tuning);
    }
}

/// The field of view a seat asks for, as a share of the player's setting.
pub(super) fn fov(
    settings: Res<Settings>,
    mode: Res<CameraMode>,
    defs: Res<Definitions>,
    vehicles: Query<&Vehicle>,
    players: Query<&Seated, With<Player>>,
    mut cameras: Query<&mut Projection, With<PlayerCamera>>,
) {
    let Ok(seated) = players.single() else {
        return;
    };
    let Some(seating) = vehicles
        .get(seated.vehicle)
        .ok()
        .and_then(|vehicle| defs.get(vehicle.def).seating)
    else {
        return;
    };
    let scale = match *mode {
        CameraMode::ThirdPerson => seating.third_person.fov_scale,
        _ => seating.first_person.fov_scale,
    };
    let wanted = (settings.video.fov_degrees * scale).to_radians();
    for mut projection in &mut cameras {
        let stale = matches!(&*projection, Projection::Perspective(p) if p.fov != wanted);
        if stale && let Projection::Perspective(perspective) = projection.as_mut() {
            perspective.fov = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    fn seated(seat: usize, phase: Phase, through: f32) -> Seated {
        Seated {
            vehicle: Entity::PLACEHOLDER,
            seat,
            phase,
            look: Vec2::ZERO,
            orbit: None,
            from: Transform::from_xyz(-1.45, 0.0, 0.3),
            through,
            eye: None,
        }
    }

    /// Riding, the hips are on the seat's socket whatever the pose says
    /// of where the hips are; the blends begin and end where they should.
    #[test]
    fn the_hips_rest_on_the_socket() {
        let def = jeep_def();
        let place = Transform::from_xyz(40.0, 3.0, -7.0).with_rotation(Quat::from_euler(
            EulerRot::YXZ,
            1.1,
            0.2,
            -0.15,
        ));
        for (seat, _) in def.seats.iter().enumerate() {
            let frame = seat_frame(def, seat);
            for hips in [HIPS, Vec3::new(0.02, 0.52, -0.08)] {
                let root = root_in_vehicle(def, &place, &seated(seat, Phase::Riding, 0.0), hips);
                assert!(root.transform_point(hips).distance(frame.translation) < 1e-5);
                assert!(root.rotation.angle_between(frame.rotation) < 1e-3);
            }
        }
        let driver = def.seat("driver").unwrap();
        let start = root_in_vehicle(def, &place, &seated(driver, Phase::Entering, 0.0), HIPS);
        assert!(start.translation.distance(Vec3::new(-1.45, 0.0, 0.3)) < 1e-5);
        let end = root_in_vehicle(def, &place, &seated(driver, Phase::Entering, 1.0), HIPS);
        let sat = root_in_vehicle(def, &place, &seated(driver, Phase::Riding, 0.0), HIPS);
        assert!(end.translation.distance(sat.translation) < 1e-5);
        // Getting out ends upright in the world on the place found.
        let to = Vec3::new(-1.45, 0.02, 0.3);
        let out = root_in_vehicle(
            def,
            &place,
            &seated(driver, Phase::Exiting { to }, 1.0),
            HIPS,
        );
        assert!(out.translation.distance(to) < 1e-5);
        let up = place.rotation * out.rotation * Vec3::Y;
        assert!(up.distance(Vec3::Y) < 1e-4, "{up}");
    }

    #[test]
    fn headings_wrap() {
        assert!((yaw_of(Vec3::NEG_Z)).abs() < 1e-6);
        assert!((yaw_of(Vec3::NEG_X) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((wrap(3.5) - (3.5 - std::f32::consts::TAU)).abs() < 1e-6);
        assert!((wrap(-0.2) + 0.2).abs() < 1e-6);
    }
}
