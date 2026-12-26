/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The shoulder on what is held to it (handoff 12c): the butt of a rifle
//! that is placed from the view, not from the arms.
//!
//! A rifle at the eye is where the sight line has it, whatever the body
//! under the view is doing; the takes have its butt in the pocket of
//! the right shoulder only where the look is level. [`seat`] turns the
//! chest (the two highest joints of the spine, by equal parts) and then
//! the right collar bone, each within a limit, so that the pocket meets
//! the butt. The head is turned back by as much, at the neck, so it
//! looks where it did, and what the turn carries the eyes is held
//! inside a reach: the chest gives way before the head leaves the view.
//!
//! It runs after the feet and before the arms are bent to the rifle
//! (`IkSystems::Shoulder`): the hands follow the shoulders, not the
//! other way round. Nothing here knows of rifles: whoever owns the
//! thing in the hands says where its butt is ([`ShoulderTarget`]).

use bevy::prelude::*;

use crate::character::{
    procedural::eyes,
    skeleton::{
        BodyJoints, Bone, CharacterSkeleton, Joints, NECK_JOINTS, SPINE_JOINTS, Side, in_world,
    },
};

/// The most the chest is turned from where the take and the look have
/// it, radians: the two joints between them.
pub const CHEST_TURN: f32 = 30.0 * std::f32::consts::PI / 180.0;
/// The most the collar bone is turned from where the take has it.
pub const COLLAR_TURN: f32 = 15.0 * std::f32::consts::PI / 180.0;
/// The most the collar bone lifts the shoulder joint, metres: a rifle
/// is not shrugged up to.
pub const SHOULDER_LIFT: f32 = 0.02;

/// The joints of the chest that are turned, from the lower up.
const CHEST: [Bone; 2] = [Bone::Spine(SPINE_JOINTS - 1), Bone::Spine(SPINE_JOINTS)];
/// Times the chest and the collar bone are gone over.
const ROUNDS: usize = 3;

/// What a character's right shoulder is held to, by whoever owns what
/// is in its hands.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShoulderTarget {
    /// The thing, a child of the character; none, and `butt` is in the
    /// character's own space.
    pub relative_to: Option<Entity>,
    /// The butt, in the thing's own space.
    pub butt: Vec3,
    /// The pocket of the shoulder, in the space of the right collar
    /// bone.
    pub pocket: Vec3,
    /// How far the eyes may be carried, metres: over the ground, and up
    /// or down.
    pub eye_reach: Vec2,
    /// How much of it is done, 0 to 1.
    pub weight: f32,
    /// Where the butt was from the eye the view goes by the frame
    /// before, in the view's frame with its roll taken out, and that
    /// roll: for the layers that pose the body before the thing is
    /// placed (`procedural::Shouldered`).
    pub from_view: Option<(Vec3, Quat)>,
}

/// What became of a character's shoulder target this frame.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShoulderSeated(pub Option<Seated>);

/// What [`seat`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seated {
    /// How far the pocket is left from the butt, metres.
    pub off: f32,
    /// How far the chest and the collar bone were turned, radians.
    pub chest: f32,
    pub collar: f32,
    /// How far the point between the eyes was carried.
    pub eye: Vec3,
}

/// A turn held to an angle.
fn within(turn: Quat, most: f32) -> Quat {
    let (axis, angle) = turn.to_axis_angle();
    // The short way round.
    let angle = if angle > std::f32::consts::PI {
        angle - std::f32::consts::TAU
    } else {
        angle
    };
    if angle.abs() <= most {
        turn
    } else {
        Quat::from_axis_angle(axis, most.copysign(angle))
    }
}

/// The joints [`seat`] turns, as they are.
fn kept(joints: &impl Joints) -> Option<Vec<(Bone, Transform)>> {
    CHEST
        .into_iter()
        .chain([Bone::Clavicle(Side::Right)])
        .chain((1..=NECK_JOINTS).map(Bone::Neck))
        .chain([Bone::Head])
        .map(|bone| Some((bone, joints.local(bone)?)))
        .collect()
}

/// Where the pocket of the shoulder is, in the character's own space.
fn pocket_at(joints: &impl Joints, pocket: Vec3) -> Option<Vec3> {
    Some(
        joints
            .placed(Bone::Clavicle(Side::Right))?
            .transform_point3(pocket),
    )
}

