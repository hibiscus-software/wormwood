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
//! - The right hand carries the rifle: the rifle is put where the takes
//!   have it in the hand. Its target only takes up drift, with a weight
//!   of no more than 0.3, but for a rifle on its way between a slot and
//!   the hands (handoff W3): the hand then goes to the grip in full and
//!   travels with it.
//! - The left hand is held to its grip in full while the take has it on
//!   something (a contact window is open), and let go, over a tenth of a
//!   second, while it has not: reaching for a magazine, the arm is the
//!   take's own.
//!
//! The grips of the takes are right for the rifle the takes were made
//! with: one with a foregrip, and for the holds named `_Bare` one
//! without (handoff 12c). A rifle with a foregrip is held in the first,
//! one without in the second ([`GripShift::bare`]; `aim::with_bare`
//! blends the holds). On another build each grip is moved by how far
//! the part the hand is on has moved ([`GripShift`], handoff W3): the
//! left hand's by the `support` contact point (a foregrip's, where one
//! is fitted, over the handguard's), and only while the take has the
//! hand on that part; the right hand's by `grip`. The clips supply the
//! motion; the contact points decide where the hands end up. A part
//! that is held another way than the one the takes had (a vertical grip
//! under the handguard) takes the palm on its contact frame instead:
//! the take's hand, carried over as it is, would have its wrist a hand's
//! length below the grip. A grip moved further than the arm of the
//! takes can follow (`Grips::reach`) is not taken at all: the hand
//! stays where the takes have it, and the log says so once. In a hold
//! the right hand's fingers are in `HP_GripIndexed`, the trigger finger
//! along the receiver, whatever else the take has them in.
//!
//! The arms are bent after the lean, the look and the feet have moved
//! the body (`AnimationStages::Ik`), so the left hand stays on the rifle
//! whatever the legs and the back are doing, on a body of any
//! proportions. Where it cannot (the grip is further than the arm is
//! long), the take and the moment are logged once and kept for the
//! character panel ([`RifleGrip::unreached`]).

use bevy::{math::Affine3A, prelude::*};

use super::{
    Corrections,
    aim::AimView,
    carry::ease,
    held::{self, HeldRifle},
    muzzle::MuzzleBlock,
};
use crate::{
    character::{
        animation::rifle::{
            Grips, HandPoses, RifleLayer, RifleMotion, RifleSystems, TakeId, grips::BARE,
            layer::Share,
        },
        ik::hands::{HandNote, HandTarget, HandTargets, HandsReached},
        skeleton::Side,
    },
    inventory::{
        Definitions,
        fitting::Builds,
        model::{Assembly, ModelSystems, Spec, contacts},
    },
};

/// The contact point each hand's grip is moved by, and the finger pose
/// of the hand on the grip in a hold.
pub const LEFT_CONTACT: &str = "support";
pub const RIGHT_CONTACT: &str = "grip";
pub const HOLD_POSE: &str = "HP_GripIndexed";
/// The low ready, with a foregrip and without.
const READY: &str = "Ready";
const READY_BARE: &str = "Ready_Bare";

/// What became of one hand's grip on a rifle that is not the one the
/// takes were made with.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Moved {
    /// The part is where it was: the hand is exactly where the takes
    /// have it.
    #[default]
    Not,
    /// The part faces the hand the same way from elsewhere: the hand
    /// of the takes, this far along, in the rifle's own space.
    By(Vec3),
    /// The part is held another way (a vertical grip in place of the
    /// handguard): the take's hand does not fit it, and the palm goes
    /// on this contact frame, in the rifle's own space, as the frames
    /// of handoff W1 say a hand lies on one.
    Onto(Affine3A),
}

/// Contact frames that turn less than this apart are held the same way,
/// radians.
const SAME_HOLD: f32 = 0.05;

/// The palm of a left hand in the space of its wrist joint, as a
/// contact frame has it (`inventory::defs::Contact`): the origin on the
/// skin of the palm, +Y out through the back of the hand, +Z along the
/// fingers, +X to the little finger. Read off the two bodies, which
/// differ by 3 degrees and 4 mm; a right hand is this through the
/// wrist.
fn palm(side: Side) -> Affine3A {
    // Along the fingers, and out of the palm.
    let fingers = Vec3::new(0.985, 0.12, -0.125).normalize();
    let out = Vec3::new(-0.127, 0.991, -0.045);
    let out = (out - fingers * out.dot(fingers)).normalize();
    // The palm socket, and from the bones out to the skin.
    let at = Vec3::new(0.0494, -0.0016, -0.0016) + out * 0.012;
    let (fingers, out, at) = match side {
        Side::Left => (fingers, out, at),
        Side::Right => (-fingers, -out, -at),
    };
    let (y, z) = (-out, fingers);
    Affine3A::from_mat3_translation(Mat3::from_cols(y.cross(z), y, z), at)
}

