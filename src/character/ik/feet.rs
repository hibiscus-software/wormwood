/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The feet on the ground. The clips walk on a flat floor at the height
//! of the point under the character; the ground is not flat, the bodies
//! are not the clips' body, and the procedural layers move the hips over
//! feet that are to stay where they are. So, after those layers:
//!
//! 1. Under each foot, where the clips had it before the layers moved
//!    the hips, a ray finds the ground and its slope.
//! 2. A foot the clips have on the floor is put on the ground: its ankle
//!    as high over the ground as it rests over the floor in the body's
//!    own rest pose, which is what closes the gap a body with other
//!    proportions than the clips' is left with. A foot the clips have
//!    lifted keeps its lift, over the ground under it. Between the two
//!    there is a band, so nothing jumps as a foot comes down.
//! 3. The hips go down, or up, with the lower foot, and then as much
//!    further down as it takes for both legs to reach their feet.
//! 4. Each leg is bent to its foot ([`two_bone`](super::two_bone)), and
//!    the foot is turned back to how the clips had it and tipped to the
//!    slope, within a limit.
//!
//! How far each foot and the hips are moved is eased, and all of it
//! fades in and out by a weight whoever owns the character asks for:
//! all of it on its feet, none in the air, lying down or in a seat.
//!
//! This runs after the pelvis has been fitted to the body's legs
//! (`AnimationStages::Fit`) and adds to what that left; the fit works on
//! what the clips wrote, which they write again each frame, so the two
//! do not see each other's work. See `docs/decisions/0039-upper-body.md`.

use avian3d::prelude::*;
use bevy::{math::Affine3A, prelude::*};
use serde::Deserialize;

use super::two_bone::{Bend, reach};
use crate::character::{
    animation::AnimationRig,
    procedural::{PoseTuning, Posed, UpperBody},
    skeleton::{BodyJoints, Bone, CharacterSkeleton, Joints, Side, in_world},
};

const SIDES: [Side; 2] = [Side::Left, Side::Right];

/// How the feet are put on the ground (`pose.feet` in `movement.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootTuning {
    /// A foot whose ankle the clips have no higher than it rests is on
    /// the floor; one this much higher, metres, is lifted; between, it
    /// is coming down.
    pub plant_band: f32,
    /// The furthest a foot is moved up and down from where the clips
    /// have it, metres.
    pub max_up: f32,
    pub max_down: f32,
    /// The furthest the hips go down, metres.
    pub max_drop: f32,
    /// The furthest a foot is tipped to a slope, degrees.
    pub max_tilt: f32,
    /// Seconds the feet and hips take to follow the ground.
    pub ease_time: f32,
    /// Seconds all of it takes to fade in and out.
    pub fade_time: f32,
    /// How far above and below where the clips have an ankle the ground
    /// is looked for, metres.
    pub ray_up: f32,
    pub ray_down: f32,
}

impl FootTuning {
    pub fn check(&self) -> Result<(), String> {
        let lengths = [
            self.plant_band,
            self.max_up,
            self.max_down,
            self.max_drop,
            self.ease_time,
            self.fade_time,
            self.ray_up,
            self.ray_down,
        ];
        if lengths.iter().any(|length| *length <= 0.0) || !(0.0..=60.0).contains(&self.max_tilt) {
            return Err("pose.feet: lengths and times above zero, a tilt of 0 to 60".to_owned());
        }
        if self.ray_down < self.max_down || self.ray_up < self.max_up {
            return Err("pose.feet: the rays reach as far as a foot is moved".to_owned());
        }
        Ok(())
    }
}

/// Asks for a character's feet to be put on the ground, by its owner.
#[derive(Component, Clone, Debug)]
#[require(Footing)]
pub struct FootPlacement {
    /// How much of it is wanted, 0 to 1.
    pub weight: f32,
    /// What counts as ground for this character.
    pub filter: SpatialQueryFilter,
}

