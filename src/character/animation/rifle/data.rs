/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The rifle takes: `assets/data/player_motion.ron`, written by
//! `tools/player_motion/import_pilot.py` beside the clip files it
//! describes (handoff 11c).

use bevy::prelude::*;
use serde::Deserialize;

use crate::core::tiered_textures::on_disk;

/// The data file, relative to the asset root.
const MOTION_FILE: &str = "data/player_motion.ron";

/// How much of the body a take is played on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Layer {
    /// The spine, arms and head, over whatever the legs are doing.
    Upper,
    /// The whole body.
    Full,
}

/// Something that happens at a moment of a take.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TakeEvent {
    /// Seconds into the take.
    pub time: f32,
    pub name: String,
    /// Where the thing it is about is kept (`grips/brn180.ron`).
    pub socket: Option<String>,
}

/// A stretch of a take in which a hand, foot or elbow is on something.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub target: String,
    /// Seconds into the take.
    pub start: f32,
    pub end: f32,
    pub socket: Option<String>,
}

/// What each part of the body is on over a take.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contacts {
    pub left_foot: Vec<Window>,
    pub right_foot: Vec<Window>,
    pub left_hand: Vec<Window>,
    pub right_hand: Vec<Window>,
    pub left_elbow: Vec<Window>,
    pub right_elbow: Vec<Window>,
}

impl Contacts {
    fn all(&self) -> impl Iterator<Item = &Window> {
        [
            &self.left_foot,
            &self.right_foot,
            &self.left_hand,
            &self.right_hand,
            &self.left_elbow,
            &self.right_elbow,
        ]
        .into_iter()
        .flatten()
    }
}

/// The view down the sights, frame by frame.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// Where the eye is in the head joint's space: on the sight line.
    pub eye: Vec<Vec3>,
    /// How the view is turned from the way the character looks, in a
    /// camera's own space.
    pub sway: Vec<Quat>,
}

/// How a part of the rifle is set in every take.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartState {
    pub item: String,
    pub state: String,
    pub value: String,
}

/// One take.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Take {
    pub name: String,
    pub frames: usize,
    /// Seconds.
    pub duration: f32,
    pub looping: bool,
    pub layer: Layer,
    /// The hold a handling take starts and ends in.
    pub over: Option<String>,
    pub events: Vec<TakeEvent>,
    pub contacts: Contacts,
    /// The turn of the highest spine joint in the character's own space,
    /// frame by frame.
    pub chest: Vec<Quat>,
    pub view: Option<View>,
}

impl Take {
    /// A hold: a take that is stayed in, not played through.
    pub fn is_hold(&self) -> bool {
        self.over.is_none()
    }

    /// The time within the take that `seconds` of playing it comes to.
    pub fn wrapped(&self, seconds: f32) -> f32 {
        if self.looping {
            seconds.rem_euclid(self.duration)
        } else {
            seconds.clamp(0.0, self.duration)
        }
    }
}

/// A take of the set: its place in [`RifleMotion::takes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TakeId(pub usize);

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MotionFile {
    file: String,
    parts: String,
    rifle: String,
    rate: f32,
    optic: Vec3,
    states: Vec<PartState>,
    clips: Vec<Take>,
}

/// Every rifle take and what is known of it.
#[derive(Resource, Clone, Debug)]
pub struct RifleMotion {
    /// The takes on the character's skeleton, as an asset path.
    pub file: String,
    /// What the rifle's own parts do in each take, as an asset path.
    pub parts: String,
    /// The base item of the rifle the takes were made with.
    pub rifle: String,
    /// Frames a second.
    pub rate: f32,
    /// A point of the sight line, in the rifle's space; the line runs
    /// along the rifle's -Z.
    pub optic: Vec3,
    pub states: Vec<PartState>,
    /// By [`TakeId`].
    pub takes: Vec<Take>,
}

