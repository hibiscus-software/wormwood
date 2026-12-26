/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rifle layer: which takes a character is in, how much of each, and
//! where each is in time.
//!
//! Whoever owns a character writes its [`RifleDrive`]: the hold it is in
//! and a handling take to play over it. [`advance`] (in `Update`) moves
//! the takes on and works out the layer for the frame ([`RifleLayer`]);
//! [`play`] (in `PostUpdate`, before the locomotion driver) puts the
//! weights and times on the clips of the shared graph.
//!
//! The takes are clips under the same blend node as the locomotion. A
//! take of the upper body is masked off the pelvis and legs, so while
//! the layer is full the upper body is the take's and the legs go on as
//! they were: the locomotion's own weights are scaled down to almost
//! nothing ([`RifleLayer::locomotion`]), which leaves it everything
//! where it is alone and next to nothing where it is not. `ProneSight`
//! is not masked: it takes the whole body.
//!
//! A take of the upper body was made on a pelvis that stood still. On
//! one that walks, the chest would roll with the hips and the rifle with
//! it, so each take says where the chest is in the character's own
//! space, and [`hold_chest`] turns the spine until it is there
//! (`AnimationStages::Procedural`). The arms, the head and the rifle
//! ride on the chest.

use bevy::prelude::*;

use super::data::{Layer, RifleMotion, TakeId};
use crate::character::{
    animation::{AnimationRig, LocomotionGraph, reach},
    skeleton::{Bone, CharacterSkeleton, SPINE_JOINTS},
};

/// How long one hold takes to give way to another, seconds.
const HOLD_FADE_S: f32 = 0.18;
/// How long a handling take takes to come in over its hold and to give
/// way to it again, seconds. Short: a take starts and ends in its hold.
const TAKE_IN_S: f32 = 0.033;
const TAKE_OUT_S: f32 = 0.1;
/// A hold with less of the layer than this, on its way out, is gone.
const GONE: f32 = 1e-3;
/// What is left to the locomotion's clips where a take has the body:
/// not nothing, so that it still has all of the joints the take leaves
/// alone.
const LOCOMOTION_FLOOR: f32 = 1e-4;

/// What a character is doing with its rifle, by its owner.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(RifleLayer, ChestHeld)]
pub struct RifleDrive {
    /// The hold it is in; none, and the rifle layer is off.
    pub hold: Option<TakeId>,
    /// The holds it is in where it is in more than one, and the share
    /// of the layer each has (a weapon on its way to the eye, handoff
    /// W3). The owner eases them: the layer takes them as they are.
    /// Empty, and it is in `hold` alone.
    pub mix: Vec<(TakeId, f32)>,
    /// How much of the sighted takes' own view is the owner's view: 1
    /// and the eye is where the takes have it, 0 and the owner keeps
    /// the eye where it is and brings the rifle to it (handoff W3).
    pub take_view: f32,
    /// A handling take to start, taken by the layer. It is played over
    /// its own hold, which the layer goes to.
    pub play: Option<TakeId>,
    /// How the take in `play` is to be played; taken with it (handoff
    /// W4b).
    pub play_as: PlayAs,
    /// Ends the handling take in progress: it gives way to the holds
    /// over this many seconds. Taken by the layer.
    pub stop: Option<f32>,
    /// How fast the takes run: 1 as made, 0 stopped.
    pub rate: f32,
    /// A handling take starts again when it ends.
    pub repeat: bool,
    /// Seconds to move the takes on by once, whatever the rate; taken by
    /// the layer.
    pub step: f32,
}

impl Default for RifleDrive {
    fn default() -> Self {
        Self {
            hold: None,
            mix: Vec::new(),
            take_view: 1.0,
            play: None,
            play_as: PlayAs::default(),
            stop: None,
            rate: 1.0,
            repeat: false,
            step: 0.0,
        }
    }
}

/// How a handling take is asked to be played (handoff W4b): faster or
/// slower than it was made, from a moment of it other than its start,
/// and coming in over the take before it and not at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayAs {
    /// How fast it runs: 1 as made. Its events come that much sooner.
    pub rate: f32,
    /// Seconds into the take at which it starts. Events before that are
    /// not passed.
    pub from: f32,
    /// Seconds over which it takes the place of the take being played,
    /// which stays where it was meanwhile; none, and it comes in at
    /// once over its hold.
    pub blend: f32,
}

impl Default for PlayAs {
    fn default() -> Self {
        Self {
            rate: 1.0,
            from: 0.0,
            blend: 0.0,
        }
    }
}

/// A character that is to have the rifle of the takes in its hands,
/// whether or not it owns one (`weapon::held` gives it one).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct WantsRifle;