/// The ground under a foot, in the character's own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// How high it is over the point under the character, metres.
    pub height: f32,
    /// Away from it.
    pub normal: Vec3,
}

/// One foot as it was last placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    /// What the ray found; nothing where there is no ground in reach.
    pub ground: Option<Ground>,
    /// How far up the foot is moved from where the clips have it,
    /// metres, as it has eased.
    pub offset: f32,
    /// How it is tipped to the slope, as it has eased.
    pub tilt: Quat,
    /// How much it is on the ground, 0 (lifted) to 1.
    pub planted: f32,
    /// Where its ankle is to be, in the character's own space.
    pub target: Vec3,
    /// How far short of that the leg is, metres.
    pub short: f32,
}

impl Default for Foot {
    fn default() -> Self {
        Self {
            ground: None,
            offset: 0.0,
            tilt: Quat::IDENTITY,
            planted: 0.0,
            target: Vec3::ZERO,
            short: 0.0,
        }
    }
}

impl Foot {
    /// It stands on something.
    pub fn in_contact(&self) -> bool {
        self.ground.is_some() && self.planted > 0.5
    }
}

/// How a character's feet were last placed: left, then right.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Footing {
    /// How much of the placement is on, as it has faded.
    pub weight: f32,
    /// How far up the hips are moved, metres (down is below zero).
    pub pelvis: f32,
    pub feet: [Foot; 2],
}

