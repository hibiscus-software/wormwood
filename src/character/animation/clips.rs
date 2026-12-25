/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The clip set: `assets/animations/character/locomotion.ron`, written by
//! `tools/retarget_animation` beside the clip file it describes. The clips
//! are in place and were made for one reference body; a body with other
//! legs scales travel by its own leg length.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::Deserialize;

use crate::core::tiered_textures::on_disk;

/// The data file, relative to the asset root.
const CLIPS_FILE: &str = "animations/character/locomotion.ron";

/// The eight directions a stride comes in, counter-clockwise seen from
/// above, 45 degrees apart, forward first.
pub const DIRECTIONS: [&str; 8] = ["f", "fl", "l", "bl", "b", "br", "r", "fr"];
/// The four directions of a crawl, 90 degrees apart, forward first.
pub const CRAWL_DIRECTIONS: [&str; 4] = ["f", "l", "b", "r"];

#[derive(Clone, Debug, Deserialize)]
struct ClipsFile {
    file: String,
    reference: Reference,
    eyes: PoseEyes,
    clips: BTreeMap<String, ClipInfo>,
}

/// The body the clips were made for.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Reference {
    /// Hip to knee to ankle, metres.
    pub leg_length: f32,
    /// Where its pelvis rests, in the character's space.
    pub pelvis: Vec3,
    /// The point between its eyes at rest.
    pub eye: Vec3,
}

/// Where the point between the eyes is, on average, in the still poses of
/// the reference body (the character's space: +Y up, facing +Z).
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct PoseEyes {
    pub idle: Vec3,
    pub crouch_idle: Vec3,
    pub prone_idle: Vec3,
}

/// What is known about one clip.
#[derive(Clone, Debug, Deserialize)]
pub struct ClipInfo {
    /// Seconds.
    pub duration: f32,
    pub looping: bool,
    /// Metres over the clip on the reference body: x left, y forward.
    pub travel: Vec2,
    /// Radians over the clip, counter-clockwise from above.
    pub turn: f32,
    pub footfalls: Footfalls,
    /// When the hands and knees come down in a crawl.
    pub crawl: CrawlContacts,
}

/// When each foot comes down, as shares of the clip's length. Empty for a
/// clip that takes no steps.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Footfalls {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

/// When each hand and knee comes down in a crawl, as shares of the clip's
/// length. Empty for every clip that is not a crawl.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct CrawlContacts {
    pub left_hand: Vec<f32>,
    pub right_hand: Vec<f32>,
    pub left_knee: Vec<f32>,
    pub right_knee: Vec<f32>,
}

impl ClipInfo {
    /// The speed at which the clip's feet do not slide, m/s on the
    /// reference body.
    pub fn speed(&self) -> f32 {
        self.travel.length() / self.duration
    }
}

/// A clip of the set: its place in [`ClipSet::clips`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClipId(pub usize);

/// Every clip of the set by what it is for.
#[derive(Resource, Clone, Debug)]
pub struct ClipSet {
    /// The clip file, as an asset path.
    pub file: String,
    pub reference: Reference,
    pub eyes: PoseEyes,
    /// By [`ClipId`], with the name the file gives each.
    pub clips: Vec<(String, ClipInfo)>,
    pub idle: ClipId,
    pub walk: [ClipId; 8],
    pub jog: [ClipId; 8],
    pub sprint: ClipId,
    pub turn_left: ClipId,
    pub turn_right: ClipId,
    pub crouch_idle: ClipId,
    pub crouch_walk: [ClipId; 8],
    pub prone_idle: ClipId,
    pub crawl: [ClipId; 4],
    pub stand_to_prone: ClipId,
    pub prone_to_stand: ClipId,
    pub crouch_to_prone: ClipId,
    pub prone_to_crouch: ClipId,
    pub jump_start: ClipId,
    pub air: ClipId,
    /// The knee bend of a heavy landing, an additive clip: laid over the
    /// pose at a weight, not blended into it.
    pub land_bend: ClipId,
    /// Sitting, hands in the lap: the placeholder for every seat of a
    /// vehicle until the seated clips of handoff V12.
    pub sit_idle: ClipId,
}