/// Something happened in a take a character is playing: the moment the
/// shot breaks, the magazine comes free, the bolt goes home. Nothing
/// acts on these yet; the weapon logic will.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct RifleEvent {
    pub character: Entity,
    /// The take, by name.
    pub take: String,
    pub name: String,
}

/// A take being played and where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    pub take: TakeId,
    /// Its share of the pose.
    pub weight: f32,
    /// Seconds into it.
    pub time: f32,
}

/// A handling take in progress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playing {
    pub take: TakeId,
    /// Seconds into it.
    pub at: f32,
    /// How fast it runs, where it started and how long it takes to come
    /// in ([`PlayAs`]).
    pub rate: f32,
    pub from: f32,
    pub blend: f32,
}

/// A handling take that has given way to another, or was stopped, and
/// is on its way out where it stood.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Leaving {
    take: TakeId,
    at: f32,
    /// The share of the pose it had, the seconds it has left and the
    /// seconds it was given.
    weight: f32,
    left: f32,
    over: f32,
}

/// The rifle layer of a character this frame.
#[derive(Component, Clone, Debug, Default)]
pub struct RifleLayer {
    /// How much of the layer each hold has, by [`TakeId`].
    holds: Vec<f32>,
    /// Seconds, for the holds.
    clock: f32,
    playing: Option<Playing>,
    leaving: Option<Leaving>,
    /// The share of the layer the take being played had last.
    took: f32,
    /// Every take with a share of the pose.
    pub shares: Vec<Share>,
    /// The share of the upper body that is the takes'.
    pub upper: f32,
    /// The share of the whole body that is a take's.
    pub full: f32,
    /// The share of the view that is down the sights.
    pub sighted: f32,
    /// The eye in the head joint's space, and how the view is turned
    /// from the way the character looks; of use while `sighted` is not
    /// nothing.
    pub eye: Vec3,
    pub sway: Quat,
}

impl RifleLayer {
    /// What is left to the locomotion's clips.
    pub fn locomotion(&self) -> f32 {
        (1.0 - self.upper - self.full).max(LOCOMOTION_FLOOR)
    }

    /// The handling take in progress.
    pub fn playing(&self) -> Option<Playing> {
        self.playing
    }

    /// Seconds into the holds.
    pub fn clock(&self) -> f32 {
        self.clock
    }

    /// A take that was being played goes out where it stands, over
    /// `over` seconds.
    fn leave(&mut self, playing: Playing, over: f32) {
        let over = if over > 0.0 { over } else { TAKE_OUT_S };
        self.leaving = Some(Leaving {
            take: playing.take,
            at: playing.at,
            weight: self.took,
            left: over,
            over,
        });
    }