/// The two frames either side of a moment and how far it is from the
/// first to the second, 0 to 1. Frames are `rate` a second, but for the
/// last, which is at `duration`.
pub fn frames_at(frames: usize, rate: f32, duration: f32, seconds: f32) -> (usize, usize, f32) {
    let last = frames.saturating_sub(1);
    let seconds = seconds.clamp(0.0, duration);
    let at = ((seconds * rate).floor() as usize).min(last);
    let next = (at + 1).min(last);
    let (from, to) = (
        (at as f32 / rate).min(duration),
        (next as f32 / rate).min(duration),
    );
    let share = if to > from {
        ((seconds - from) / (to - from)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (at, next, share)
}

impl RifleMotion {
    /// Reads the data file. It is part of the game: a missing or broken
    /// file stops the start with the reason.
    pub fn load() -> Self {
        let path = on_disk(MOTION_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let file: MotionFile = ron::from_str(text).map_err(|error| error.to_string())?;
        if file.rate.is_nan() || file.rate <= 0.0 {
            return Err("rate must be above zero".to_owned());
        }
        let mut takes = file.clips;
        for (place, take) in takes.iter().enumerate() {
            let name = &take.name;
            if takes[..place].iter().any(|other| other.name == *name) {
                return Err(format!("{name} is there twice"));
            }
            if take.duration.is_nan() || take.duration <= 0.0 || take.frames < 2 {
                return Err(format!("{name}: no length"));
            }
            let wanted = (take.duration * file.rate - 1e-3).ceil() as usize + 1;
            if take.frames != wanted {
                return Err(format!(
                    "{name}: {} frames, not the {wanted} of {} s",
                    take.frames, take.duration
                ));
            }
            if take.chest.len() != take.frames {
                return Err(format!("{name}: chest is not keyed on every frame"));
            }
            if let Some(view) = &take.view
                && (view.eye.len() != take.frames || view.sway.len() != take.frames)
            {
                return Err(format!("{name}: view is not keyed on every frame"));
            }
            let inside = |time: f32| (0.0..=take.duration + 1e-3).contains(&time);
            if let Some(event) = take.events.iter().find(|event| !inside(event.time)) {
                return Err(format!("{name}: event {} is outside the take", event.name));
            }
            if !take.events.is_sorted_by(|a, b| a.time <= b.time) {
                return Err(format!("{name}: its events are out of order"));
            }
            if let Some(window) = take.contacts.all().find(|window| {
                !inside(window.start) || !inside(window.end) || window.start > window.end
            }) {
                return Err(format!(
                    "{name}: the contact with {} is outside the take",
                    window.target
                ));
            }
            match &take.over {
                None if !take.looping => return Err(format!("{name}: a hold must loop")),
                Some(_) if take.looping => {
                    return Err(format!("{name}: a handling take cannot loop"));
                }
                Some(hold) => {
                    let found = takes.iter().find(|other| other.name == *hold);
                    let Some(hold) = found.filter(|hold| hold.is_hold()) else {
                        return Err(format!("{name}: no hold {hold} to be played over"));
                    };
                    if hold.layer != take.layer {
                        return Err(format!("{name}: not on the layer of {}", hold.name));
                    }
                }
                None => {}
            }
        }
        for take in &mut takes {
            for turn in take.chest.iter_mut() {
                *turn = turn.normalize();
            }
            for turn in take.view.iter_mut().flat_map(|view| view.sway.iter_mut()) {
                *turn = turn.normalize();
            }
        }
        Ok(Self {
            file: file.file,
            parts: file.parts,
            rifle: file.rifle,
            rate: file.rate,
            optic: file.optic,
            states: file.states,
            takes,
        })
    }

    pub fn get(&self, take: TakeId) -> &Take {
        &self.takes[take.0]
    }

    pub fn find(&self, name: &str) -> Option<TakeId> {
        self.takes
            .iter()
            .position(|take| take.name == name)
            .map(TakeId)
    }

    /// The hold a take is played over; a hold's own is itself.
    pub fn hold_of(&self, take: TakeId) -> TakeId {
        self.get(take)
            .over
            .as_deref()
            .and_then(|hold| self.find(hold))
            .unwrap_or(take)
    }

    /// The frames either side of a moment of a take.
    pub fn frames_at(&self, take: TakeId, seconds: f32) -> (usize, usize, f32) {
        let take = self.get(take);
        frames_at(take.frames, self.rate, take.duration, seconds)
    }

    /// The turn of the chest at a moment of a take.
    pub fn chest(&self, take: TakeId, seconds: f32) -> Quat {
        let (at, next, share) = self.frames_at(take, seconds);
        let chest = &self.get(take).chest;
        chest[at].slerp(chest[next], share)
    }

    /// The eye and the sway of the view at a moment of a sighted take.
    pub fn view(&self, take: TakeId, seconds: f32) -> Option<(Vec3, Quat)> {
        let (at, next, share) = self.frames_at(take, seconds);
        let view = self.get(take).view.as_ref()?;
        Some((
            view.eye[at].lerp(view.eye[next], share),
            view.sway[at].slerp(view.sway[next], share),
        ))
    }
}

#[cfg(test)]
impl RifleMotion {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(include_str!("../../../../assets/data/player_motion.ron")).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pilot's takes, in its order.
    const TAKES: [&str; 9] = [
        "Ready",
        "Sight",
        "SightShot",
        "CrouchSight",
        "ProneSight",
        "MagOut",
        "MagIn",
        "Cycle",
        "SafeOff",
    ];

    #[test]
    fn data_file_has_the_nine_takes() {
        let motion = RifleMotion::from_repository();
        let names: Vec<&str> = motion.takes.iter().map(|take| take.name.as_str()).collect();
        assert_eq!(names, TAKES);
        let take = |name: &str| motion.get(motion.find(name).unwrap());
        for hold in ["Ready", "Sight", "CrouchSight", "ProneSight"] {
            assert!(take(hold).is_hold() && take(hold).looping, "{hold}");
            assert_eq!(take(hold).frames, 121, "{hold}");
        }
        // Only the prone hold is on the whole body.
        for name in TAKES {
            let full = take(name).layer == Layer::Full;
            assert_eq!(full, name == "ProneSight", "{name}");
        }
        // The handling takes start and end in the low ready; the shot in
        // the sights.
        for name in ["MagOut", "MagIn", "Cycle", "SafeOff"] {
            assert_eq!(take(name).over.as_deref(), Some("Ready"), "{name}");
        }
        assert_eq!(take("SightShot").over.as_deref(), Some("Sight"));
        // Every sighted take has a view, and no other.
        for name in TAKES {
            assert_eq!(take(name).view.is_some(), name.contains("Sight"), "{name}");
        }
        assert_eq!(motion.rifle, "WPN_AR_BRN180");
        assert_eq!(motion.states.len(), 2);
    }

    /// The events are the pilot's (`grips.json`), to the ten-thousandth
    /// of a second it states them to.
    #[test]
    fn events_are_the_pilots() {
        let motion = RifleMotion::from_repository();
        let events = |name: &str| -> Vec<(String, f32)> {
            motion
                .get(motion.find(name).unwrap())
                .events
                .iter()
                .map(|event| (event.name.clone(), event.time))
                .collect()
        };
        let wanted: [(&str, &[(&str, f32)]); 9] = [
            ("Ready", &[]),
            ("Sight", &[]),
            (
                "SightShot",
                &[("fire", 0.0396), ("eject", 0.0825), ("reset", 0.2508)],
            ),
            ("CrouchSight", &[]),
            ("ProneSight", &[]),
            (
                "MagOut",
                &[("release", 0.4123), ("detach", 0.5187), ("retain", 1.0773)],
            ),
            (
                "MagIn",
                &[("receive", 0.2055), ("seat", 0.7672), ("grip", 1.2741)],
            ),
            (
                "Cycle",
                &[
                    ("handle", 0.3335),
                    ("rear", 0.5635),
                    ("bolt_forward", 0.69),
                    ("grip", 1.081),
                ],
            ),
            ("SafeOff", &[("fire_mode", 0.2208)]),
        ];
        for (name, wanted) in wanted {
            let found = events(name);
            assert_eq!(found.len(), wanted.len(), "{name}");
            for ((event, time), (wanted_event, wanted_time)) in found.iter().zip(wanted) {
                assert_eq!(event, wanted_event, "{name}");
                assert!((time - wanted_time).abs() < 5e-5, "{name} {event}: {time}");
            }
        }
        // The magazine goes to and comes from the pouch.
        let take = motion.get(motion.find("MagOut").unwrap());
        assert_eq!(take.events[2].socket.as_deref(), Some("Socket_MagPouch"));
        assert_eq!(take.duration, 1.33);
        assert_eq!(take.frames, 41);
    }

    /// The last frame of a take is at its length, however short of a
    /// whole frame that is.
    #[test]
    fn the_last_frame_is_at_the_end() {
        // 1.37 s at 30 a second: frames 0 to 41 on the beat, 42 at 1.37.
        assert_eq!(frames_at(43, 30.0, 1.37, 0.0), (0, 1, 0.0));
        let (at, next, share) = frames_at(43, 30.0, 1.37, 0.05);
        assert_eq!((at, next), (1, 2));
        assert!((share - 0.5).abs() < 1e-4);
        let (at, next, share) = frames_at(43, 30.0, 1.37, 1.3684);
        assert_eq!((at, next), (41, 42));
        assert!((share - 0.52).abs() < 0.05, "{share}");
        // The end, and anything after it, is the last frame whole.
        assert_eq!(frames_at(43, 30.0, 1.37, 1.37), (41, 42, 1.0));
        assert_eq!(frames_at(43, 30.0, 1.37, 9.0), (41, 42, 1.0));
        assert_eq!(frames_at(43, 30.0, 1.37, -1.0), (0, 1, 0.0));
    }

    /// A sighted hold looks the way the body faces, give or take its
    /// sway: the importer turned it so.
    #[test]
    fn a_sighted_hold_looks_ahead() {
        let motion = RifleMotion::from_repository();
        for name in ["Sight", "CrouchSight", "SightShot"] {
            let view = motion
                .get(motion.find(name).unwrap())
                .view
                .as_ref()
                .unwrap();
            for sway in &view.sway {
                let degrees = sway.angle_between(Quat::IDENTITY).to_degrees();
                assert!(degrees < 1.0, "{name} sways {degrees:.2} degrees");
            }
            // The eye is the right one, a little ahead of the head joint.
            assert!(view.eye.iter().all(|eye| eye.length() < 0.25), "{name}");
        }
    }

    fn broken(change: impl Fn(&str) -> String) -> String {
        let text = include_str!("../../../../assets/data/player_motion.ron");
        RifleMotion::parse(&change(text)).unwrap_err()
    }

    #[test]
    fn a_malformed_file_says_why() {
        assert!(RifleMotion::parse("(").is_err());
        assert!(RifleMotion::parse("()").is_err());
        // A field the engine does not know.
        let error = broken(|text| text.replacen("rate:", "speed: 1.0, rate:", 1));
        assert!(error.contains("speed"), "{error}");
        // A take that is not as long as its frames.
        let error = broken(|text| text.replacen("frames: 121,", "frames: 120,", 1));
        assert!(error.contains("Ready: 120 frames"), "{error}");
        // An event after the end.
        let error = broken(|text| text.replacen("time: 0.0396", "time: 3.0", 1));
        assert!(error.contains("SightShot: event fire"), "{error}");
        // A handling take over a hold that is not there.
        let error = broken(|text| text.replacen("over: Some(\"Sight\")", "over: Some(\"Hip\")", 1));
        assert!(error.contains("no hold Hip"), "{error}");
        // The same take twice.
        let error = broken(|text| text.replacen("name: \"Sight\"", "name: \"Ready\"", 1));
        assert!(error.contains("Ready is there twice"), "{error}");
        // A layer that is not one.
        let error = broken(|text| text.replacen("layer: Upper", "layer: Arms", 1));
        assert!(error.contains("Arms"), "{error}");
        let error = broken(|text| text.replacen("rate: 30.0", "rate: 0.0", 1));
        assert!(error.contains("rate"), "{error}");
    }
}
