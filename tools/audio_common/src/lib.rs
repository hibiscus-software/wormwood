/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Code shared by `fetch_audio`, `prep_audio` and `make_loop`: the audio
//! manifest, WAV reading and writing, filters and measurements.

pub mod analysis;
pub mod dsp;
pub mod manifest;
pub mod wav;

/// Untouched ElevenLabs deliveries: `first/<ID>/…` and `second/<ID>/…`.
pub const ELEVENLABS_DIR: &str = "assets/source/audio/elevenlabs";
/// Untouched Sonniss files: `<year>/<file>`.
pub const SONNISS_DIR: &str = "assets/source/audio/sonniss";
/// Prepared loop takes (`<ID>_<NN>.wav`) and the preparation report; input
/// to `make_loop`, not shipped.
pub const PREPARED_DIR: &str = "assets/source/audio/prepared";
/// Game audio: `<category>/<ID>.wav` loops and `<category>/<ID>/<ID>_<NN>.wav`
/// one-shots.
pub const AUDIO_DIR: &str = "assets/audio";
/// The manifest.
pub const MANIFEST: &str = "assets/audio/manifest.ron";
/// Every ElevenLabs take is 48 kHz.
pub const SAMPLE_RATE: u32 = 48_000;