    /// Moves the layer on by `dt` seconds of the takes and `fade`
    /// seconds of the fades between them, and returns the events that
    /// were passed.
    pub fn advance(
        &mut self,
        motion: &RifleMotion,
        drive: &mut RifleDrive,
        dt: f32,
        fade: f32,
    ) -> Vec<(TakeId, usize)> {
        self.holds.resize(motion.takes.len(), 0.0);
        let mut passed = Vec::new();
        let mut before = self.playing.map(|playing| playing.at);
        if let Some(over) = drive.stop.take()
            && let Some(playing) = self.playing.take()
        {
            self.leave(playing, over);
            before = None;
        }
        if let Some(take) = drive.play.take().filter(|take| take.0 < motion.takes.len()) {
            let how = std::mem::take(&mut drive.play_as);
            if motion.get(take).is_hold() {
                drive.hold = Some(take);
            } else {
                drive.hold = Some(motion.hold_of(take));
                let from = how.from.clamp(0.0, motion.get(take).duration);
                let blend = how.blend.max(0.0);
                // The take before it stays where it was and goes out as
                // this one comes in. One clip cannot be at two moments,
                // so a take that follows itself starts at once.
                if blend > 0.0
                    && let Some(old) = self.playing.filter(|old| old.take != take)
                {
                    self.leave(old, blend);
                }
                self.playing = Some(Playing {
                    take,
                    at: from,
                    rate: if how.rate > 0.0 { how.rate } else { 1.0 },
                    from,
                    blend,
                });
                // An event at the very moment it starts is passed too.
                before = Some(if from > 0.0 { from - 1e-4 } else { -1.0 });
            }
        }
        let wanted = drive.hold.filter(|hold| motion.get(*hold).is_hold());
        // What each hold is to have of the layer.
        let mixed: f32 = drive
            .mix
            .iter()
            .filter(|(hold, share)| hold.0 < motion.takes.len() && *share > 0.0)
            .map(|(_, share)| share)
            .sum();
        let target = |hold: usize| -> f32 {
            if mixed > 0.0 {
                drive
                    .mix
                    .iter()
                    .filter(|(of, share)| of.0 == hold && *share > 0.0)
                    .map(|(_, share)| share / mixed)
                    .sum()
            } else if wanted == Some(TakeId(hold)) {
                1.0
            } else {
                0.0
            }
        };
        let follow = 1.0 - (-fade / HOLD_FADE_S).exp();
        for (hold, weight) in self.holds.iter_mut().enumerate() {
            let target = target(hold);
            *weight += (target - *weight) * follow;
            if target == 0.0 && *weight < GONE {
                *weight = 0.0;
            }
        }
        // The holds are a share of the layer each, never more than all
        // of it between them.
        let mut total: f32 = self.holds.iter().sum();
        if mixed > 0.0 {
            // A mix is its owner's: what there is of the layer is
            // shared out as it says, without a fade of the layer's own.
            total = total.min(1.0);
            for (hold, weight) in self.holds.iter_mut().enumerate() {
                *weight = total * target(hold);
            }
        } else if total > 1.0 {
            self.holds.iter_mut().for_each(|weight| *weight /= total);
        }
        let amount = total.min(1.0);
        self.clock = (self.clock + dt).max(0.0);

        // The shares of what the layer has: the take being played, the
        // one on its way out, and the holds under them.
        let mut over = 0.0;
        self.shares.clear();
        if let Some(mut playing) = self.playing {
            let take = motion.get(playing.take);
            playing.at = (playing.at + dt * playing.rate).max(0.0);
            let from = before.unwrap_or(playing.at);
            passed.extend(
                take.events
                    .iter()
                    .enumerate()
                    .filter(|(_, event)| from < event.time && event.time <= playing.at)
                    .map(|(event, _)| (playing.take, event)),
            );
            if playing.at >= take.duration {
                self.playing = drive.repeat.then_some(Playing {
                    at: 0.0,
                    from: 0.0,
                    blend: 0.0,
                    ..playing
                });
                playing.at = take.duration;
            } else {
                self.playing = Some(playing);
            }
            // In over its first moments, out over its last, by the
            // clock and not by the take's own time.
            let come_in = if playing.blend > 0.0 {
                playing.blend
            } else {
                TAKE_IN_S
            };
            over = ((playing.at - playing.from) / playing.rate / come_in)
                .min((take.duration - playing.at) / playing.rate / TAKE_OUT_S)
                .clamp(0.0, 1.0);
            if drive.repeat {
                over = 1.0;
            }
            self.shares.push(Share {
                take: playing.take,
                weight: over * amount,
                time: playing.at,
            });
        }
        self.took = over;
        let mut gone = 0.0;
        if let Some(mut leaving) = self.leaving.take() {
            leaving.left -= fade;
            if leaving.left > 0.0 {
                gone = (leaving.weight * leaving.left / leaving.over).min(1.0 - over);
                self.shares.push(Share {
                    take: leaving.take,
                    weight: gone * amount,
                    time: leaving.at,
                });
                self.leaving = Some(leaving);
            }
        }
        let under = if amount > 0.0 {
            (1.0 - over - gone).max(0.0)
        } else {
            0.0
        };
        for (hold, weight) in self.holds.iter().enumerate() {
            let take = TakeId(hold);
            self.shares.push(Share {
                take,
                weight: weight * under,
                time: motion.get(take).wrapped(self.clock),
            });
        }
        self.shares.retain(|share| share.weight > 0.0);

        let of = |layer: Layer| -> f32 {
            self.shares
                .iter()
                .filter(|share| motion.get(share.take).layer == layer)
                .map(|share| share.weight)
                .sum()
        };
        (self.upper, self.full) = (of(Layer::Upper), of(Layer::Full));

        // The view: of the takes that are down the sights.
        let mut sighted = 0.0;
        let (mut eye, mut sway) = (Vec3::ZERO, Quat::IDENTITY);
        for share in &self.shares {
            let Some((at, turned)) = motion.view(share.take, share.time) else {
                continue;
            };
            sighted += share.weight;
            let part = share.weight / sighted;
            eye = eye.lerp(at, part);
            sway = sway.slerp(turned, part);
        }
        let sighted = sighted * drive.take_view.clamp(0.0, 1.0);
        (self.sighted, self.eye, self.sway) = (sighted, eye, sway);
        passed
    }

    /// Where the takes have the chest, in the character's own space;
    /// nothing while no take of the upper body is playing.
    pub fn chest(&self, motion: &RifleMotion) -> Option<Quat> {
        let mut total = 0.0;
        let mut chest = None;
        for share in &self.shares {
            if motion.get(share.take).layer != Layer::Upper {
                continue;
            }
            total += share.weight;
            let there = motion.chest(share.take, share.time);
            chest = Some(chest.map_or(there, |so_far: Quat| {
                so_far.slerp(there, share.weight / total)
            }));
        }
        chest
    }
}

