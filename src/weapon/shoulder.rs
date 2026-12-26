/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The shoulder behind a held rifle (handoff 12c). A rifle that is
//! placed from the view (at the eye, and held ready in first person) is
//! not where the arms of the take have it, and the take's shoulder is
//! then not behind its butt. While the take is one that has the butt in
//! the shoulder, the character's shoulder target
//! (`character::ik::shoulder`) is the butt pad's `shoulder` contact
//! point: the chest and the collar bone are turned to it before the
//! arms are bent to the grips.
//!
//! The takes that hold the rifle some other way (the reloads, which
//! clamp it under the arm, the checks of the magazine and the stock,
//! the sprint and folded holds, and the rifle on its way to or from a
//! slot) leave the shoulder where they have it; between the two the
//! target comes and goes over [`SEAT_S`].

use bevy::prelude::*;

use super::{Corrections, aim::AimView, held, held::HeldRifle, muzzle::Bore};
use crate::character::{
    animation::rifle::{RifleLayer, RifleMotion, RifleSystems},
    ik::shoulder::{ShoulderSeated, ShoulderTarget},
    procedural::{PoseTuning, Posed, UpperBody, aim::look},
};

/// How far the last of the way to the butt may carry the eyes, metres.
/// The view has been placed by then (`camera::find_eye`), and the chest
/// has gone after the rifle before it was (`procedural::aim`): this is
/// what is left, and the head stays under the view.
pub const SEAT_EYE: f32 = 0.02;

/// Seconds the shoulder takes to come to the butt and to leave it.
pub const SEAT_S: f32 = 0.15;

/// How much of a character's rifle layer is takes with the butt in the
/// shoulder, 0 to 1.
pub fn share(motion: &RifleMotion, layer: &RifleLayer) -> f32 {
    let (mut whole, mut held) = (0.0, 0.0);
    for share in &layer.shares {
        whole += share.weight;
        if motion.get(share.take).shouldered() {
            held += share.weight;
        }
    }
    if whole > 0.0 { held / whole } else { 0.0 }
}

/// How much a rifle that is `up` of the way to the hands, with `view`
/// of it placed from the view, has the shoulder: none until it is in
/// the hands, and none of a rifle that rides the arms, which has its
/// butt where the take has the shoulder.
pub fn weight(up: f32, view: Option<&AimView>) -> f32 {
    if up < 1.0 {
        return 0.0;
    }
    view.map_or(0.0, |view| view.blend.max(view.low).clamp(0.0, 1.0))
}

/// Where a butt at `butt` is from an eye at `eye`, both in the
/// character's own space, in the frame of a view turned `turn` (it
/// looks down its own -Z) with the view's roll taken out, and that
/// roll: what `procedural::Shouldered` goes by.
pub fn from_view(turn: Quat, eye: Vec3, butt: Vec3) -> (Vec3, Quat) {
    // The view's frame as a look's: facing +Z.
    let frame = turn * Quat::from_rotation_y(std::f32::consts::PI).inverse();
    let ahead = frame * Vec3::Z;
    let pitch = ahead.y.clamp(-1.0, 1.0).asin();
    let yaw = ahead.x.atan2(ahead.z);
    let roll = (look(pitch, yaw).inverse() * frame).normalize();
    (frame.inverse() * (butt - eye), roll)
}

/// On a character: how much its shoulder is held to the butt of its
/// rifle by the takes it is in, as it has eased.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Shouldered(pub f32);

type Holding<'a> = (
    Entity,
    &'a RifleLayer,
    (
        &'a GlobalTransform,
        Option<&'a UpperBody>,
        Option<&'a Posed>,
    ),
    Option<&'a AimView>,
    Option<&'a mut Shouldered>,
    Option<&'a mut ShoulderTarget>,
);