impl ClipSet {
    /// Reads the data file. It is part of the game: a missing or broken
    /// file stops the start with the reason.
    pub fn load() -> Self {
        let path = on_disk(CLIPS_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let file: ClipsFile = ron::from_str(text).map_err(|error| error.to_string())?;
        let clips: Vec<(String, ClipInfo)> = file.clips.into_iter().collect();
        let find = |name: &str| {
            clips
                .iter()
                .position(|(clip, _)| clip == name)
                .map(ClipId)
                .ok_or_else(|| format!("no clip {name}"))
        };
        let eight = |stem: &str| -> Result<[ClipId; 8], String> {
            let mut ids = [ClipId(0); 8];
            for (id, direction) in ids.iter_mut().zip(DIRECTIONS) {
                *id = find(&format!("{stem}_{direction}"))?;
            }
            Ok(ids)
        };
        let mut crawl = [ClipId(0); 4];
        for (id, direction) in crawl.iter_mut().zip(CRAWL_DIRECTIONS) {
            *id = find(&format!("crawl_{direction}"))?;
        }
        Ok(Self {
            file: file.file,
            reference: file.reference,
            eyes: file.eyes,
            idle: find("idle")?,
            walk: eight("walk")?,
            jog: eight("jog")?,
            sprint: find("sprint")?,
            turn_left: find("turn_l")?,
            turn_right: find("turn_r")?,
            crouch_idle: find("crouch_idle")?,
            crouch_walk: eight("crouch_walk")?,
            prone_idle: find("prone_idle")?,
            crawl,
            stand_to_prone: find("stand_to_prone")?,
            prone_to_stand: find("prone_to_stand")?,
            crouch_to_prone: find("crouch_to_prone")?,
            prone_to_crouch: find("prone_to_crouch")?,
            jump_start: find("jump_start")?,
            air: find("air")?,
            land_bend: find("land_bend")?,
            sit_idle: find("sit_idle")?,
            clips,
        })
    }

    pub fn info(&self, clip: ClipId) -> &ClipInfo {
        &self.clips[clip.0].1
    }

    pub fn name(&self, clip: ClipId) -> &str {
        &self.clips[clip.0].0
    }

    /// Where the eyes of a body are in the still poses of the set, in
    /// the body's own space (+Y up, facing +Z, feet at the origin):
    /// `crouch` of the way from standing to the full crouch and `lying`
    /// of the way down to prone, for a body whose eyes rest `eye_height`
    /// metres up.
    pub fn still_eye(&self, eye_height: f32, crouch: f32, lying: f32) -> Vec3 {
        // The clips' body is not this one: its eyes are scaled to this
        // one's.
        let scale = eye_height / self.reference.eye.y;
        let upright = self
            .eyes
            .idle
            .lerp(self.eyes.crouch_idle, crouch.clamp(0.0, 1.0));
        upright.lerp(self.eyes.prone_idle, lying.clamp(0.0, 1.0)) * scale
    }
}

#[cfg(test)]
impl ClipSet {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(include_str!(
            "../../../assets/animations/character/locomotion.ron"
        ))
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every clip the code asks for is in the file and every stride
    /// travels the way its name says.
    #[test]
    fn data_file_has_the_set() {
        let set = ClipSet::from_repository();
        assert_eq!(set.clips.len(), 42);
        for (_, info) in &set.clips {
            assert!(info.duration > 0.0);
        }
        for strides in [&set.walk, &set.jog, &set.crouch_walk] {
            for (n, &clip) in strides.iter().enumerate() {
                let info = set.info(clip);
                assert!(info.looping, "{}", set.name(clip));
                let angle = info.travel.x.atan2(info.travel.y).to_degrees();
                let wanted = n as f32 * 45.0;
                let off = (angle - wanted + 540.0).rem_euclid(360.0) - 180.0;
                assert!(
                    off.abs() < 30.0,
                    "{} travels {angle:.0} deg, not {wanted:.0}",
                    set.name(clip)
                );
                assert!(info.speed() > 0.3, "{}", set.name(clip));
            }
        }
        // Every stride is marked where each foot comes down: the left at
        // the start (the strides are cut there), the right about half way.
        let strides = set.walk.iter().chain(&set.jog).chain(&set.crouch_walk);
        for &clip in strides.chain([&set.sprint]) {
            let marks = &set.info(clip).footfalls;
            assert_eq!(marks.left, [0.0], "{}", set.name(clip));
            assert_eq!(marks.right.len(), 1, "{}", set.name(clip));
            assert!(
                (0.3..0.7).contains(&marks.right[0]),
                "{}: right foot at {}",
                set.name(clip),
                marks.right[0]
            );
        }
        assert!(set.info(set.idle).footfalls.left.is_empty());
        // A crawl drags the body: no feet to mark, but each hand comes
        // down once a cycle and each knee once or twice.
        for &clip in &set.crawl {
            let info = set.info(clip);
            assert!(info.footfalls.left.is_empty(), "{}", set.name(clip));
            let crawl = &info.crawl;
            assert_eq!(crawl.left_hand.len(), 1, "{}", set.name(clip));
            assert_eq!(crawl.right_hand.len(), 1, "{}", set.name(clip));
            for knee in [&crawl.left_knee, &crawl.right_knee] {
                assert!((1..=2).contains(&knee.len()), "{}", set.name(clip));
            }
            // The hands take turns.
            let apart = (crawl.left_hand[0] - crawl.right_hand[0]).abs();
            assert!((0.25..0.75).contains(&apart), "{}", set.name(clip));
        }
        assert!(set.info(set.idle).crawl.left_hand.is_empty());
        assert!(set.info(set.turn_left).turn > 1.0);
        assert!(set.info(set.turn_right).turn < -1.0);
        assert!(set.eyes.crouch_idle.y < set.eyes.idle.y);
        assert!(set.eyes.prone_idle.y < set.eyes.crouch_idle.y);
    }
}