/// When the rifle layers are moved on, in `Update`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RifleSystems;

/// Moves every character's takes on and tells of what happened in them.
pub(in crate::character::animation) fn advance(
    time: Res<Time>,
    motion: Res<RifleMotion>,
    mut characters: Query<(Entity, &mut RifleDrive, &mut RifleLayer)>,
    mut events: MessageWriter<RifleEvent>,
) {
    let fade = time.delta_secs();
    for (character, mut drive, mut layer) in &mut characters {
        // Nothing to do, and nothing left of what was done.
        if drive.hold.is_none()
            && drive.mix.is_empty()
            && drive.play.is_none()
            && layer.shares.is_empty()
        {
            continue;
        }
        let dt = fade * drive.rate + drive.step;
        let drive = drive.bypass_change_detection();
        drive.step = 0.0;
        for (take, event) in layer.advance(&motion, drive, dt, fade) {
            let take = motion.get(take);
            events.write(RifleEvent {
                character,
                take: take.name.clone(),
                name: take.events[event].name.clone(),
            });
        }
    }
}

/// Puts the layer on the clips of the shared graph.
pub(in crate::character::animation) fn play(
    graph: Option<Res<LocomotionGraph>>,
    rigs: Query<(&AnimationRig, &RifleLayer)>,
    mut players: Query<&mut AnimationPlayer>,
) {
    let Some(graph) = graph else {
        return;
    };
    for (rig, layer) in &rigs {
        let Ok(mut player) = players.get_mut(rig.player) else {
            continue;
        };
        for (take, &node) in graph.rifle.iter().enumerate() {
            let Some(playing) = player.animation_mut(node) else {
                continue;
            };
            let share = layer.shares.iter().find(|share| share.take.0 == take);
            let weight = share.map_or(0.0, |share| share.weight);
            if playing.weight() != weight {
                playing.set_weight(weight);
            }
            if let Some(share) = share {
                playing.set_seek_time(share.time);
            }
        }
    }
}

/// What the chest hold last left on the lowest spine joint, to tell a
/// pose applied this frame from its own work of the frame before.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ChestHeld(Option<Quat>);

/// The turn, in the character's own space, that takes a chest at `now`
/// the share `amount` of the way to `wanted`.
pub fn chest_turn(now: Quat, wanted: Quat, amount: f32) -> Quat {
    Quat::IDENTITY.slerp((wanted * now.inverse()).normalize(), amount.clamp(0.0, 1.0))
}