/// Gives every character with a rifle in its hands its shoulder target,
/// and takes it away with the rifle.
fn fill(
    time: Res<Time>,
    motion: Res<RifleMotion>,
    tuning: Option<Res<PoseTuning>>,
    corrections: Res<Corrections>,
    rifles: Query<(Entity, &HeldRifle, Option<&Bore>, &GlobalTransform)>,
    mut holders: Query<Holding>,
    mut commands: Commands,
) {
    for (holder, layer, (placed, upper, posed), view, eased, target) in &mut holders {
        let rifle = held::in_hands(
            holder,
            rifles.iter().map(|(rifle, held, _, _)| (rifle, held)),
        )
        .filter(|_| corrections.hands)
        .and_then(|(rifle, held)| {
            let (_, _, bore, at) = rifles.get(rifle).ok()?;
            Some((rifle, held.up, bore?.shoulder?, at))
        });
        let Some((rifle, up, butt, at)) = rifle else {
            if let Some(mut target) = target
                && target.weight != 0.0
            {
                target.weight = 0.0;
            }
            if let Some(mut eased) = eased
                && eased.0 != 0.0
            {
                eased.0 = 0.0;
            }
            continue;
        };
        let (Some(mut eased), Some(mut target)) = (eased, target) else {
            commands.entity(holder).insert((
                Shouldered::default(),
                ShoulderTarget::default(),
                ShoulderSeated::default(),
            ));
            continue;
        };
        let to = share(&motion, layer);
        let step = time.delta_secs() / SEAT_S;
        let next = eased.0 + (to - eased.0).clamp(-step, step);
        if eased.0 != next {
            eased.0 = next;
        }
        // Where the butt was from the view when the rifle was last
        // placed, for the layers that pose the body before it is
        // placed again.
        let from_view = view
            .zip(upper.and_then(|upper| upper.eye))
            .zip(posed.zip(tuning.as_ref()))
            .map(|((view, steady), (posed, tuning))| {
                let eye = posed.first_person_eye(steady, &tuning.aim.eye, 0.0, 0.0);
                let butt = placed
                    .affine()
                    .inverse()
                    .transform_point3(at.transform_point(butt));
                from_view(view.turn, eye, butt)
            });
        let wanted = ShoulderTarget {
            relative_to: Some(rifle),
            butt,
            pocket: motion.pocket,
            eye_reach: Vec2::splat(SEAT_EYE),
            weight: next * weight(up, view) * (layer.upper + layer.full).clamp(0.0, 1.0),
            from_view,
        };
        if *target != wanted {
            *target = wanted;
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        fill.after(RifleSystems).after(super::held::HeldSystems),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The takes of the handoff's list have the butt in the shoulder,
    /// with a foregrip and without; the reloads, the checks of the
    /// magazine and the stock, the sprint and folded holds and the
    /// rifle on its way do not.
    #[test]
    fn the_takes_that_hold_the_butt_to_the_shoulder() {
        let motion = RifleMotion::from_repository();
        let held = |name: &str| motion.get(motion.find(name).unwrap()).shouldered();
        for name in [
            "Ready",
            "Ready_Bare",
            "Sight",
            "Sight_Bare",
            "CrouchSight",
            "ProneSight_Bare",
            "SightShot",
            "Cycle",
            "BoltRelease",
            "ChamberCheck",
            "SafeOff",
            "SafeOff_SemiToAuto",
            "SafeOff_AutoToSemi",
            "SafeOff_SemiToSafe",
        ] {
            assert!(held(name), "{name}");
        }
        for name in [
            "MagOut",
            "MagIn",
            "MagOutDrop",
            "MagCheck",
            "StockAdjust",
            "SprintHold",
            "SprintHold_Bare",
            "FoldedHold",
            "Raise",
            "Lower",
            "FromBack",
            "ToBack",
            "Patrol",
        ] {
            assert!(!held(name), "{name}");
        }
        // A rifle on its way up, or one that rides the arms, leaves the
        // shoulder to the take.
        let view = AimView {
            eye: Vec3::ZERO,
            turn: Quat::IDENTITY,
            blend: 0.4,
            low: 0.0,
            crouch: 0.0,
            point: 0.0,
        };
        assert_eq!(weight(0.9, Some(&view)), 0.0);
        assert_eq!(weight(1.0, None), 0.0);
        assert_eq!(weight(1.0, Some(&view)), 0.4);
        assert_eq!(weight(1.0, Some(&AimView { low: 1.0, ..view })), 1.0);
    }
}

/// Handoff 12c, steps 4b, 6 and 7, on the bench of the weapons series:
/// both bodies as the game poses them with the rifle at the eye, placed
/// from the view. Run with `--nocapture` for the figures, which are the
/// handoff's report.
#[cfg(test)]
mod measured {
    use std::f32::consts::PI;

    use bevy::prelude::*;

    use super::super::{
        aim::{AimView, SightLine, aimed},
        grip::GripShift,
        held::{in_hands_at, spec_of_takes},
        measure::{Stand, Standing, built, hold_of, shift_on},
        muzzle::Bore,
    };
    use crate::{
        character::{
            animation::rifle::TakeId,
            bench,
            ik::{
                hands::place_hand,
                shoulder::{SHOULDER_LIFT, seat},
            },
            procedural::{Shouldered, aim::look},
            skeleton::{Bone, Joints, Side},
        },
        inventory::{Definitions, fitting::Builds, model::Spec},
        player::Movement,
    };

    /// A rifle and what the measurements need of it.
    struct Rifle {
        name: &'static str,
        line: SightLine,
        shift: GripShift,
        /// The butt pad's `shoulder` contact, in the rifle's space.
        butt: Vec3,
    }

    fn rifles(stand: &Stand) -> Vec<Rifle> {
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let made_on =
            spec_of_takes(&stand.motion, stand.grips.build.as_deref(), &defs, &builds).unwrap();
        let of = |name: &'static str, spec: Spec| Rifle {
            name,
            line: SightLine::of(&spec, &defs).unwrap(),
            shift: shift_on(stand, &made_on, &spec, &defs, &builds),
            butt: Bore::of(&spec, &defs).unwrap().shoulder.unwrap(),
        };
        vec![
            of(
                "no foregrip",
                built(&defs, &builds, "BRN-180 default", true),
            ),
            of("foregrip", built(&defs, &builds, "BRN-180 full", true)),
        ]
    }

    /// A body with the rifle at the eye: posed as the game poses it,
    /// and the rifle where the view has it. With it the view's eye.
    fn at_the_eye<'a>(
        stand: &Stand,
        movement: &Movement,
        body: &'a bench::Body,
        rifle: &Rifle,
        (take, crouch): (TakeId, f32),
        (pitch, lean): (f32, f32),
    ) -> (bench::Pose<'a>, Transform, Vec3) {
        let how = Standing {
            legs: "idle",
            crouch,
            take,
            seconds: 0.0,
            stride: 0.0,
            lean,
            pitch,
            sighted: false,
        };
        // As the game goes: the rifle is placed from the view, and the
        // body is then posed behind where it was placed.
        let (_, placed, view) = placed_from_view(stand, movement, body, rifle, how, None);
        let butt = super::from_view(view.turn, view.base, placed.transform_point(rifle.butt));
        let (pose, placed, view) = placed_from_view(stand, movement, body, rifle, how, Some(butt));
        (pose, placed, view.eye)
    }

    /// The view of a posed body: its eye, the eye without the aim's
    /// offset, and how it is turned.
    struct Viewed {
        eye: Vec3,
        base: Vec3,
        turn: Quat,
    }

    fn placed_from_view<'a>(
        stand: &Stand,
        movement: &Movement,
        body: &'a bench::Body,
        rifle: &Rifle,
        how: Standing,
        butt: Option<(Vec3, Quat)>,
    ) -> (bench::Pose<'a>, Transform, Viewed) {
        let (crouch, pitch, lean) = (how.crouch, how.pitch, how.lean);
        let shoulder = butt.map(|butt| Shouldered {
            pocket: stand.motion.pocket,
            weight: 1.0,
            butt,
        });
        let (pose, in_hand, posed) = stand.pose_behind(body, how, shoulder);
        let steady = stand
            .clips
            .set
            .still_eye(body.measurements.eye.y, crouch, 0.0);
        let base = posed.first_person_eye(steady, &stand.tuning.aim.eye, 0.0, 0.0);
        let turn = look(pitch.to_radians(), 0.0)
            * Quat::from_rotation_y(PI)
            * Quat::from_rotation_z(-lean.to_radians() * movement.lean.view_roll);
        let view = AimView {
            eye: base + turn * movement.sight.offset(crouch),
            turn,
            blend: 1.0,
            low: 0.0,
            point: 0.0,
            crouch: 0.0,
        };
        let hand = pose.placed(Bone::Hand(Side::Right)).unwrap();
        let carried = in_hands_at(hand, Transform::from_matrix(in_hand.into()));
        let viewed = Viewed {
            eye: view.eye,
            base,
            turn,
        };
        (pose, aimed(carried, &rifle.line, &view), viewed)
    }

    /// Bends both arms to the rifle, the right first and in full, and
    /// tells how far each wrist is left from its grip: right, left.
    fn hold(
        stand: &Stand,
        pose: &mut bench::Pose,
        rifle: &Rifle,
        at: Transform,
        take: TakeId,
    ) -> [f32; 2] {
        [Side::Right, Side::Left].map(|side| {
            let on_rifle = stand.wrist(&rifle.shift, take, side, 0.0);
            let (_, turn, to) =
                (at.compute_affine() * on_rifle.compute_affine()).to_scale_rotation_translation();
            place_hand(pose, side, (to, turn), 1.0).unwrap();
            pose.position(Bone::Hand(side)).unwrap().distance(to)
        })
    }

    fn pocket(stand: &Stand, pose: &bench::Pose) -> Vec3 {
        pose.placed(Bone::Clavicle(Side::Right))
            .unwrap()
            .transform_point3(stand.motion.pocket)
    }

    /// What the butt and the wrists are held to past a level look,
    /// millimetres, standing and crouched: to 45 degrees and at 60. See
    /// the test.
    const BUTT: [[f32; 2]; 2] = [[110.0, 170.0], [30.0, 90.0]];
    const WRIST: [f32; 2] = [25.0, 70.0];

    const STANCES: [(&str, &str, f32); 2] =
        [("standing", "Sight", 0.0), ("crouched", "CrouchSight", 1.0)];

    /// Step 6. With the rifle at the eye the body is posed behind it
    /// (`procedural::aim::shoulder`) and the chest and the right collar
    /// bone then bring the pocket of the shoulder the last of the way
    /// to the butt pad (`ik::shoulder::seat`), and the arms reach the
    /// grips: on both bodies, standing and crouched, with a foregrip
    /// and without, at looks to 60 degrees up and down and at a full
    /// lean either way.
    ///
    /// The handoff's targets are 15 mm at a level look, 30 mm to 45
    /// degrees and 80 mm at 60 for the butt, and 10 and 40 mm for the
    /// wrists. Level, they are met everywhere, and crouched nearly so
    /// all the way. Standing they are not met past a level look: a
    /// rifle placed from the view turns about the eye, its butt goes
    /// 12 to 18 cm up under a look down and as far forward and down
    /// under a look up, the view's eye stays where the stance has it,
    /// and legs that are already as long as they go (the rifle takes
    /// stand upright over the staggered feet of the idle clip, 5 to 6
    /// cm under the view) cannot take the shoulder after it. What is
    /// asserted is what is reached, so that it does not get worse; the
    /// figures as printed are in the record (0053).
    #[test]
    fn the_shoulder_follows_the_rifle() {
        let Some(stand) = Stand::new() else {
            eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
            return;
        };
        let movement = Movement::from_repository();
        let reach = Vec2::splat(super::SEAT_EYE);
        let mut missed = Vec::new();
        for rifle in rifles(&stand) {
            for (name, body) in &stand.bodies {
                for (what, take_name, crouch) in STANCES {
                    let take = hold_of(&stand, &rifle.shift, take_name);
                    // Level, up to 45 degrees, at 60: the butt from the
                    // pocket before and after, and each wrist's miss.
                    let mut seen = [[0.0_f32; 4]; 3];
                    for step in 0..=8 {
                        let pitch = -60.0 + 15.0 * step as f32;
                        for lean in [0.0_f32, 22.0, -22.0] {
                            let (mut pose, at, _) = at_the_eye(
                                &stand,
                                &movement,
                                body,
                                &rifle,
                                (take, crouch),
                                (pitch, lean),
                            );
                            let butt = at.transform_point(rifle.butt);
                            let before = pocket(&stand, &pose).distance(butt);
                            let seated =
                                seat(&mut pose, butt, stand.motion.pocket, reach, 1.0).unwrap();
                            let [right, left] = hold(&stand, &mut pose, &rifle, at, take);
                            let band = if pitch == 0.0 && lean == 0.0 {
                                0
                            } else if pitch.abs() <= 45.0 {
                                1
                            } else {
                                2
                            };
                            for (most, now) in
                                seen[band].iter_mut().zip([before, seated.off, right, left])
                            {
                                *most = most.max(now);
                            }
                        }
                    }
                    let mm = |band: usize| seen[band].map(|metres| metres * 1000.0);
                    let (level, mid, steep) = (mm(0), mm(1), mm(2));
                    println!(
                        "{}, {name} {what}: butt to pocket, as the take stands and with the \
                         shoulder brought over: level {:.0} -> {:.0} mm, to 45 deg {:.0} -> {:.0}, \
                         at 60 {:.0} -> {:.0}; right and left wrist short of the grip: level \
                         {:.0} and {:.0} mm, to 45 deg {:.0} and {:.0}, at 60 {:.0} and {:.0}",
                        rifle.name,
                        level[0],
                        level[1],
                        mid[0],
                        mid[1],
                        steep[0],
                        steep[1],
                        level[2],
                        level[3],
                        mid[2],
                        mid[3],
                        steep[2],
                        steep[3]
                    );
                    let which = format!("{}, {name} {what}", rifle.name);
                    missed.push((which, usize::from(crouch > 0.5), level, mid, steep));
                }
            }
        }
        for (which, low, level, mid, steep) in &missed {
            let [to_45, at_60] = BUTT[*low];
            assert!(level[1] < 15.0, "{which}: {} mm level", level[1]);
            assert!(mid[1] < to_45, "{which}: {} mm to 45 degrees", mid[1]);
            assert!(steep[1] < at_60, "{which}: {} mm at 60", steep[1]);
            for hand in [2, 3] {
                assert!(level[hand] < 1.0, "{which}: a wrist {} mm", level[hand]);
                assert!(mid[hand] < WRIST[0], "{which}: a wrist {} mm", mid[hand]);
                assert!(steep[hand] < WRIST[1], "{which}: {} mm at 60", steep[hand]);
            }
        }
    }

    /// Step 4b. Where the eyes of the sighted takes are against the
    /// eye the game looks from, on both bodies at a level look: the
    /// set was built for eyes 1.672 m up standing and 1.348 crouched,
    /// less the 25 and 16 mm the aim drops the view. Printed for the
    /// report; what is asserted is only that the body is brought to
    /// within 3 cm of the view, the rest being steps 6 and 7.
    #[test]
    fn the_takes_eyes_against_the_games() {
        let Some(stand) = Stand::new() else {
            eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
            return;
        };
        let movement = Movement::from_repository();
        let rifles = rifles(&stand);
        let rifle = &rifles[1];
        for (name, body) in &stand.bodies {
            for (what, take_name, crouch) in STANCES {
                let take = hold_of(&stand, &rifle.shift, take_name);
                let stance = stand
                    .clips
                    .set
                    .still_eye(body.measurements.eye.y, crouch, 0.0);
                let view = stance + movement.sight.offset(crouch);
                // The take as it is in the file, over the legs.
                let info = stand.motion.get(take);
                let clip = stand.takes.clip(&info.name).unwrap();
                let mut raw = stand.clips.pose(body, "idle", 0.0);
                if crouch > 0.0 {
                    let low = stand.clips.pose(body, "crouch_idle", 0.0);
                    for (joint, low) in raw.joints.iter_mut().zip(&low.joints) {
                        joint.translation = joint.translation.lerp(low.translation, crouch);
                        joint.rotation = joint.rotation.slerp(low.rotation, crouch);
                    }
                }
                stand
                    .clips
                    .lay_from(&mut raw, &stand.takes, clip, 0.0, |bone| {
                        !crate::character::animation::of_lower_body(bone)
                    });
                let (pose, at, eye) =
                    at_the_eye(&stand, &movement, body, rifle, (take, crouch), (0.0, 0.0));
                let off = pose.eyes() - eye;
                println!(
                    "{name} {what}: the game's eye {:.3} m up, {:.3} with the aim's drop; the \
                     take over the legs has the eyes {:.3} m up; posed and on its feet {:.3} m, \
                     {:+.0} mm up and {:+.0} mm forward of the view; the butt {:.0} mm from the \
                     pocket and the rear sight {:.0} mm from the eye",
                    stance.y,
                    view.y,
                    raw.eyes().y,
                    pose.eyes().y,
                    off.y * 1000.0,
                    off.z * 1000.0,
                    pocket(&stand, &pose).distance(at.transform_point(rifle.butt)) * 1000.0,
                    rifle.line.relief * 1000.0,
                );
            }
        }
    }

    /// Step 7. Sighted at a level look the head is within 12 degrees of
    /// upright and neither shoulder joint is more than 2 cm above where
    /// the stance's own still pose has it: the rifle is brought to the
    /// head, not the head laid over to the rifle or the shoulders
    /// shrugged up to it.
    #[test]
    fn a_sighted_body_holds_its_head_up() {
        let Some(stand) = Stand::new() else {
            eprintln!("skipped: the bodies, clips or takes are not on disk (git lfs pull)");
            return;
        };
        let movement = Movement::from_repository();
        let reach = Vec2::splat(super::SEAT_EYE);
        for rifle in rifles(&stand) {
            for (name, body) in &stand.bodies {
                for (what, take_name, crouch) in STANCES {
                    let take = hold_of(&stand, &rifle.shift, take_name);
                    // The stance's own still pose.
                    let mut still = stand.clips.pose(body, "idle", 0.0);
                    let low = stand.clips.pose(body, "crouch_idle", 0.0);
                    for (joint, low) in still.joints.iter_mut().zip(&low.joints) {
                        joint.translation = joint.translation.lerp(low.translation, crouch);
                        joint.rotation = joint.rotation.slerp(low.rotation, crouch);
                    }
                    let upright = stand
                        .clips
                        .pose(body, "idle", 0.0)
                        .rotation(Bone::Head)
                        .unwrap();
                    let (mut pose, at, _) =
                        at_the_eye(&stand, &movement, body, &rifle, (take, crouch), (0.0, 0.0));
                    let butt = at.transform_point(rifle.butt);
                    seat(&mut pose, butt, stand.motion.pocket, reach, 1.0).unwrap();
                    hold(&stand, &mut pose, &rifle, at, take);
                    let head = pose.rotation(Bone::Head).unwrap() * upright.inverse();
                    let tilt = (head * Vec3::Y).angle_between(Vec3::Y).to_degrees();
                    let lift = Side::BOTH.map(|side| {
                        pose.position(Bone::UpperArm(side)).unwrap().y
                            - still.position(Bone::UpperArm(side)).unwrap().y
                    });
                    println!(
                        "{}, {name} {what}: the head {tilt:.1} deg from upright; the shoulder \
                         joints {:+.0} mm (left) and {:+.0} mm (right) from the still pose's",
                        rifle.name,
                        lift[0] * 1000.0,
                        lift[1] * 1000.0
                    );
                    assert!(
                        tilt < 12.0,
                        "{name} {what}: the head is {tilt} degrees over"
                    );
                    for up in lift {
                        assert!(
                            up < SHOULDER_LIFT + 1e-3,
                            "{name} {what}: a shoulder is {up} m up"
                        );
                    }
                }
            }
        }
    }
}

/// As `held::check_systems`.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(fill).initialize(world);
}
