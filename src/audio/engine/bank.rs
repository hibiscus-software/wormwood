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

use crate::core::loading::required;

/// A sound by ID and its folder under `assets/audio/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sound {
    pub id: &'static str,
    pub category: &'static str,
}

impl Sound {
    pub const fn new(category: &'static str, id: &'static str) -> Self {
        Self { id, category }
    }

    /// A sound whose folder and ID come from data. The names are kept for
    /// the life of the program, once each.
    pub fn named(category: &str, id: &str) -> Self {
        type Names = HashMap<&'static str, HashMap<&'static str, Sound>>;
        static NAMES: std::sync::Mutex<Option<Names>> = std::sync::Mutex::new(None);
        let mut names = NAMES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let names = names.get_or_insert_with(HashMap::new);
        if let Some(sound) = names.get(category).and_then(|ids| ids.get(id)) {
            return *sound;
        }
        let category: &'static str = match names.get_key_value(category) {
            Some((known, _)) => known,
            None => Box::leak(category.to_owned().into_boxed_str()),
        };
        let sound = Sound::new(category, Box::leak(id.to_owned().into_boxed_str()));
        names.entry(category).or_default().insert(sound.id, sound);
        sound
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
pub struct SoundBank {
    root: PathBuf,
    gains_db: HashMap<String, f32>,
}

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
        self.root
            .join(&path)
            .is_file()
            .then(|| required(assets.load(path)))
    }

    /// A one-shot's takes, in file-name order (empty if absent).
    pub fn takes(&self, assets: &AssetServer, sound: Sound) -> Vec<Take> {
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
            .map(|name| {
                let path = format!("{folder}/{name}");
                let bytes = std::fs::read(self.root.join(&path)).ok();
                let moment =
                    |find: fn(&[u8]) -> Option<f32>| bytes.as_deref().and_then(find).unwrap_or(0.0);
                Take {
                    sample: required(assets.load(path)),
                    peak_seconds: moment(loudest_moment),
                    onset_seconds: moment(onset),
                    seconds: moment(seconds),
                }
            })
            .collect()
    }

    pub fn present(&self, sound: Sound) -> bool {
        self.root.join(sound.loop_path()).is_file() || self.root.join(sound.takes_folder()).is_dir()
    }
}

/// One take of a one-shot.
#[derive(Clone, Debug)]
pub struct Take {
    pub sample: Handle<AudioSample>,
    /// When the take is loudest, seconds from its start (for sounds that
    /// must peak at a moment, like a gust swell reaching the listener).
    pub peak_seconds: f32,
    /// When the take's sound begins, seconds from its start (for sounds
    /// that must arrive at a moment, like thunder).
    pub onset_seconds: f32,
    /// How long the take is, seconds (0 if its file cannot be read).
    pub seconds: f32,
}

/// Length of the windows [`loudest_moment`] compares, and of the finer
/// ones [`onset`] does, seconds.
const LOUDEST_WINDOW: f32 = 0.1;
const ONSET_WINDOW: f32 = 0.01;
/// A take has begun once a window reaches this share of the loudest
/// one's power (-20 dB).
const ONSET_POWER: f32 = 0.01;

/// Seconds into a WAV file (PCM 16 or 24 bit, or 32-bit float) of its
/// loudest 100 ms, or `None` if it cannot be read.
pub fn loudest_moment(bytes: &[u8]) -> Option<f32> {
    let (powers, hop) = powers(bytes, LOUDEST_WINDOW)?;
    let loudest = powers
        .iter()
        .enumerate()
        .fold((f32::MIN, 0), |best, (i, power)| {
            if *power > best.0 { (*power, i) } else { best }
        })
        .1;
    Some((loudest as f32 + 1.0) * hop)
}

/// Seconds into a WAV file at which its sound begins (the first 10 ms
/// within 20 dB of the loudest), or `None` if it cannot be read.
pub fn onset(bytes: &[u8]) -> Option<f32> {
    let (powers, hop) = powers(bytes, ONSET_WINDOW)?;
    let loudest = powers.iter().copied().fold(0.0, f32::max);
    let first = powers
        .iter()
        .position(|power| *power >= loudest * ONSET_POWER)?;
    Some(first as f32 * hop)
}

/// What a WAV file (PCM 16 or 24 bit, or 32-bit float) holds.
struct Wav<'a> {
    format: u16,
    channels: usize,
    rate: u32,
    bits: u16,
    data: &'a [u8],
}