/// On a rifle: where each hand's grip is when the part it is on is not
/// where, or what, it is on the rifle the takes were made with.
#[derive(Component, Clone, Copy, Debug, PartialEq, Default)]
pub struct GripShift {
    /// The left hand's grip in the takes made with a foregrip.
    pub left: Moved,
    /// The left hand's grip in the holds made without one.
    pub left_bare: Moved,
    pub right: Moved,
    /// The rifle has no foregrip where the takes have theirs, or none
    /// held their way: it is held as the `_Bare` holds have it.
    pub bare: bool,
    /// The furthest a hand is moved from where a take has it, metres
    /// (`Grips::reach`).
    pub reach: f32,
}

impl GripShift {
    /// From the rifles the takes were made with (`made_on` without a
    /// foregrip, `gripped` with the takes' own; none, and no take is
    /// for a foregrip) to this one. A hand whose contact point either
    /// rifle lacks stays where the takes have it.
    pub fn between(
        made_on: &Spec,
        gripped: Option<&Spec>,
        now: &Spec,
        defs: &Definitions,
        reach: f32,
    ) -> Self {
        let is = contacts(now, defs);
        let shift = |made_on: &Spec, name: &str| {
            let was = contacts(made_on, defs);
            let find = |all: &[crate::inventory::model::Reach]| {
                all.iter()
                    .find(|reach| reach.name == name)
                    .map(|reach| reach.at)
            };
            let (Some(was), Some(is)) = (find(&was), find(&is)) else {
                return Moved::Not;
            };
            if is.abs_diff_eq(was, 1e-5) {
                return Moved::Not;
            }
            let turn = |frame: Affine3A| frame.to_scale_rotation_translation().1;
            if turn(was).angle_between(turn(is)) < SAME_HOLD {
                Moved::By(Vec3::from(is.translation - was.translation))
            } else {
                Moved::Onto(is)
            }
        };
        let left_bare = shift(made_on, LEFT_CONTACT);
        let left = gripped.map_or(left_bare, |gripped| shift(gripped, LEFT_CONTACT));
        Self {
            left,
            left_bare,
            right: shift(made_on, RIGHT_CONTACT),
            // Held the foregrip's way where the takes have theirs, or
            // along from there.
            bare: gripped.is_none() || matches!(left, Moved::Onto(_)),
            reach,
        }
    }

    /// A hand's grip in the takes made with a foregrip.
    pub fn of(&self, side: Side) -> Moved {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    /// This shift for a hold made without a foregrip.
    pub fn for_bare(&self) -> Self {
        Self {
            left: self.left_bare,
            ..*self
        }
    }

    /// A wrist's place on this rifle, from its place in a take: on the
    /// part, or where the take has it when the part is out of reach.
    pub fn moved(&self, side: Side, wrist: Transform) -> Transform {
        let on_part = self.on_part(side, wrist);
        if self.beyond(side, wrist).is_some() {
            wrist
        } else {
            on_part
        }
    }

    /// How far the part's grip is past what the hand can be moved from
    /// its place in a take, metres; none within reach.
    pub fn beyond(&self, side: Side, wrist: Transform) -> Option<f32> {
        let far = self
            .on_part(side, wrist)
            .translation
            .distance(wrist.translation);
        (far > self.reach).then_some(far - self.reach)
    }

    /// A wrist's place on the part its hand's contact point is on,
    /// from its place in a take, in reach or not.
    pub fn on_part(&self, side: Side, wrist: Transform) -> Transform {
        match self.of(side) {
            Moved::Not => wrist,
            Moved::By(along) => Transform {
                translation: wrist.translation + along,
                ..wrist
            },
            Moved::Onto(contact) => {
                let (_, rotation, translation) =
                    (contact * palm(side).inverse()).to_scale_rotation_translation();
                Transform {
                    translation,
                    rotation,
                    scale: Vec3::ONE,
                }
            }
        }
    }
}

/// The finger pose of a thumb on the selector.
pub const THUMB_POSE: &str = "HP_ThumbSafety";

/// A character whose right thumb is on the selector of the rifle, by
/// this share, in a hold (handoff W3): the lever is being turned without
/// a take of its own.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SelectorThumb(pub f32);

/// A character whose trigger finger is off the receiver, in a hold
/// (handoff W5): how much it is on the trigger, and how much of that
/// pressed (`weapon::trigger::fingers`).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct TriggerFinger {
    pub on_trigger: f32,
    pub pressed: f32,
}

