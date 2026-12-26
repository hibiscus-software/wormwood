/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where the hands are on the rifle in each take:
//! `assets/data/grips/brn180.ron`, written by
//! `tools/player_motion/import_pilot.py` (handoffs 11c and 12c). The
//! hand solver of handoff 12 reads this to keep the hands on the rifle
//! while the legs and the back do something else. The takes were made
//! on a rifle with a foregrip; the holds named `_Bare` are the same
//! holds on one without ([`BARE`]).

use bevy::prelude::*;
use serde::Deserialize;

use super::{
    data::{RifleMotion, TakeId, Window, frames_at},
    poses::HandPoses,
};
use crate::{
    character::skeleton::{Bone, Side},
    core::tiered_textures::on_disk,
};

/// The data file, relative to the asset root.
const GRIPS_FILE: &str = "data/grips/brn180.ron";

/// What the name of a hold on a rifle with no foregrip ends in.
pub const BARE: &str = "_Bare";

/// How much of a finger pose a hand is in, frame by frame.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseWeights {
    pub name: String,
    pub weights: Vec<f32>,
}

/// One hand over a take.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandGrip {
    /// The place of the wrist joint in the rifle's space, frame by frame.
    pub frames: Vec<(Vec3, Quat)>,
    /// The finger poses the hand is in; none, and the fingers are the
    /// take's own.
    pub poses: Vec<PoseWeights>,
    /// When the hand is on what.
    pub contacts: Vec<Window>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TakeGrips {
    pub name: String,
    pub left: HandGrip,
    pub right: HandGrip,
}

impl TakeGrips {
    pub fn hand(&self, side: Side) -> &HandGrip {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }
}

/// Where a thing is put away: a place in the space of a joint.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StowSocket {
    pub name: String,
    /// The joint, by its name in a character file.
    pub parent: String,
    pub position: Vec3,
    /// What is kept there.
    pub anchor: String,
}

/// The wrist frame a grip pose was fitted at, in the rifle's space.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseFit {
    pub pose: String,
    /// The wrist joint, by its name in a character file.
    pub hand: String,
    pub position: Vec3,
    pub rotation: Quat,
    /// How far the selector and the trigger are moved in it, 0 to 1.
    pub selector: f32,
    pub trigger: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GripsFile {
    rifle: String,
    /// The build the rifle was put together as when the takes were
    /// made.
    #[serde(default)]
    build: Option<String>,
    /// A build with the foregrip the takes were made with.
    #[serde(default)]
    gripped: Option<String>,
    /// How far from where a take has it a hand can be moved to a part,
    /// metres.
    #[serde(default)]
    reach: f32,
    rate: f32,
    sockets: Vec<StowSocket>,
    fits: Vec<PoseFit>,
    clips: Vec<TakeGrips>,
}

/// The grips of every take, by [`TakeId`].
#[derive(Resource, Clone, Debug)]
pub struct Grips {
    pub rifle: String,
    /// The build of `weapon_builds.ron` the rifle is given as for the
    /// takes; none, and it is the first build of the rifle. It has no
    /// foregrip: the holds named `_Bare` are right for it.
    pub build: Option<String>,
    /// A build with the foregrip every other take was made with; none,
    /// and no take is for a foregrip.
    pub gripped: Option<String>,
    /// How far from where a take has it a hand can be moved to a part
    /// that is elsewhere on another build, metres.
    pub reach: f32,
    pub rate: f32,
    pub sockets: Vec<StowSocket>,
    pub fits: Vec<PoseFit>,
    pub takes: Vec<TakeGrips>,
}