impl Footing {
    /// How far up the ground under the feet has the hips, metres: with
    /// the lower foot. Not the further drop of hips that the legs could
    /// not reach from, which is the pose's doing and not the ground's.
    pub fn ground(&self) -> f32 {
        self.feet[0].offset.min(self.feet[1].offset) * self.weight
    }
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Puts the feet of a pose on the ground. `animated`: where the clips
/// had the ankles, before anything moved the hips. `ground`: what is
/// under each. `rest_ankle`: how high the body's ankles rest. `wanted`:
/// how much of it is asked for. `dt`: seconds since it was last done.
#[allow(clippy::too_many_arguments)]
pub fn place(
    joints: &mut impl Joints,
    tuning: &FootTuning,
    rest_ankle: f32,
    animated: [Vec3; 2],
    ground: [Option<Ground>; 2],
    footing: &mut Footing,
    wanted: f32,
    dt: f32,
) -> Option<()> {
    let fade = (dt / tuning.fade_time).min(1.0);
    footing.weight += (wanted.clamp(0.0, 1.0) - footing.weight).clamp(-fade, fade);
    let follow = 1.0 - (-dt / tuning.ease_time).exp();
    let limit = tuning.max_tilt.to_radians();

    for ((foot, at), found) in footing.feet.iter_mut().zip(animated).zip(ground) {
        let lift = at.y - rest_ankle;
        foot.planted = 1.0 - smoothstep(lift / tuning.plant_band);
        foot.ground = found;
        let (offset, tilt) = match found {
            Some(ground) => {
                // On the floor: as high over the ground as it rests.
                // Lifted: as high over the ground as over the floor.
                let kept = lift.max(0.0) * (1.0 - foot.planted);
                let ankle = ground.height + rest_ankle + kept;
                let tip = Quat::from_rotation_arc(Vec3::Y, ground.normal.normalize_or(Vec3::Y));
                let (axis, angle) = tip.to_axis_angle();
                (
                    (ankle - at.y).clamp(-tuning.max_down, tuning.max_up),
                    Quat::from_axis_angle(axis, angle.min(limit) * foot.planted),
                )
            }
            // Nothing under it in reach: as the clips have it.
            None => {
                foot.planted = 0.0;
                (0.0, Quat::IDENTITY)
            }
        };
        foot.offset += (offset - foot.offset) * follow;
        foot.tilt = foot.tilt.slerp(tilt, follow);
        foot.target = at + Vec3::Y * foot.offset;
    }
    let weight = footing.weight;
    if weight <= 0.0 {
        footing.pelvis = 0.0;
        return Some(());
    }

    // The hips go with the lower foot.
    let lower = footing.feet[0].offset.min(footing.feet[1].offset);
    let mut pelvis = lower.clamp(-tuning.max_drop, tuning.max_up);
    joints.shift(Bone::Pelvis, Vec3::Y * pelvis * weight)?;
    // And as much further down as it takes for both legs to reach.
    let mut more: f32 = 0.0;
    for (side, foot) in SIDES.into_iter().zip(&footing.feet) {
        let hip = joints.position(Bone::Thigh(side))?;
        let knee = joints.position(Bone::Calf(side))?;
        let ankle = joints.position(Bone::Foot(side))?;
        let longest = (hip.distance(knee) + knee.distance(ankle)) * Bend::KNEE.straightest;
        let to = foot.target - hip;
        let across = to.xz().length();
        if to.length() > longest && across < longest {
            // Down until the foot is as far below the hip as the leg,
            // held as straight as it is held, reaches at that distance
            // across.
            more = more.max(-to.y - (longest * longest - across * across).sqrt());
        }
    }
    let more = more.min(tuning.max_drop + pelvis).max(0.0);
    joints.shift(Bone::Pelvis, Vec3::NEG_Y * more * weight)?;
    pelvis -= more;
    footing.pelvis = pelvis * weight;

    for (side, foot) in SIDES.into_iter().zip(&mut footing.feet) {
        let leg = [Bone::Thigh(side), Bone::Calf(side), Bone::Foot(side)];
        let hip = joints.position(leg[0])?;
        let knee = joints.position(leg[1])?;
        let ankle = joints.position(leg[2])?;
        let was = joints.rotation(leg[2])?;
        // The knee goes on bending the way the clip has it where it is
        // bent, and the way the toes point where the leg is straight
        // and its little bend says nothing.
        let toes = (joints.position(Bone::Ball(side))? - ankle)
            .with_y(0.0)
            .normalize_or(Vec3::Z);
        let along = (ankle - hip).normalize_or(Vec3::NEG_Y);
        let out = knee - hip;
        let bent = out - along * out.dot(along);
        let pole = bent / out.length().max(1e-5) * 4.0 + toes;
        let solved = reach(joints, leg, foot.target, pole, Bend::KNEE, weight)?;
        foot.short = solved.short;
        // The legs' turns turned the foot with them: back to how the
        // clips had it, tipped to the slope.
        let now = joints.rotation(leg[2])?;
        joints.face(leg[2], now.slerp(foot.tilt * was, weight))?;
    }
    Some(())
}

type Standing<'a> = (
    Entity,
    &'a CharacterSkeleton,
    &'a AnimationRig,
    &'a Posed,
    &'a UpperBody,
    &'a FootPlacement,
    &'a mut Footing,
);

/// Finds the ground under each character's feet and puts them on it.
pub(in crate::character) fn plant(
    time: Res<Time>,
    tuning: Option<Res<PoseTuning>>,
    spatial: SpatialQuery,
    mut bodies: Query<Standing>,
    parents: Query<&ChildOf>,
    mut transforms: Query<&'static mut Transform>,
) {
    let Some(tuning) = tuning else {
        return;
    };
    let tuning = &tuning.feet;
    for (body, skeleton, rig, posed, upper, placement, mut footing) in &mut bodies {
        // Switched off (a debug view), it fades out as if not asked for.
        let wanted = if upper.layers.feet {
            placement.weight
        } else {
            0.0
        };
        let Some(animated) = posed.animated_feet else {
            continue;
        };
        if wanted <= 0.0 && footing.weight <= 0.0 {
            // Off and faded out: nothing to look for.
            if *footing != Footing::default() {
                *footing = Footing::default();
            }
            continue;
        }
        let Some(placed) = in_world(body, &parents, &transforms) else {
            continue;
        };
        let ground =
            animated.map(|ankle| under(&spatial, &placement.filter, placed, ankle, tuning));
        let Some(mut joints) = BodyJoints::new(body, skeleton, &parents, &mut transforms) else {
            continue;
        };
        let mut next = *footing;
        place(
            &mut joints,
            tuning,
            rig.rest_ankle,
            animated,
            ground,
            &mut next,
            wanted,
            time.delta_secs(),
        );
        if *footing != next {
            *footing = next;
        }
    }
}

