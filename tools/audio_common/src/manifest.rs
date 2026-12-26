/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! `assets/audio/manifest.ron`: every sound by ID, and where its takes come
//! from.

use std::{fs, path::Path};

use serde::Deserialize;

#[derive(Deserialize, Debug)]
pub struct Manifest {
    pub elevenlabs: Vec<Sound>,
    #[serde(default)]
    pub sonniss: Vec<SonnissFile>,
}

impl Manifest {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn sound(&self, id: &str) -> Option<&Sound> {
        self.elevenlabs.iter().find(|s| s.id == id)
    }
}

/// Loops are stitched by `make_loop`; one-shots are played as they are.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Loop,
    OneShot,
}

/// Which ElevenLabs delivery a take comes from.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Delivery {
    /// The original delivery (239 files, all IDs).
    First,
    /// The regenerated `REDO` set.
    Second,
}

impl Delivery {
    pub fn folder(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
        }
    }
}

/// Which takes of an ID to use.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub enum Takes {
    /// Every take of the first delivery.
    #[default]
    First,
    /// Every take of the second delivery only.
    Second,
    /// Every take of both deliveries.
    Both,
    /// Exactly these takes (1-based, in file-name order per delivery).
    Pick(Vec<(Delivery, u32)>),
}

impl Takes {
    /// Whether take `number` (1-based) of `delivery` is used.
    pub fn uses(&self, delivery: Delivery, number: u32) -> bool {
        match self {
            Self::First => delivery == Delivery::First,
            Self::Second => delivery == Delivery::Second,
            Self::Both => true,
            Self::Pick(list) => list.contains(&(delivery, number)),
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Sound {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Feature folder under `assets/audio/`, e.g. `weather/wind`.
    pub category: String,
    /// The handoff that first uses the sound.
    pub stage: u32,
    #[serde(default)]
    pub takes: Takes,
    /// Exempt from the rumble high-pass (wind body, thunder).
    #[serde(default)]
    pub keep_low: bool,
    /// Set aside one-shot takes with more than one event.
    #[serde(default)]
    pub single_onset: bool,
    /// Takes confirmed by ear as one event (Cody's sound list): their onset
    /// count is reported but does not set them aside.
    #[serde(default)]
    pub approved: Vec<(Delivery, u32)>,
    /// A loop that keeps the length of its take: its first kept take is
    /// closed on itself with a short crossfade, where the end best
    /// continues into the start (`make_loop`). For short, steady tones
    /// such as an engine at one speed.
    #[serde(default)]
    pub own_length: bool,
    /// One-shots cut out of each take, each between these seconds of it
    /// (one tick of a relay out of a take of it ticking): every window
    /// becomes a take of its own, beginning where its sound does.
    #[serde(default)]
    pub cut: Vec<(f64, f64)>,
}

/// One file from a Sonniss GDC Game Audio Bundle.
#[derive(Deserialize, Clone, Debug)]
pub struct SonnissFile {
    /// Bundle year, e.g. 2024.
    pub bundle_year: u32,
    /// File name as shipped in the bundle.
    pub file: String,
    /// What it is used for.
    pub used_for: String,
}