impl Grips {
    pub fn load(motion: &RifleMotion, poses: &HandPoses) -> Self {
        let path = on_disk(GRIPS_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, motion, poses)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// Reads the file and holds it against the takes and the finger
    /// poses it speaks of.
    pub fn parse(text: &str, motion: &RifleMotion, poses: &HandPoses) -> Result<Self, String> {
        let mut file: GripsFile = ron::from_str(text).map_err(|error| error.to_string())?;
        if file.rifle != motion.rifle || file.rate != motion.rate {
            return Err(format!(
                "made for {} at {} frames a second, the takes for {} at {}",
                file.rifle, file.rate, motion.rifle, motion.rate
            ));
        }
        let names: Vec<&str> = file.clips.iter().map(|take| take.name.as_str()).collect();
        let wanted: Vec<&str> = motion.takes.iter().map(|take| take.name.as_str()).collect();
        if names != wanted {
            return Err(format!("its takes are {names:?}, not {wanted:?}"));
        }
        let joint = |name: &str| Bone::all().into_iter().any(|bone| bone.name() == name);
        if let Some(socket) = file.sockets.iter().find(|socket| !joint(&socket.parent)) {
            return Err(format!("{}: no joint {}", socket.name, socket.parent));
        }
        for fit in &file.fits {
            let hand = Side::BOTH
                .into_iter()
                .find(|side| Bone::Hand(*side).name() == fit.hand)
                .ok_or_else(|| format!("{}: {} is not a wrist", fit.pose, fit.hand))?;
            let pose = poses
                .find(&fit.pose)
                .ok_or_else(|| format!("no finger pose {}", fit.pose))?;
            if !pose.sets(hand) {
                return Err(format!("{} is not a pose of {}", fit.pose, fit.hand));
            }
        }
        for (grips, take) in file.clips.iter_mut().zip(&motion.takes) {
            let name = &take.name;
            for (side, hand) in [
                (Side::Left, &mut grips.left),
                (Side::Right, &mut grips.right),
            ] {
                if hand.frames.len() != take.frames {
                    return Err(format!(
                        "{name}: {} frames of a hand for {} of the take",
                        hand.frames.len(),
                        take.frames
                    ));
                }
                for (_, turn) in hand.frames.iter_mut() {
                    *turn = turn.normalize();
                }
                for weights in &hand.poses {
                    let Some(pose) = poses.find(&weights.name) else {
                        return Err(format!("{name}: no finger pose {}", weights.name));
                    };
                    if !pose.sets(side) {
                        return Err(format!("{name}: {} is of the other hand", weights.name));
                    }
                    if weights.weights.len() != take.frames
                        || weights.weights.iter().any(|w| !(0.0..=1.0).contains(w))
                    {
                        return Err(format!("{name}: the weights of {}", weights.name));
                    }
                }
                // On every frame the poses make up one whole hand, where
                // the hand has any.
                for frame in 0..take.frames {
                    if hand.poses.is_empty() {
                        break;
                    }
                    let whole: f32 = hand.poses.iter().map(|pose| pose.weights[frame]).sum();
                    if (whole - 1.0).abs() > 1e-2 {
                        return Err(format!(
                            "{name}: frame {frame}: the finger poses add up to {whole}"
                        ));
                    }
                }
                let inside = |time: f32| (0.0..=take.duration + 1e-3).contains(&time);
                if let Some(window) = hand
                    .contacts
                    .iter()
                    .find(|window| !inside(window.start) || !inside(window.end))
                {
                    return Err(format!(
                        "{name}: the contact with {} is outside the take",
                        window.target
                    ));
                }
            }
        }
        Ok(Self {
            rifle: file.rifle,
            build: file.build,
            gripped: file.gripped,
            reach: file.reach,
            rate: file.rate,
            sockets: file.sockets,
            fits: file.fits,
            takes: file.clips,
        })
    }

    /// Where a wrist is in the rifle's space at a moment of a take.
    pub fn wrist(&self, motion: &RifleMotion, take: TakeId, side: Side, seconds: f32) -> Transform {
        let info = motion.get(take);
        let frames = &self.takes[take.0].hand(side).frames;
        let (at, next, share) = frames_at(info.frames, self.rate, info.duration, seconds);
        Transform {
            translation: frames[at].0.lerp(frames[next].0, share),
            rotation: frames[at].1.slerp(frames[next].1, share),
            scale: Vec3::ONE,
        }
    }

    /// The hold a hold is on a rifle with no foregrip, and the other way
    /// round; a take that is not such a hold has none.
    pub fn bare_of(motion: &RifleMotion, take: TakeId) -> Option<TakeId> {
        let name = &motion.get(take).name;
        match name.strip_suffix(BARE) {
            Some(with) => motion.find(with),
            None => motion.find(&format!("{name}{BARE}")),
        }
    }

    /// Whether the left hand, at a moment of a take, is on the part it
    /// holds the rifle by (the foregrip or the handguard, as the low
    /// ready has it) or on its way to or from it, and not on something
    /// else: the contact that is open then, or the nearest in time.
    pub fn on_support(&self, motion: &RifleMotion, take: TakeId, seconds: f32) -> bool {
        let held_by = |hold: &str| {
            let hold = motion.find(hold)?;
            Some(self.takes[hold.0].left.contacts.first()?.target.as_str())
        };
        let support = [held_by("Ready"), held_by("Ready_Bare")];
        let away = |window: &Window| {
            if (window.start..=window.end).contains(&seconds) {
                0.0
            } else {
                (window.start - seconds)
                    .abs()
                    .min((window.end - seconds).abs())
            }
        };
        self.takes[take.0]
            .left
            .contacts
            .iter()
            .min_by(|a, b| away(a).total_cmp(&away(b)))
            .is_none_or(|window| support.contains(&Some(window.target.as_str())))
    }

    /// How much of each finger pose a hand is in at a moment of a take.
    pub fn poses(
        &self,
        motion: &RifleMotion,
        take: TakeId,
        side: Side,
        seconds: f32,
    ) -> Vec<(&str, f32)> {
        let info = motion.get(take);
        let (at, next, share) = frames_at(info.frames, self.rate, info.duration, seconds);
        self.takes[take.0]
            .hand(side)
            .poses
            .iter()
            .map(|pose| {
                let weight = pose.weights[at] + (pose.weights[next] - pose.weights[at]) * share;
                (pose.name.as_str(), weight)
            })
            .filter(|(_, weight)| *weight > 0.0)
            .collect()
    }
}

#[cfg(test)]
impl Grips {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../../../assets/data/grips/brn180.ron"),
            &RifleMotion::from_repository(),
            &HandPoses::from_repository(),
        )
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file carries what the hand solver of handoff 12 needs: wrist
    /// frames in the rifle's space over time, contact windows for each
    /// hand, and the finger poses of the holds.
    #[test]
    fn data_file_has_what_the_hand_solver_needs() {
        let motion = RifleMotion::from_repository();
        let grips = Grips::from_repository();
        assert_eq!(grips.takes.len(), 37);
        let take = |name: &str| motion.find(name).unwrap();

        // In the low ready the right hand is on the pistol grip, behind
        // and under the rifle's origin, and the left on the foregrip
        // ahead of it and under the handguard (the muzzle is along -Z);
        // with no foregrip it is on the handguard, higher.
        let ready = take("Ready");
        let bare = take("Ready_Bare");
        assert_eq!(Grips::bare_of(&motion, ready), Some(bare));
        assert_eq!(Grips::bare_of(&motion, bare), Some(ready));
        assert_eq!(Grips::bare_of(&motion, take("MagOut")), None);
        let right = grips.wrist(&motion, ready, Side::Right, 0.0).translation;
        let left = grips.wrist(&motion, ready, Side::Left, 0.0).translation;
        let on_guard = grips.wrist(&motion, bare, Side::Left, 0.0).translation;
        assert!(right.z > 0.0 && right.y < 0.02, "{right}");
        assert!(left.z < -0.05 && on_guard.z < -0.05, "{left} {on_guard}");
        assert!(on_guard.y > left.y + 0.01, "{left} {on_guard}");
        assert!(
            (0.15..0.5).contains(&left.distance(right)),
            "{left} {right}"
        );
        assert_eq!(
            grips.poses(&motion, ready, Side::Left, 2.0),
            [("HP_Foregrip", 1.0)]
        );
        assert_eq!(
            grips.poses(&motion, bare, Side::Left, 2.0),
            [("HP_Handguard", 1.0)]
        );
        for hand in [&grips.takes[ready.0].left, &grips.takes[ready.0].right] {
            assert_eq!(hand.contacts.len(), 1);
            assert_eq!((hand.contacts[0].start, hand.contacts[0].end), (0.0, 4.0));
        }
        assert_eq!(grips.build.as_deref(), Some("BRN-180 default"));
        assert_eq!(grips.gripped.as_deref(), Some("BRN-180 full"));

        // Taking the magazine out, the left hand leaves the foregrip for
        // the magazine, and is on it from before the release to the
        // pouch. Its fingers are the take's own.
        let mag_out = take("MagOut");
        let left = &grips.takes[mag_out.0].left;
        assert_eq!(left.contacts.len(), 2);
        assert_eq!(left.contacts[0].end, 0.1);
        assert_eq!(left.contacts[1].target, "PMAG");
        assert_eq!(left.contacts[1].socket.as_deref(), Some("Socket_MagPouch"));
        let release = motion.get(mag_out).events[0].time;
        assert!(left.contacts[1].start < release && left.contacts[1].end > 1.3);
        assert!(grips.poses(&motion, mag_out, Side::Left, 0.8).is_empty());
        let travelled = grips
            .wrist(&motion, mag_out, Side::Left, 1.0)
            .translation
            .distance(grips.wrist(&motion, mag_out, Side::Left, 0.0).translation);
        assert!(travelled > 0.2, "{travelled}");

        // The right hand does not let go of the grip in any take but
        // those that bring the rifle from a slot or put it there, and
        // those in which the thumb goes to the selector.
        let away = ["Raise", "Lower", "FromBack", "ToBack"];
        for (id, take) in motion.takes.iter().enumerate() {
            if away.contains(&take.name.as_str()) || take.name.starts_with("SafeOff") {
                continue;
            }
            let start = grips
                .wrist(&motion, TakeId(id), Side::Right, 0.0)
                .translation;
            for step in 0..=20 {
                let at = take.duration * step as f32 / 20.0;
                let now = grips
                    .wrist(&motion, TakeId(id), Side::Right, at)
                    .translation;
                assert!(now.distance(start) < 0.03, "{}: {now}", take.name);
            }
        }

        // The pouch is on the pelvis; every fitted pose is a grip.
        assert_eq!(grips.sockets.len(), 1);
        assert_eq!(grips.sockets[0].parent, "pelvis");
        assert_eq!(grips.fits.len(), 9);
    }