/// One go at it, with the chest's limit `chest`.
fn turn_to(
    joints: &mut impl Joints,
    butt: Vec3,
    pocket: Vec3,
    chest: f32,
) -> Option<(f32, f32, f32)> {
    let collar = Bone::Clavicle(Side::Right);
    let head = joints.rotation(Bone::Head)?;
    let was_collar = joints.local(collar)?.rotation;
    let shoulder = joints.position(Bone::UpperArm(Side::Right))?;
    // What each joint has been turned so far, in the character's space.
    let mut made = [Quat::IDENTITY; 3];
    let most = [chest * 0.5, chest * 0.5, COLLAR_TURN];
    for _ in 0..ROUNDS {
        for (at, bone) in CHEST.into_iter().chain([collar]).enumerate() {
            let about = joints.position(bone)?;
            let now = pocket_at(joints, pocket)?;
            let (Some(from), Some(to)) = (
                (now - about).try_normalize(),
                (butt - about).try_normalize(),
            ) else {
                continue;
            };
            let whole = within(Quat::from_rotation_arc(from, to) * made[at], most[at]);
            joints.turn(bone, whole * made[at].inverse())?;
            made[at] = whole;
        }
    }
    // A shoulder is not shrugged up to the stock: the collar bone gives
    // back what lifts the joint past its limit.
    let lifted = joints.position(Bone::UpperArm(Side::Right))?.y - shoulder.y;
    if lifted > SHOULDER_LIFT {
        let about = joints.position(collar)?;
        let arm = joints.position(Bone::UpperArm(Side::Right))? - about;
        let flat = Vec2::new(arm.x, arm.z).length();
        let wanted = (arm.y - (lifted - SHOULDER_LIFT)).clamp(-arm.length(), arm.length());
        // Down about the axis square to the collar bone and the upright.
        if let Some(axis) = arm.cross(Vec3::Y).try_normalize() {
            let down = arm.y.atan2(flat) - (wanted / arm.length()).asin();
            joints.turn(collar, Quat::from_axis_angle(axis, -down))?;
        }
    }
    // The head looks where it did: the neck takes the chest's turn out.
    for n in 1..=NECK_JOINTS {
        let now = joints.rotation(Bone::Head)?;
        let back = (head * now.inverse()).normalize();
        let part = 1.0 / f32::from(NECK_JOINTS - n + 1);
        joints.turn(Bone::Neck(n), Quat::IDENTITY.slerp(back, part))?;
    }
    joints.face(Bone::Head, head)?;
    let off = pocket_at(joints, pocket)?.distance(butt);
    let chest = (made[1] * made[0]).to_axis_angle().1;
    let collar = joints.local(collar)?.rotation.angle_between(was_collar);
    Some((off, chest, collar))
}

/// Turns the chest and the right collar bone so that the pocket of the
/// shoulder (`pocket`, in the collar bone's space) meets `butt` (in the
/// character's own), as far as `weight` and as their limits let them,
/// and with the eyes carried no further than `eye_reach` (over the
/// ground, and up or down). Nothing where the pose has not the joints.
pub fn seat(
    joints: &mut impl Joints,
    butt: Vec3,
    pocket: Vec3,
    eye_reach: Vec2,
    weight: f32,
) -> Option<Seated> {
    let weight = weight.clamp(0.0, 1.0);
    let before = eyes(joints)?;
    let pocket_now = pocket_at(joints, pocket)?;
    if weight == 0.0 {
        return Some(Seated {
            off: pocket_now.distance(butt),
            ..default()
        });
    }
    let wanted = pocket_now.lerp(butt, weight);
    let was = kept(joints)?;
    let inside = |carried: Vec3| {
        Vec2::new(carried.x, carried.z).length() <= eye_reach.x + 1e-4
            && carried.y.abs() <= eye_reach.y + 1e-4
    };
    // The chest gives way where it would take the head out of the view:
    // its limit is halved until the eyes are inside their reach.
    let mut chest = CHEST_TURN;
    let mut done = turn_to(joints, wanted, pocket, chest)?;
    for _ in 0..4 {
        if inside(eyes(joints)? - before) {
            break;
        }
        for (bone, local) in &was {
            joints.set_local(*bone, *local);
        }
        chest *= 0.5;
        done = turn_to(joints, wanted, pocket, chest)?;
    }
    if !inside(eyes(joints)? - before) {
        for (bone, local) in &was {
            joints.set_local(*bone, *local);
        }
        done = turn_to(joints, wanted, pocket, 0.0)?;
    }
    let (_, chest, collar) = done;
    let off = pocket_at(joints, pocket)?.distance(butt);
    Some(Seated {
        off,
        chest,
        collar,
        eye: eyes(joints)? - before,
    })
}