/// Turns the spine until the chest is where the takes have it, by as
/// much as the upper body is theirs. The turn is shared out evenly up
/// the spine.
pub(in crate::character::animation) fn hold_chest(
    motion: Res<RifleMotion>,
    mut rigs: Query<(Entity, &CharacterSkeleton, &RifleLayer, &mut ChestHeld), With<AnimationRig>>,
    parents: Query<&ChildOf>,
    mut joints: Query<&mut Transform>,
) {
    for (body, skeleton, layer, mut held) in &mut rigs {
        let (Some(wanted), Some(lowest), Some(chest)) = (
            layer.chest(&motion).filter(|_| layer.upper > 0.0),
            skeleton.get(Bone::Spine(1)),
            skeleton.get(Bone::Spine(SPINE_JOINTS)),
        ) else {
            held.0 = None;
            continue;
        };
        // Not posed since it was last held: leave it.
        if joints
            .get(lowest)
            .is_ok_and(|joint| Some(joint.rotation) == held.0)
        {
            continue;
        }
        let facing = |joints: &Query<&mut Transform>| {
            reach::in_body(chest, body, &parents, joints)
                .map(|placed| placed.to_scale_rotation_translation().1)
        };
        let Some(now) = facing(&joints) else {
            continue;
        };
        let goal = chest_turn(now, wanted, layer.upper) * now;
        for n in 1..=SPINE_JOINTS {
            let (Some(joint), Some(now)) = (skeleton.get(Bone::Spine(n)), facing(&joints)) else {
                break;
            };
            let left = f32::from(SPINE_JOINTS - n + 1);
            let turn = chest_turn(now, goal, 1.0 / left);
            if reach::turn_joint(joint, turn, body, &parents, &mut joints).is_none() {
                break;
            }
        }
        held.0 = joints.get(lowest).ok().map(|joint| joint.rotation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(
        layer: &mut RifleLayer,
        motion: &RifleMotion,
        drive: &mut RifleDrive,
        seconds: f32,
    ) -> Vec<String> {
        let mut told = Vec::new();
        let frames = (seconds * 60.0).round() as usize;
        for _ in 0..frames {
            for (take, event) in layer.advance(motion, drive, 1.0 / 60.0, 1.0 / 60.0) {
                told.push(motion.get(take).events[event].name.clone());
            }
        }
        told
    }

    fn weight(layer: &RifleLayer, take: TakeId) -> f32 {
        layer
            .shares
            .iter()
            .find(|share| share.take == take)
            .map_or(0.0, |share| share.weight)
    }

    /// A hold takes the upper body and leaves the legs to the
    /// locomotion; without one the layer is off.
    #[test]
    fn a_hold_takes_the_upper_body() {
        let motion = RifleMotion::from_repository();
        let ready = motion.find("Ready").unwrap();
        let mut layer = RifleLayer::default();
        let mut drive = RifleDrive::default();
        run(&mut layer, &motion, &mut drive, 0.5);
        assert!(layer.shares.is_empty());
        assert_eq!(layer.locomotion(), 1.0);
        assert!(layer.chest(&motion).is_none());

        drive.hold = Some(ready);
        run(&mut layer, &motion, &mut drive, 0.09);
        // Half way in, the upper body is shared.
        assert!((0.2..0.6).contains(&layer.upper), "{}", layer.upper);
        assert!((layer.locomotion() + layer.upper - 1.0).abs() < 1e-6);
        run(&mut layer, &motion, &mut drive, 2.0);
        assert!((layer.upper - 1.0).abs() < 1e-4);
        assert_eq!(layer.full, 0.0);
        assert!(layer.locomotion() <= 2e-4 && layer.locomotion() > 0.0);
        assert_eq!(layer.sighted, 0.0);
        assert!(layer.chest(&motion).is_some());

        // From the low ready up into the sights: the two cross over and
        // are all of the layer between them all the way.
        let sight = motion.find("Sight").unwrap();
        drive.hold = Some(sight);
        for _ in 0..120 {
            layer.advance(&motion, &mut drive, 1.0 / 60.0, 1.0 / 60.0);
            assert!((layer.upper - 1.0).abs() < 1e-3, "{}", layer.upper);
        }
        assert_eq!(weight(&layer, ready), 0.0);
        assert!((layer.sighted - 1.0).abs() < 1e-3);

        // Down prone the whole body is the take's.
        drive.hold = motion.find("ProneSight");
        run(&mut layer, &motion, &mut drive, 2.0);
        assert!((layer.full - 1.0).abs() < 1e-3 && layer.upper == 0.0);
        assert!(layer.chest(&motion).is_none());

        // And off again.
        drive.hold = None;
        run(&mut layer, &motion, &mut drive, 2.0);
        assert!(layer.shares.is_empty());
        assert_eq!(layer.locomotion(), 1.0);
    }

    /// A mix of holds is taken as its owner has it, with no fade of
    /// the layer's own on top; the layer still comes in and goes out
    /// in its own time.
    #[test]
    fn a_mix_of_holds_is_taken_as_it_is() {
        let motion = RifleMotion::from_repository();
        let [ready, sight, crouch, prone] =
            ["Ready", "Sight", "CrouchSight", "ProneSight"].map(|name| motion.find(name).unwrap());
        let mut layer = RifleLayer::default();
        let mut drive = RifleDrive {
            hold: Some(ready),
            mix: vec![(ready, 1.0)],
            ..default()
        };
        run(&mut layer, &motion, &mut drive, 0.09);
        assert!((0.2..0.6).contains(&layer.upper), "{}", layer.upper);
        run(&mut layer, &motion, &mut drive, 2.0);
        assert!((weight(&layer, ready) - 1.0).abs() < 1e-4);

        // One frame later the mix is the layer's, to the last part.
        drive.mix = vec![(ready, 0.25), (sight, 0.45), (crouch, 0.3)];
        layer.advance(&motion, &mut drive, 1.0 / 60.0, 1.0 / 60.0);
        for (take, share) in [(ready, 0.25), (sight, 0.45), (crouch, 0.3)] {
            assert!((weight(&layer, take) - share).abs() < 1e-4);
        }
        assert!((layer.upper - 1.0).abs() < 1e-4);
        assert!((layer.sighted - 0.75).abs() < 1e-4);

        // An owner that keeps the eye has none of the takes' view.
        drive.take_view = 0.0;
        layer.advance(&motion, &mut drive, 1.0 / 60.0, 1.0 / 60.0);
        assert_eq!(layer.sighted, 0.0);
        drive.take_view = 1.0;

        // Going prone the whole body's take has its share.
        drive.mix = vec![(ready, 0.5), (prone, 0.5)];
        layer.advance(&motion, &mut drive, 1.0 / 60.0, 1.0 / 60.0);
        assert!((layer.full - 0.5).abs() < 1e-4 && (layer.upper - 0.5).abs() < 1e-4);

        // Without a mix or a hold the layer goes out.
        (drive.mix, drive.hold) = (Vec::new(), None);
        run(&mut layer, &motion, &mut drive, 2.0);
        assert!(layer.shares.is_empty());
    }

    /// A handling take plays once over its hold, tells of each of its
    /// events once and in order, and leaves the hold as it was.
    #[test]
    fn a_handling_take_plays_over_its_hold() {
        let motion = RifleMotion::from_repository();
        let ready = motion.find("Ready").unwrap();
        let sight = motion.find("Sight").unwrap();
        let mut layer = RifleLayer::default();
        let mut drive = RifleDrive {
            hold: Some(sight),
            ..default()
        };
        run(&mut layer, &motion, &mut drive, 1.0);

        // The magazine comes out from the low ready: the layer goes
        // there.
        let mag_out = motion.find("MagOut").unwrap();
        drive.play = Some(mag_out);
        let told = run(&mut layer, &motion, &mut drive, 0.6);
        assert_eq!(drive.play, None);
        assert_eq!(drive.hold, Some(ready));
        assert_eq!(told, ["release", "detach"]);
        assert!(weight(&layer, mag_out) > 0.95);
        assert!((layer.upper - 1.0).abs() < 1e-3);
        let at = layer.playing().unwrap().at;
        assert!((at - 0.6).abs() < 1e-3, "{at}");
        let told = run(&mut layer, &motion, &mut drive, 1.0);
        assert_eq!(told, ["retain"]);
        assert_eq!(layer.playing(), None);
        assert!((weight(&layer, ready) - 1.0).abs() < 1e-3);

        // A shot is over in a third of a second; its first event is 40 ms
        // in and is not missed at any frame rate.
        for rate in [20.0, 60.0, 240.0] {
            drive.play = motion.find("SightShot");
            let mut told = Vec::new();
            for _ in 0..(0.5 * rate) as usize {
                for (take, event) in layer.advance(&motion, &mut drive, 1.0 / rate, 1.0 / rate) {
                    told.push(motion.get(take).events[event].name.clone());
                }
            }
            assert_eq!(told, ["fire", "eject", "reset"], "{rate} frames a second");
            assert_eq!(drive.hold, Some(sight));
        }

        // Stopped, nothing moves; a step moves it by that much.
        drive.play = motion.find("Cycle");
        layer.advance(&motion, &mut drive, 0.0, 1.0 / 60.0);
        assert_eq!(layer.playing().unwrap().at, 0.0);
        let told = layer.advance(&motion, &mut drive, 0.58, 0.0);
        assert_eq!(told.len(), 1);
        assert!((layer.playing().unwrap().at - 0.58).abs() < 1e-6);

        // Repeating, it starts again at its end.
        drive.repeat = true;
        let told = run(&mut layer, &motion, &mut drive, 1.2);
        assert_eq!(told.len(), 6, "{told:?}");
        assert!(layer.playing().is_some());
    }

    /// The chest is turned by as much as the upper body is the takes'.
    #[test]
    fn the_chest_goes_where_the_take_has_it() {
        let now = Quat::from_rotation_y(0.3) * Quat::from_rotation_x(0.2);
        let wanted = Quat::from_rotation_y(-0.2) * Quat::from_rotation_z(0.1);
        let there = chest_turn(now, wanted, 1.0) * now;
        assert!(there.angle_between(wanted) < 2e-3);
        let none = chest_turn(now, wanted, 0.0) * now;
        assert!(none.angle_between(now) < 2e-3);
        // Shared out up the spine as the hold does it, the last joint
        // has it there.
        let mut chest = now;
        for n in 1..=SPINE_JOINTS {
            let left = f32::from(SPINE_JOINTS - n + 1);
            chest = chest_turn(chest, wanted, 1.0 / left) * chest;
        }
        assert!(chest.angle_between(wanted) < 2e-3);
        // Each joint took the same share.
        let whole = now.angle_between(wanted);
        let first = (chest_turn(now, wanted, 0.2) * now).angle_between(now);
        assert!((first - whole / 5.0).abs() < 2e-3);
    }

    /// The graph does with the layer's weights what the layer counts on
    /// (Bevy's blend, not a copy of it): with a hold all the way in, the
    /// joints of the upper body are the take's and the legs, which the
    /// take is masked off, are the locomotion's still; half way in, the
    /// upper body is half way between; and a take of the whole body has
    /// the legs as well.
    #[test]
    fn the_graph_keeps_the_legs_on_the_locomotion() {
        use bevy::animation::{AnimatedBy, AnimationPlugin, AnimationTargetId, animated_field};

        use crate::character::animation::{LOWER_BODY_MASK_GROUP, UPPER_BODY_MASK_GROUP};

        // A turn about Z of so many degrees, held for the clip's length.
        let turn = |degrees: f32| Quat::from_rotation_z(degrees.to_radians());
        let (leg, arm) = (Name::new("leg"), Name::new("arm"));
        let ids = [
            AnimationTargetId::from_name(&leg),
            AnimationTargetId::from_name(&arm),
        ];
        let clip = |turns: [f32; 2]| {
            let mut clip = AnimationClip::default();
            for (id, degrees) in ids.iter().zip(turns) {
                clip.add_curve_to_target(
                    *id,
                    AnimatableCurve::new(
                        animated_field!(Transform::rotation),
                        UnevenSampleAutoCurve::new([(0.0, turn(degrees)), (1.0, turn(degrees))])
                            .unwrap(),
                    ),
                );
            }
            clip
        };

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            TransformPlugin,
            AnimationPlugin,
        ));
        let mut clips = app.world_mut().resource_mut::<Assets<AnimationClip>>();
        // The locomotion: two clips that share the pose evenly. The
        // takes: one of the upper body, one of the whole.
        let walk = [clips.add(clip([10.0, 10.0])), clips.add(clip([30.0, 30.0]))];
        let upper = clips.add(clip([80.0, 80.0]));
        let full = clips.add(clip([-40.0, -40.0]));
        let mut graph = AnimationGraph::new();
        let layers = graph.add_additive_blend(1.0, graph.root);
        let poses = graph.add_blend(1.0, layers);
        let walk = walk.map(|clip| graph.add_clip(clip, 1.0, poses));
        let upper = graph.add_clip_with_mask(upper, 1 << LOWER_BODY_MASK_GROUP, 1.0, poses);
        let full = graph.add_clip_with_mask(full, 0, 1.0, poses);
        graph.add_target_to_mask_group(ids[0], LOWER_BODY_MASK_GROUP);
        graph.add_target_to_mask_group(ids[1], UPPER_BODY_MASK_GROUP);
        let graph = app
            .world_mut()
            .resource_mut::<Assets<AnimationGraph>>()
            .add(graph);
        let mut player = AnimationPlayer::default();
        for node in [walk[0], walk[1], upper, full] {
            player.play(node).set_weight(0.0).pause();
        }
        let world = app.world_mut();
        let root = world.spawn((player, AnimationGraphHandle(graph))).id();
        let joints = [
            world
                .spawn((leg, ids[0], AnimatedBy(root), Transform::default()))
                .id(),
            world
                .spawn((arm, ids[1], AnimatedBy(root), Transform::default()))
                .id(),
        ];

        // The turn of the leg and of the arm, degrees, with so much of
        // the upper body and of the whole given to the takes.
        let mut posed = |upper_share: f32, full_share: f32| -> [f32; 2] {
            let layer = RifleLayer {
                upper: upper_share,
                full: full_share,
                ..default()
            };
            let left = layer.locomotion();
            let mut player = app.world_mut().get_mut::<AnimationPlayer>(root).unwrap();
            let weights = [0.5 * left, 0.5 * left, upper_share, full_share];
            for (node, weight) in [walk[0], walk[1], upper, full].into_iter().zip(weights) {
                player.animation_mut(node).unwrap().set_weight(weight);
            }
            // The graph is taken up a frame after it is made.
            app.update();
            app.update();
            joints.map(|joint| {
                let rotation = app.world().get::<Transform>(joint).unwrap().rotation;
                rotation.to_euler(EulerRot::ZYX).0.to_degrees()
            })
        };

        // The locomotion alone: both joints half way between its clips.
        let [leg, arm] = posed(0.0, 0.0);
        assert!(
            (leg - 20.0).abs() < 0.01 && (arm - 20.0).abs() < 0.01,
            "{leg} {arm}"
        );
        // A hold of the upper body all the way in.
        let [leg, arm] = posed(1.0, 0.0);
        assert!((leg - 20.0).abs() < 0.01, "the leg is at {leg}");
        assert!((arm - 80.0).abs() < 0.02, "the arm is at {arm}");
        // Half way in.
        let [leg, arm] = posed(0.5, 0.0);
        assert!((leg - 20.0).abs() < 0.01, "the leg is at {leg}");
        assert!((arm - 50.0).abs() < 0.5, "the arm is at {arm}");
        // The whole body.
        let [leg, arm] = posed(0.0, 1.0);
        assert!(
            (leg + 40.0).abs() < 0.02 && (arm + 40.0).abs() < 0.02,
            "{leg} {arm}"
        );
    }

    /// Handoff W4b: a take is played at a rate, from a moment of it and
    /// in over the take before it, and is stopped where it stands.
    #[test]
    fn a_take_is_played_as_it_is_asked() {
        let motion = RifleMotion::from_repository();
        let [ready, mag_out, mag_in, cycle] =
            ["Ready", "MagOut", "MagIn", "Cycle"].map(|name| motion.find(name).unwrap());
        let mut layer = RifleLayer::default();
        let mut drive = RifleDrive {
            hold: Some(ready),
            ..default()
        };
        run(&mut layer, &motion, &mut drive, 1.0);

        // At 1.4 times its events come that much sooner.
        drive.play = Some(mag_out);
        drive.play_as = PlayAs {
            rate: 1.4,
            ..default()
        };
        let told = run(&mut layer, &motion, &mut drive, 0.5);
        assert_eq!(drive.play_as, PlayAs::default(), "taken with the take");
        assert_eq!(told, ["release", "detach"]);
        let at = layer.playing().unwrap().at;
        assert!((at - 0.7).abs() < 1e-3, "{at}");

        // The next comes in over a tenth of a second from 0.9 s of it:
        // the one before stays where it was and goes out, and what is
        // before 0.9 s is not told.
        drive.play = Some(mag_in);
        drive.play_as = PlayAs {
            rate: 1.4,
            from: 0.9,
            blend: 0.1,
        };
        let mut told = Vec::new();
        for _ in 0..3 {
            for (take, event) in layer.advance(&motion, &mut drive, 1.0 / 60.0, 1.0 / 60.0) {
                told.push(motion.get(take).events[event].name.clone());
            }
        }
        let (out, into) = (weight(&layer, mag_out), weight(&layer, mag_in));
        assert!(out > 0.2 && into > 0.2, "{out} {into}");
        let all: f32 = layer.shares.iter().map(|share| share.weight).sum();
        assert!((all - 1.0).abs() < 1e-3, "{all}");
        let stays = layer.shares.iter().find(|share| share.take == mag_out);
        assert!((stays.unwrap().time - at).abs() < 1e-6);
        told.extend(run(&mut layer, &motion, &mut drive, 0.15));
        assert_eq!(told, ["seat"]);
        assert_eq!(weight(&layer, mag_out), 0.0);
        assert!(weight(&layer, mag_in) > 0.95);

        // Stopped, it gives way to the hold over the time asked and
        // tells of nothing more.
        drive.stop = Some(0.2);
        let told = layer.advance(&motion, &mut drive, 1.0 / 60.0, 1.0 / 60.0);
        assert!(told.is_empty() && drive.stop.is_none());
        assert_eq!(layer.playing(), None);
        assert!(weight(&layer, mag_in) > 0.8);
        assert!(run(&mut layer, &motion, &mut drive, 0.1).is_empty());
        let half = weight(&layer, mag_in);
        assert!((0.2..0.6).contains(&half), "{half}");
        assert!(run(&mut layer, &motion, &mut drive, 0.15).is_empty());
        assert_eq!(weight(&layer, mag_in), 0.0);
        assert!((weight(&layer, ready) - 1.0).abs() < 1e-3);

        // A take lasts its length over its rate at any frame rate, and
        // tells of every event once.
        let length = motion.get(cycle).duration;
        let events = motion.get(cycle).events.len();
        for hz in [20.0_f32, 60.0, 144.0] {
            drive.play = Some(cycle);
            drive.play_as = PlayAs {
                rate: 1.6,
                ..default()
            };
            let (mut frames, mut told) = (0, 0);
            loop {
                told += layer.advance(&motion, &mut drive, 1.0 / hz, 1.0 / hz).len();
                frames += 1;
                if layer.playing().is_none() {
                    break;
                }
            }
            assert!((frames as f32 / hz - length / 1.6).abs() <= 1.0 / hz + 1e-4);
            assert_eq!(told, events, "{hz}");
        }

        // A take that follows itself starts again at once: one clip is
        // not at two moments.
        drive.play = Some(cycle);
        run(&mut layer, &motion, &mut drive, 0.5);
        drive.play = Some(cycle);
        drive.play_as = PlayAs {
            blend: 0.1,
            ..default()
        };
        layer.advance(&motion, &mut drive, 1.0 / 60.0, 1.0 / 60.0);
        assert!((layer.playing().unwrap().at - 1.0 / 60.0).abs() < 1e-6);
        let of_it = layer.shares.iter().filter(|share| share.take == cycle);
        assert_eq!(of_it.count(), 1);
    }
}