    fn broken(change: impl Fn(&str) -> String) -> String {
        let text = include_str!("../../../../assets/data/grips/brn180.ron");
        Grips::parse(
            &change(text),
            &RifleMotion::from_repository(),
            &HandPoses::from_repository(),
        )
        .unwrap_err()
    }

    #[test]
    fn a_malformed_file_says_why() {
        let error = broken(|_| "(rifle: \"X\"".to_owned());
        assert!(!error.is_empty());
        let error = broken(|text| text.replacen("WPN_AR_BRN180", "WPN_AK", 1));
        assert!(error.contains("made for WPN_AK"), "{error}");
        let error = broken(|text| text.replacen("name: \"Sight\"", "name: \"Aim\"", 1));
        assert!(error.contains("its takes are"), "{error}");
        let error = broken(|text| text.replacen("name: \"HP_Handguard\"", "name: \"HP_Wave\"", 1));
        assert!(error.contains("no finger pose HP_Wave"), "{error}");
        // A pose of the right hand given to the left.
        let error =
            broken(|text| text.replacen("name: \"HP_Handguard\"", "name: \"HP_GripIndexed\"", 1));
        assert!(error.contains("of the other hand"), "{error}");
        let error = broken(|text| text.replacen("parent: \"pelvis\"", "parent: \"tail\"", 1));
        assert!(error.contains("no joint tail"), "{error}");
        let error = broken(|text| {
            text.replacen(
                "frames: [(",
                "frames: [((0.0, 0.0, 0.0), (0.0, 0.0, 0.0, 1.0)), (",
                1,
            )
        });
        assert!(error.contains("frames of a hand"), "{error}");
    }
}