type Seating<'a> = (
    Entity,
    &'a CharacterSkeleton,
    &'a ShoulderTarget,
    &'a mut ShoulderSeated,
);

/// Seats each character's shoulder on its target.
pub(in crate::character) fn seat_shoulders(
    mut bodies: Query<Seating>,
    parents: Query<&ChildOf>,
    mut transforms: Query<&'static mut Transform>,
) {
    for (body, skeleton, target, mut seated) in &mut bodies {
        let mut next = None;
        if target.weight > 0.0 {
            // The butt in the character's own space, as the thing
            // stands now.
            let butt = match target.relative_to {
                Some(thing) => in_world(body, &parents, &transforms)
                    .zip(in_world(thing, &parents, &transforms))
                    .map(|(character, thing)| {
                        (character.inverse() * thing).transform_point3(target.butt)
                    }),
                None => Some(target.butt),
            };
            if let (Some(butt), Some(mut joints)) = (
                butt,
                BodyJoints::new(body, skeleton, &parents, &mut transforms),
            ) {
                next = seat(
                    &mut joints,
                    butt,
                    target.pocket,
                    target.eye_reach,
                    target.weight,
                );
            }
        }
        if seated.0 != next {
            seated.0 = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::bench;

    /// A butt a few centimetres from the pocket of the shoulder, each
    /// way: the chest and the collar bone bring the pocket to it, the
    /// head looks where it did, the eyes stay inside their reach, and
    /// with no weight nothing moves. One out of all reach is gone to as
    /// far as the limits allow, and no further.
    #[test]
    fn the_pocket_goes_to_the_butt() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let pocket = Vec3::new(-0.096, 0.144, -0.063);
        let reach = Vec2::new(0.06, 0.04);
        for (name, body) in &bodies {
            let was = clips.pose(body, "idle", 0.0);
            let collar = was.placed(Bone::Clavicle(Side::Right)).unwrap();
            let at = collar.transform_point3(pocket);
            let head = was.rotation(Bone::Head).unwrap();
            for by in [
                Vec3::new(0.0, 0.015, 0.0),
                Vec3::new(0.0, -0.04, 0.0),
                Vec3::new(0.03, 0.0, 0.03),
                Vec3::new(-0.02, 0.01, -0.02),
            ] {
                let mut pose = was.clone();
                let done = seat(&mut pose, at + by, pocket, reach, 1.0).unwrap();
                assert!(done.off < 0.02, "{name} {by}: {} m off", done.off);
                let turned = pose.rotation(Bone::Head).unwrap().angle_between(head);
                assert!(turned < 1e-3, "{name} {by}: the head turned {turned}");
                assert!(
                    done.eye.xz().length() <= reach.x + 1e-3 && done.eye.y.abs() <= reach.y + 1e-3,
                    "{name} {by}: the eyes went {}",
                    done.eye
                );
                assert!(done.chest <= CHEST_TURN + 1e-3 && done.collar <= COLLAR_TURN + 1e-3);
                // Half the weight is half the way.
                let mut half = was.clone();
                let done = seat(&mut half, at + by, pocket, reach, 0.5).unwrap();
                assert!(
                    (done.off - by.length() * 0.5).abs() < 0.004,
                    "{name} {by}: {} m off at half",
                    done.off
                );
                // None is none.
                let mut none = was.clone();
                seat(&mut none, at + by, pocket, reach, 0.0).unwrap();
                let moved = none
                    .position(Bone::Hand(Side::Right))
                    .unwrap()
                    .distance(was.position(Bone::Hand(Side::Right)).unwrap());
                assert!(moved < 1e-6, "{name}");
            }
            // Far off: as far as the limits let it, the eyes still in
            // their reach and the shoulder not lifted past its limit.
            let mut pose = was.clone();
            let far = at + Vec3::new(0.1, 0.4, 0.5);
            let done = seat(&mut pose, far, pocket, reach, 1.0).unwrap();
            assert!(done.off > 0.2, "{name}");
            assert!(done.chest <= CHEST_TURN + 1e-3 && done.collar <= COLLAR_TURN + 1e-3);
            assert!(done.eye.xz().length() <= reach.x + 1e-3 && done.eye.y.abs() <= reach.y + 1e-3);
            let lift = pose.position(Bone::UpperArm(Side::Right)).unwrap().y
                - was.position(Bone::UpperArm(Side::Right)).unwrap().y;
            assert!(lift <= SHOULDER_LIFT + 1e-3, "{name}: lifted {lift}");
        }
    }
}