/// The finger poses of the right hand on the grip in a hold, by name,
/// with the share each has: the trigger finger where `finger` has it,
/// the thumb `thumb` of the way to the selector.
pub fn hold_fingers(finger: Option<&TriggerFinger>, thumb: f32) -> Vec<(&'static str, f32)> {
    let thumb = thumb.clamp(0.0, 1.0);
    let (on_trigger, pressed) =
        finger.map_or((0.0, 0.0), |finger| (finger.on_trigger, finger.pressed));
    super::trigger::fingers(on_trigger, pressed)
        .into_iter()
        .map(|(name, share)| (name, share * (1.0 - thumb)))
        .chain([(THUMB_POSE, thumb)])
        .filter(|(_, share)| *share > 0.0)
        .collect()
}

/// A character whose left hand is off its grip to work a part of the
/// rifle (a sight, the stock; handoff W3), by whoever owns the
/// character: the palm goes to `at`, a contact frame in the rifle's own
/// space, by `share`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct LeftReach {
    pub at: Affine3A,
    pub share: f32,
}

impl LeftReach {
    /// The left wrist with the palm on the part, in the rifle's own
    /// space.
    pub fn on_part(&self) -> Transform {
        let (_, rotation, translation) =
            (self.at * palm(Side::Left).inverse()).to_scale_rotation_translation();
        Transform {
            translation,
            rotation,
            scale: Vec3::ONE,
        }
    }

    /// The left wrist `share` of the way from `grip` to the part, both
    /// in the rifle's own space.
    pub fn wrist(&self, grip: Transform) -> Transform {
        let on_part = self.on_part();
        let share = self.share.clamp(0.0, 1.0);
        Transform {
            translation: grip.translation.lerp(on_part.translation, share),
            rotation: grip.rotation.slerp(on_part.rotation, share),
            scale: Vec3::ONE,
        }
    }
}

/// The most the right hand's target weighs.
pub const RIGHT_WEIGHT: f32 = 0.3;
/// Seconds the left hand takes to let go of its grip and to take it.
pub const RELEASE_S: f32 = 0.1;
/// A hand further than this from its grip has not reached it, metres.
pub const REACHED: f32 = 0.005;

/// A hand further than this from its grip with the weapon at the eye
/// is a miss worth telling of, metres (handoff W3a).
pub const SIGHTED_MISS: f32 = 0.01;

/// A character whose hand targets are a rifle's.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct RifleGrip {
    /// How much the left hand is held to its grip, as it has eased.
    pub left: f32,
    /// The take and the second at which the left hand last could not
    /// reach its grip, and by how far, metres.
    pub unreached: Option<(TakeId, f32, f32)>,
    /// The furthest each hand has been from its grip with the weapon at
    /// the eye since it came up, metres: left, right. Past
    /// [`SIGHTED_MISS`] it is logged, once for each hand.
    pub sighted_miss: [f32; 2],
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

/// The finger poses of a hand at a moment of a take, by name: in a
/// hold the right hand is on the grip with the trigger finger along the
/// receiver.
pub fn fingers<'a>(
    motion: &RifleMotion,
    grips: &'a Grips,
    share: Share,
    side: Side,
) -> Vec<(&'a str, f32)> {
    if side == Side::Right && motion.get(share.take).is_hold() {
        return vec![(HOLD_POSE, 1.0)];
    }
    grips.poses(motion, share.take, side, share.time)
}

