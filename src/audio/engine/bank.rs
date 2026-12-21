/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where each sound's files live and how loud it plays.
//!
//! Sounds are named by their ID in `assets/audio/manifest.ron`. A loop is
//! one file, `audio/<category>/<ID>.wav`; a one-shot is a folder of takes,
//! `audio/<category>/<ID>/<ID>_NN.wav`. The files are built locally by the
//! audio tools and are not in the repository (`assets/audio/CREDITS.md`),
//! so a missing sound is reported once at startup and then stays silent.
//!
//! Every sound is normalised when it is prepared (loops to the same
//! loudness, one-shots to the same peak); the playback gain per ID in
//! `assets/data/audio_levels.ron` sets how loud each plays in the mix.

use std::{collections::HashMap, path::PathBuf};

use bevy::{asset::io::file::FileAssetReader, prelude::*};
use bevy_seedling::prelude::*;
use serde::Deserialize;

/// A sound by ID and its folder under `assets/audio/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sound {
    pub id: &'static str,
    pub category: &'static str,
}

impl Sound {
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "wind and ambience audio name their sounds")
    )]
    pub const fn new(category: &'static str, id: &'static str) -> Self {
        Self { id, category }
    }

    /// Asset path of a loop.
    pub fn loop_path(self) -> String {
        format!("audio/{}/{}.wav", self.category, self.id)
    }

    /// Asset folder of a one-shot's takes.
    fn takes_folder(self) -> String {
        format!("audio/{}/{}", self.category, self.id)
    }
}

/// Playback gains by sound ID (`assets/data/audio_levels.ron`).
#[derive(Deserialize, Debug, Clone)]
struct Levels {
    gains_db: HashMap<String, f32>,
}

/// The sounds that are present, their takes and their gains.
#[derive(Resource, Debug, Clone)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "wind and ambience audio read the gains")
)]
pub struct SoundBank {
    root: PathBuf,
    gains_db: HashMap<String, f32>,
}

#[expect(dead_code, reason = "wind and ambience audio play through the bank")]
impl SoundBank {
    pub fn load() -> Self {
        let levels: Levels = ron::from_str(include_str!("../../../assets/data/audio_levels.ron"))
            .expect("assets/data/audio_levels.ron parses");
        Self {
            root: FileAssetReader::get_base_path().join("assets"),
            gains_db: levels.gains_db,
        }
    }

    /// Playback gain of a sound (0 dB if it has none listed).
    pub fn gain(&self, sound: Sound) -> Volume {
        Volume::Decibels(self.gains_db.get(sound.id).copied().unwrap_or(0.0))
    }

    /// The loop's file, if it is present.
    pub fn looped(&self, assets: &AssetServer, sound: Sound) -> Option<Handle<AudioSample>> {
        let path = sound.loop_path();
        self.root.join(&path).is_file().then(|| assets.load(path))
    }

    /// A one-shot's takes, in file-name order (empty if absent).
    pub fn takes(&self, assets: &AssetServer, sound: Sound) -> Vec<Handle<AudioSample>> {
        let folder = sound.takes_folder();
        let Ok(entries) = std::fs::read_dir(self.root.join(&folder)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(sound.id) && name.ends_with(".wav"))
            .collect();
        names.sort();
        names
            .into_iter()
            .map(|name| assets.load(format!("{folder}/{name}")))
            .collect()
    }

    fn present(&self, sound: Sound) -> bool {
        self.root.join(sound.loop_path()).is_file() || self.root.join(sound.takes_folder()).is_dir()
    }
}

/// Sounds the game plays, registered by each feature for the startup
/// report.
#[derive(Resource, Default, Debug)]
pub struct UsedSounds(pub Vec<Sound>);

/// Reports sounds that are not built yet, once.
pub(super) fn report_missing(bank: Res<SoundBank>, used: Res<UsedSounds>) {
    let missing: Vec<&str> = used
        .0
        .iter()
        .filter(|sound| !bank.present(**sound))
        .map(|sound| sound.id)
        .collect();
    if !missing.is_empty() {
        warn!(
            "audio: {} sounds are not built and stay silent ({}); build them with \
             tools/fetch_audio, tools/prep_audio and tools/make_loop",
            missing.len(),
            missing.join(", ")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_parse_and_ladders_rise() {
        let bank = SoundBank::load();
        let gain = |id: &'static str| match bank.gain(Sound::new("", id)) {
            Volume::Decibels(db) => db,
            Volume::Linear(_) => unreachable!(),
        };
        let winds = ["W01", "W02", "W03", "W04", "W05"].map(gain);
        assert!(winds.windows(2).all(|w| w[1] > w[0]), "{winds:?}");
        let rains = ["R01", "R02", "R03", "R04", "R05"].map(gain);
        assert!(rains.windows(2).all(|w| w[1] > w[0]), "{rains:?}");
    }
}