impl Wav<'_> {
    /// Bytes to a sample.
    fn width(&self) -> usize {
        usize::from(self.bits / 8)
    }

    fn frames(&self) -> usize {
        self.data.len() / (self.channels * self.width())
    }
}

/// Reads a WAV file's format and finds its samples.
fn wav(bytes: &[u8]) -> Option<Wav<'_>> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |i: usize| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut format, mut channels, mut rate, mut bits) = (0, 0, 0, 0);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = bytes.get(at..at + 4)?;
        let size = u32_at(at + 4)? as usize;
        let body = at + 8;
        if id == b"fmt " {
            format = u16_at(body)?;
            channels = usize::from(u16_at(body + 2)?);
            rate = u32_at(body + 4)?;
            bits = u16_at(body + 14)?;
            if format == 0xfffe {
                // WAVE_FORMAT_EXTENSIBLE: the sub-format's first two bytes.
                format = u16_at(body + 24)?;
            }
        } else if id == b"data" {
            let data = bytes.get(body..(body + size).min(bytes.len()))?;
            if channels == 0 || rate == 0 || bits < 8 {
                return None;
            }
            return Some(Wav {
                format,
                channels,
                rate,
                bits,
                data,
            });
        }
        at = body + size + (size & 1);
    }
    None
}

/// How long a WAV file is, seconds, or `None` if it cannot be read.
pub fn seconds(bytes: &[u8]) -> Option<f32> {
    let wav = wav(bytes)?;
    Some(wav.frames() as f32 / wav.rate as f32)
}

/// Signal power of a WAV file in windows of `seconds`, each starting half
/// a window after the one before, and that step in seconds.
fn powers(bytes: &[u8], seconds: f32) -> Option<(Vec<f32>, f32)> {
    let wav = wav(bytes)?;
    let (channels, width) = (wav.channels, wav.width());
    let sample = |frame: usize, channel: usize| -> Option<f32> {
        let i = (frame * channels + channel) * width;
        let b = wav.data.get(i..i + width)?;
        Some(match (wav.format, wav.bits) {
            (1, 16) => f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0,
            (1, 24) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            (3, 32) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            _ => return None,
        })
    };
    let frames = wav.frames();
    let window = ((wav.rate as f32 * seconds) as usize).max(2);
    let hop = window / 2;
    let mut powers = Vec::with_capacity(frames / hop + 1);
    for start in (0..frames.saturating_sub(window)).step_by(hop) {
        let mut power = 0.0;
        for frame in (start..start + window).step_by(4) {
            for channel in 0..channels {
                let v = sample(frame, channel)?;
                power += v * v;
            }
        }
        powers.push(power);
    }
    Some((powers, hop as f32 / wav.rate as f32))
}

/// Sounds the game plays, registered by each feature for the startup
/// report.
#[derive(Resource, Default, Debug)]
pub struct UsedSounds(pub Vec<Sound>);

/// Reports sounds that are not built yet, once.
pub(super) fn report_missing(bank: Res<SoundBank>, used: Res<UsedSounds>) {
    let _span = crate::core::profile::span("audio::engine::bank::report_missing");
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

    /// A 16-bit stereo file, quiet but for a burst at 1.5 s.
    #[test]
    fn finds_the_loudest_moment() {
        let rate = 48_000u32;
        let frames = rate as usize * 3;
        let mut data = Vec::with_capacity(frames * 4);
        for frame in 0..frames {
            let t = frame as f32 / rate as f32;
            let level = if (1.45..1.55).contains(&t) { 0.8 } else { 0.01 };
            let v = ((t * 440.0 * std::f32::consts::TAU).sin() * level * 32_767.0) as i16;
            data.extend(v.to_le_bytes());
            data.extend(v.to_le_bytes());
        }
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 4).to_le_bytes());
        wav.extend(4u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        let peak = loudest_moment(&wav).unwrap();
        assert!((peak - 1.5).abs() < 0.06, "{peak}");
        assert_eq!(loudest_moment(b"not a wav"), None);
        let begins = onset(&wav).unwrap();
        assert!((begins - 1.45).abs() < 0.011, "{begins}");
        assert_eq!(onset(b"not a wav"), None);
        assert!((seconds(&wav).unwrap() - 3.0).abs() < 1e-4);
        assert_eq!(seconds(b"not a wav"), None);
    }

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