/// Where a wrist is on this rifle at a moment of a take: where the take
/// has it, moved with the part it is on. The left hand is moved only
/// while it is on the part it holds the rifle by: on the magazine or
/// the charging handle it is where the take has it on any build.
pub fn wrist_on(
    (motion, grips): (&RifleMotion, &Grips),
    shift: &GripShift,
    share: Share,
    side: Side,
) -> Transform {
    let wrist = grips.wrist(motion, share.take, side, share.time);
    if side == Side::Left && !grips.on_support(motion, share.take, share.time) {
        return wrist;
    }
    if motion.get(share.take).name.ends_with(BARE) {
        shift.for_bare().moved(side, wrist)
    } else {
        shift.moved(side, wrist)
    }
}

/// One hand's target on the rifle at a moment of a take.
fn target(
    (motion, grips, poses): (&RifleMotion, &Grips, &HandPoses),
    (rifle, shift): (Entity, &GripShift),
    share: Share,
    side: Side,
    weight: f32,
) -> HandTarget {
    let fingers = fingers(motion, grips, share, side)
        .into_iter()
        .filter_map(|(name, weight)| {
            let index = poses.poses.iter().position(|pose| pose.name == name)?;
            Some((index, weight))
        })
        .collect();
    HandTarget {
        relative_to: Some(rifle),
        grip: wrist_on((motion, grips), shift, share, side),
        weight,
        fingers,
    }
}

/// How much each hand is held to a rifle that is `up` of the way from
/// its slot to the hands: the right, then the left as a share of what it
/// has in the hands. The right hand meets the rifle as it leaves the
/// slot and travels with it; the left takes it over the last half.
pub fn on_the_way_weights(up: f32) -> (f32, f32) {
    let part = ease(up);
    let right = RIGHT_WEIGHT + (1.0 - RIGHT_WEIGHT) * (part * std::f32::consts::PI).sin();
    (right, ease(part * 2.0 - 1.0))
}

/// How much the right hand is held to a rifle that is `aim` of the way
/// to the eye: in the hands the rifle rides the right hand and the
/// target only steadies it; at the eye the rifle is placed from the
/// view and the hand is held to it in full (handoff W3).
pub fn right_weight(aim: f32) -> f32 {
    RIGHT_WEIGHT + (1.0 - RIGHT_WEIGHT) * aim.clamp(0.0, 1.0)
}

/// The hand targets of a character with `rifle` in its hands, `up` of
/// the way there and `aim` of the way to the eye, its grips moved by
/// `shift`, in the takes `shares` with `held` of its upper body theirs;
/// `left` is how much the left hand is held, as it has eased.
pub fn targets(
    data: (&RifleMotion, &Grips, &HandPoses),
    (rifle, up, aim, shift): (Entity, f32, f32, &GripShift),
    shares: &[Share],
    held: f32,
    left: f32,
) -> HandTargets {
    let Some(share) = leading(shares) else {
        return HandTargets::default();
    };
    let held = held.clamp(0.0, 1.0);
    let (right, late) = on_the_way_weights(up);
    let right = right.max(right_weight(aim));
    let rifle = (rifle, shift);
    let mut left = target(data, rifle, share, Side::Left, left * late * held);
    // While a hold gives way to its twin for a rifle with or without a
    // foregrip, the left hand goes from the one grip to the other.
    let (motion, grips, _) = data;
    if let Some(twin) = Grips::bare_of(motion, share.take)
        .and_then(|twin| shares.iter().find(|other| other.take == twin))
        .filter(|twin| twin.weight > 0.0)
    {
        let other = wrist_on((motion, grips), shift, *twin, Side::Left);
        let part = twin.weight / (twin.weight + share.weight);
        left.grip.translation = left.grip.translation.lerp(other.translation, part);
        left.grip.rotation = left.grip.rotation.slerp(other.rotation, part);
    }
    HandTargets {
        left: Some(left),
        right: Some(target(data, rifle, share, Side::Right, right * held)),
    }
}

type Holding<'a> = (
    Entity,
    &'a RifleLayer,
    Option<&'a mut RifleGrip>,
    Option<&'a mut HandTargets>,
    Option<&'a HandsReached>,
    Option<&'a AimView>,
    Option<&'a LeftReach>,
    Option<&'a SelectorThumb>,
    Option<&'a MuzzleBlock>,
    Option<&'a TriggerFinger>,
);