/// The ground under a point of a character that is `placed` in the
/// world, looked for straight down the world.
fn under(
    spatial: &SpatialQuery,
    filter: &SpatialQueryFilter,
    placed: Affine3A,
    ankle: Vec3,
    tuning: &FootTuning,
) -> Option<Ground> {
    let from = placed.transform_point3(ankle) + Vec3::Y * tuning.ray_up;
    let reach = tuning.ray_up + tuning.ray_down;
    let hit = spatial.cast_ray(from, Dir3::NEG_Y, reach, true, filter)?;
    // A ray that starts inside something has found no ground.
    if hit.distance <= 0.0 {
        return None;
    }
    let back = placed.inverse();
    let at = back.transform_point3(from + Vec3::NEG_Y * hit.distance);
    Some(Ground {
        height: at.y,
        normal: back.transform_vector3(hit.normal).normalize_or(Vec3::Y),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::bench;

    const DT: f32 = 1.0 / 60.0;
    const FLAT: Option<Ground> = Some(Ground {
        height: 0.0,
        normal: Vec3::Y,
    });

    fn ankles(pose: &impl Joints) -> [Vec3; 2] {
        SIDES.map(|side| pose.position(Bone::Foot(side)).unwrap())
    }

    fn leg_lengths(pose: &impl Joints) -> [f32; 2] {
        SIDES.map(|side| {
            let at = |bone| pose.position(bone).unwrap();
            at(Bone::Thigh(side)).distance(at(Bone::Calf(side)))
                + at(Bone::Calf(side)).distance(at(Bone::Foot(side)))
        })
    }

    /// The same pose placed again and again until it has settled.
    fn settled<'a>(
        from: &bench::Pose<'a>,
        animated: [Vec3; 2],
        ground: [Option<Ground>; 2],
    ) -> (bench::Pose<'a>, Footing) {
        let tuning = PoseTuning::from_repository().feet;
        let rest = from.body.measurements.ankle_height;
        let mut footing = Footing::default();
        let mut pose = from.clone();
        for _ in 0..120 {
            pose = from.clone();
            place(
                &mut pose,
                &tuning,
                rest,
                animated,
                ground,
                &mut footing,
                1.0,
                DT,
            )
            .unwrap();
        }
        (pose, footing)
    }

    /// Standing still on flat ground, both bodies: the ankles are as
    /// high as they rest (the female's were not: her feet hung over the
    /// floor), the feet have not moved across the floor, and no bone is
    /// longer or shorter.
    #[test]
    fn the_feet_stand_on_flat_ground() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        for (name, body) in &bodies {
            let rest = body.measurements.ankle_height;
            for clip in ["idle", "crouch_idle"] {
                let was = clips.pose(body, clip, 0.4);
                let animated = ankles(&was);
                let (pose, footing) = settled(&was, animated, [FLAT; 2]);
                let now = ankles(&pose);
                println!(
                    "{name} {clip}: ankles rest {rest:.3} m up; the clip has them {:+.3} and \
                     {:+.3} m off that; placed {:+.4} and {:+.4}; hips {:+.3} m",
                    animated[0].y - rest,
                    animated[1].y - rest,
                    now[0].y - rest,
                    now[1].y - rest,
                    footing.pelvis
                );
                for (now, animated) in now.iter().zip(animated) {
                    if animated.y - rest < 0.01 {
                        assert!((now.y - rest).abs() < 0.003, "{name} {clip}: {}", now.y);
                    }
                    assert!(now.xz().distance(animated.xz()) < 0.002, "{name} {clip}");
                }
                for (now, was) in leg_lengths(&pose).iter().zip(leg_lengths(&was)) {
                    assert!((now - was).abs() < 1e-4, "{name} {clip}");
                }
                assert!(footing.feet.iter().all(|foot| foot.short < 1e-3));
            }
        }
    }

    /// One foot on a rise and the other in a dip, on a slope: each ankle
    /// is over its own ground, the hips have gone down with the lower
    /// foot, the feet are tipped to the slope and no further than the
    /// limit.
    #[test]
    fn the_feet_follow_uneven_ground() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let tuning = PoseTuning::from_repository().feet;
        for (name, body) in &bodies {
            let rest = body.measurements.ankle_height;
            let was = clips.pose(body, "idle", 0.0);
            let animated = ankles(&was);
            let slope = Quat::from_rotation_x(0.2) * Vec3::Y;
            let steep = Quat::from_rotation_z(1.2) * Vec3::Y;
            let ground = [
                Some(Ground {
                    height: 0.10,
                    normal: slope,
                }),
                Some(Ground {
                    height: -0.08,
                    normal: steep,
                }),
            ];
            let (pose, footing) = settled(&was, animated, ground);
            let now = ankles(&pose);
            for ((now, animated), ground) in now.iter().zip(animated).zip(ground) {
                let over = now.y - ground.unwrap().height;
                let lift = (animated.y - rest).max(0.0);
                assert!(
                    (over - rest).abs() < 0.004 + lift,
                    "{name}: {over} over the ground"
                );
            }
            assert!(
                footing.pelvis < -0.07 && footing.pelvis > -0.2,
                "{name}: {}",
                footing.pelvis
            );
            let tipped = |side: usize| {
                let foot = [Bone::Foot(Side::Left), Bone::Foot(Side::Right)][side];
                let turned = pose.rotation(foot).unwrap() * was.rotation(foot).unwrap().inverse();
                (turned * Vec3::Y).angle_between(Vec3::Y)
            };
            // As far as the slope, by as much as the foot is on the floor.
            let on_floor = footing.feet[0].planted;
            assert!(on_floor > 0.8, "{name}: {on_floor}");
            assert!(
                (tipped(0) - 0.2 * on_floor).abs() < 0.01,
                "{name}: {}",
                tipped(0)
            );
            let limit = tuning.max_tilt.to_radians() * footing.feet[1].planted;
            assert!((tipped(1) - limit).abs() < 0.01, "{name}: {}", tipped(1));
            for (now, was) in leg_lengths(&pose).iter().zip(leg_lengths(&was)) {
                assert!((now - was).abs() < 1e-4, "{name}");
            }
            assert!(footing.feet.iter().all(Foot::in_contact));
        }
    }

    /// Leaning, and looking up and down along a rifle, the hips move a
    /// long way; the feet stay where the clips had them.
    #[test]
    fn the_feet_stay_planted_under_a_lean_and_a_look() {
        use crate::character::procedural::{UpperBody, pose as lay};
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let layers = PoseTuning::from_repository();
        for (name, body) in &bodies {
            for clip in ["idle", "crouch_idle"] {
                for (lean, pitch, held) in [
                    (22.0_f32, 0.0_f32, 0.0),
                    (-22.0, -40.0, 0.0),
                    (0.0, 60.0, 1.0),
                    (22.0, -60.0, 1.0),
                    (0.0, 85.0, 1.0),
                ] {
                    let was = clips.pose(body, clip, 0.2);
                    let mut leaned = was.clone();
                    let upper = UpperBody {
                        lean: lean.to_radians(),
                        lean_reach: 0.19 * lean.abs().min(1.0),
                        hips: 1.0,
                        pitch: pitch.to_radians(),
                        ..default()
                    };
                    let posed =
                        lay(&mut leaned, &layers, &upper, held, Default::default()).unwrap();
                    let animated = posed.animated_feet.unwrap();
                    assert_eq!(animated, ankles(&was));
                    let slid = ankles(&leaned)[0].distance(animated[0]);
                    let (pose, footing) = settled(&leaned, animated, [FLAT; 2]);
                    let rest = body.measurements.ankle_height;
                    let mut worst: f32 = 0.0;
                    for (now, animated) in ankles(&pose).iter().zip(animated) {
                        let wanted = animated.with_y(animated.y.max(rest).min(animated.y + 0.1));
                        worst = worst.max(now.xz().distance(wanted.xz()));
                    }
                    println!(
                        "{name} {clip} lean {lean:+} look {pitch:+} held {held}: hips moved \
                         the feet {slid:.3} m; placed they are {worst:.4} m off, hips {:+.3} m",
                        footing.pelvis
                    );
                    assert!(worst < 0.003, "{name} {clip}: a foot is {worst} m off");
                    assert!(
                        footing.feet.iter().all(|foot| foot.short < 2e-3),
                        "{name} {clip}"
                    );
                    for (now, was) in leg_lengths(&pose).iter().zip(leg_lengths(&was)) {
                        assert!((now - was).abs() < 1e-4, "{name} {clip}");
                    }
                }
            }
        }
    }

    /// Walking on flat ground: a lifted foot keeps its lift, no ankle
    /// goes under the ground, nothing jumps from one frame to the next,
    /// and with the placement off the pose is the clip's.
    #[test]
    fn walking_keeps_its_steps() {
        let Some((bodies, clips)) = bench::bodies() else {
            eprintln!("skipped: the bodies or clips are not on disk (git lfs pull)");
            return;
        };
        let tuning = PoseTuning::from_repository().feet;
        for (name, body) in &bodies {
            let rest = body.measurements.ankle_height;
            let length = clips.clip("walk_f").duration;
            let mut footing = Footing::default();
            let mut last: Option<([Vec3; 2], [Vec3; 2])> = None;
            let (mut highest, mut lowest) = (0.0_f32, f32::MAX);
            for frame in 0..240 {
                let was = clips.pose(body, "walk_f", (frame as f32 * DT) % length);
                let animated = ankles(&was);
                let mut pose = was.clone();
                place(
                    &mut pose,
                    &tuning,
                    rest,
                    animated,
                    [FLAT; 2],
                    &mut footing,
                    1.0,
                    DT,
                )
                .unwrap();
                let now = ankles(&pose);
                if frame > 60 {
                    for (now, animated) in now.iter().zip(animated) {
                        highest = highest.max(now.y - rest);
                        lowest = lowest.min(now.y - rest);
                        // Well lifted, it is as the clip has it over the
                        // hips' own move.
                        if animated.y - rest > tuning.plant_band * 2.0 {
                            assert!((now.y - animated.y).abs() < 0.03, "{name}");
                        }
                    }
                    if let Some((before, clip_before)) = last
                        && frame as f32 * DT % length > DT
                    {
                        for side in 0..2 {
                            let moved = now[side].distance(before[side]);
                            let clip_moved = animated[side].distance(clip_before[side]);
                            assert!(moved < clip_moved + 0.01, "{name}: a foot jumped {moved}");
                        }
                    }
                }
                last = Some((now, animated));
            }
            println!("{name} walking: ankles from {lowest:+.3} to {highest:+.3} m over rest");
            assert!(
                lowest > -0.008,
                "{name}: a foot is {lowest} m under the ground"
            );
            assert!(highest > 0.05, "{name}: the feet are not lifted");

            // Off, and faded out, it does nothing.
            let was = clips.pose(body, "walk_f", 0.3);
            let mut pose = was.clone();
            let mut off = Footing::default();
            place(
                &mut pose,
                &tuning,
                rest,
                ankles(&was),
                [FLAT; 2],
                &mut off,
                0.0,
                DT,
            )
            .unwrap();
            assert_eq!(ankles(&pose), ankles(&was));
            assert_eq!(off.weight, 0.0);
        }
    }
}