/// Fills the hand targets of every character with a rifle, and gives
/// them back when the rifle is gone.
fn fill(
    time: Res<Time>,
    (motion, grips, poses): (Res<RifleMotion>, Res<Grips>, Res<HandPoses>),
    corrections: Res<Corrections>,
    rifles: Query<(Entity, &HeldRifle, Option<&GripShift>)>,
    mut holders: Query<Holding>,
    mut commands: Commands,
) {
    for (holder, layer, grip, hands, reached, view, reach, thumb, block, finger) in &mut holders {
        let rifle = held::in_hands(holder, rifles.iter().map(|(rifle, held, _)| (rifle, held)))
            .map(|(rifle, held)| {
                let shift = rifles
                    .get(rifle)
                    .ok()
                    .and_then(|(.., shift)| shift.copied())
                    .filter(|_| corrections.grips);
                (rifle, held.up, shift.unwrap_or_default())
            })
            .filter(|_| corrections.hands);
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
        // A hand that is off to a part is not held to its grip.
        let reach = reach.filter(|reach| reach.share > 0.0);
        if next.left >= 1.0 && short > REACHED && reach.is_none() {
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
        // At the eye the hands are solved to the rifle: one that is not
        // on its grip there is told of, the first time.
        if rifle.1 >= 1.0 && view.is_some_and(|view| view.blend >= 1.0) && reach.is_none() {
            let sides = [
                (
                    "left",
                    reached.and_then(|reached| reached.left),
                    next.left >= 1.0,
                ),
                ("right", reached.and_then(|reached| reached.right), true),
            ];
            for (side, (name, hand, on)) in sides.into_iter().enumerate() {
                let Some(hand) = hand.filter(|_| on) else {
                    continue;
                };
                if hand.short > SIGHTED_MISS && next.sighted_miss[side] <= SIGHTED_MISS {
                    warn!(
                        "rifle grip: at the eye the {name} hand is {:.0} mm from its grip in {} \
                         (more than {:.0} mm)",
                        hand.short * 1000.0,
                        motion.get(share.take).name,
                        SIGHTED_MISS * 1000.0
                    );
                }
                next.sighted_miss[side] = next.sighted_miss[side].max(hand.short);
            }
        }
        let held = layer.upper + layer.full;
        let mut wanted = targets(
            (&motion, &grips, &poses),
            (
                rifle.0,
                rifle.1,
                // A rifle held ready from the view, or moved out of
                // the way of something, is not where the right hand
                // has it either: the hand is held
                // to it as it is at the eye.
                view.map_or(0.0, |view| view.blend.max(view.low))
                    .max(block.map_or(0.0, |block| (block.share * 8.0).min(1.0)))
                    // Nor is one that has come to the left hand.
                    .max(reach.map_or(0.0, |reach| reach.share)),
                &rifle.2,
            ),
            &layer.shares,
            held,
            next.left,
        );
        if let (Some(reach), Some(left)) = (reach, wanted.left.as_mut()) {
            left.grip = reach.wrist(left.grip);
            // It is the reach's whether or not the take has the hand on
            // the rifle.
            left.weight = left.weight.max(reach.share * held.clamp(0.0, 1.0));
        }
        // In a hold the thumb goes to the selector and back, and the
        // trigger finger to the trigger, over the grip's own fingers.
        let thumb = thumb.map_or(0.0, |thumb| thumb.0.clamp(0.0, 1.0));
        if (thumb > 0.0 || finger.is_some())
            && motion.get(share.take).is_hold()
            && let Some(right) = wanted.right.as_mut()
        {
            let index = |name: &str| poses.poses.iter().position(|pose| pose.name == name);
            let fingers: Option<Vec<(usize, f32)>> = hold_fingers(finger, thumb)
                .into_iter()
                .map(|(name, share)| Some((index(name)?, share)))
                .collect();
            if let Some(fingers) = fingers {
                right.fingers = fingers;
            }
        }
        if *hands != wanted {
            *hands = wanted;
        }
        if *grip != next {
            *grip = next;
        }
    }
}

/// The rifles the takes were made with, kept once they have been put
/// together: the one the game gives, and one with the takes' foregrip.
#[derive(Default)]
struct MadeOn(Option<(Spec, Option<Spec>)>);

type Rebuilt<'a> = (Entity, &'a Assembly, Option<&'a GripShift>);

/// Works out each rifle's grip shift when it is given and whenever what
/// is fitted to it, or how its parts are set, changes.
fn shift_grips(
    mut commands: Commands,
    (motion, grips): (Res<RifleMotion>, Res<Grips>),
    (defs, builds): (Res<Definitions>, Res<Builds>),
    mut made_on: Local<MadeOn>,
    rifles: Query<Rebuilt, (With<HeldRifle>, Changed<Assembly>)>,
) {
    for (rifle, assembly, shift) in &rifles {
        if made_on.0.is_none() {
            let spec = |build: Option<&str>| held::spec_of_takes(&motion, build, &defs, &builds);
            made_on.0 = spec(grips.build.as_deref()).map(|bare| {
                let gripped = grips.gripped.as_deref().and_then(|build| spec(Some(build)));
                (bare, gripped)
            });
        }
        let Some((made_on, gripped)) = &made_on.0 else {
            return;
        };
        let next = GripShift::between(
            made_on,
            gripped.as_ref(),
            &assembly.spec,
            &defs,
            grips.reach,
        );
        if shift != Some(&next) {
            // Said once for each build: a part the hand cannot be moved
            // to.
            let (hold, shift) = if next.bare {
                (READY_BARE, next.for_bare())
            } else {
                (READY, next)
            };
            if let Some(hold) = motion.find(hold) {
                for (side, contact) in [(Side::Left, LEFT_CONTACT), (Side::Right, RIGHT_CONTACT)] {
                    let wrist = grips.wrist(&motion, hold, side, 0.0);
                    if let Some(by) = shift.beyond(side, wrist) {
                        warn!(
                            "rifle grip: the {contact} point of this build is {:.0} mm past \
                             the reach of the takes; the hand stays where they have it",
                            by * 1000.0
                        );
                    }
                }
            }
            commands.entity(rifle).insert(next);
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        (
            fill.after(RifleSystems).after(super::held::HeldSystems),
            shift_grips.after(ModelSystems),
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a hold the right hand's fingers are the trigger finger's pose
    /// (handoff W5) with the thumb's share of the way to the selector
    /// taken out of it.
    #[test]
    fn the_trigger_finger_and_the_thumb_share_the_hand() {
        use crate::weapon::trigger::{INDEXED, ON_TRIGGER, PRESSED};
        assert_eq!(HOLD_POSE, INDEXED);
        assert_eq!(hold_fingers(None, 0.0), [(INDEXED, 1.0)]);
        let on = TriggerFinger {
            on_trigger: 1.0,
            pressed: 0.0,
        };
        assert_eq!(hold_fingers(Some(&on), 0.0), [(ON_TRIGGER, 1.0)]);
        let pressed = TriggerFinger {
            on_trigger: 1.0,
            pressed: 1.0,
        };
        assert_eq!(hold_fingers(Some(&pressed), 0.0), [(PRESSED, 1.0)]);
        // Half way to the selector the grip's pose has the other half.
        assert_eq!(
            hold_fingers(Some(&on), 0.5),
            [(ON_TRIGGER, 0.5), (THUMB_POSE, 0.5)]
        );
        // Every pose it names is one of the hand's.
        let poses = HandPoses::from_repository();
        for name in [INDEXED, ON_TRIGGER, PRESSED, THUMB_POSE] {
            assert!(poses.poses.iter().any(|pose| pose.name == name), "{name}");
        }
    }

    /// In the hands the weights are the ones a held rifle always had;
    /// in the slot the hands are not on it; on the way the right hand
    /// goes to the grip in full and the left follows over the last
    /// half, with no jump anywhere.
    #[test]
    fn the_hands_take_a_rifle_on_its_way_up() {
        let (right, left) = on_the_way_weights(1.0);
        assert!((right - RIGHT_WEIGHT).abs() < 1e-6 && left == 1.0);
        let (right, left) = on_the_way_weights(0.0);
        assert!((right - RIGHT_WEIGHT).abs() < 1e-6 && left == 0.0);
        let (right, left) = on_the_way_weights(0.5);
        assert!((right - 1.0).abs() < 1e-6 && left == 0.0);
        let mut last = on_the_way_weights(0.0);
        for step in 1..=100 {
            let now = on_the_way_weights(step as f32 / 100.0);
            assert!((now.0 - last.0).abs() < 0.06 && (now.1 - last.1).abs() < 0.06);
            assert!(now.1 >= last.1, "the left hand only closes");
            last = now;
        }
    }
}

/// As `held::check_systems`.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(fill).initialize(world);
    IntoSystem::into_system(shift_grips).initialize(world);
}
