/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! WAV files as planar `f32` audio.

use std::path::Path;

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

/// Planar audio: one `Vec` per channel, full scale is ±1.
#[derive(Clone, Debug)]
pub struct Audio {
    pub rate: u32,
    pub channels: Vec<Vec<f32>>,
    /// Bit depth of the file it was read from (0 if made in memory).
    pub source_bits: u16,
    /// Samples at the integer format's full scale, per channel, as read.
    pub full_scale_samples: usize,
}

impl Audio {
    pub fn new(rate: u32, channels: Vec<Vec<f32>>) -> Self {
        Self {
            rate,
            channels,
            source_bits: 0,
            full_scale_samples: 0,
        }
    }

    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / f64::from(self.rate)
    }

    /// Interleaved samples, for the loudness meter.
    pub fn interleaved(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.frames() * self.channels.len());
        for i in 0..self.frames() {
            for channel in &self.channels {
                out.push(channel[i]);
            }
        }
        out
    }

    pub fn apply_gain_db(&mut self, db: f64) {
        let gain = 10f64.powf(db / 20.0) as f32;
        for channel in &mut self.channels {
            for sample in channel.iter_mut() {
                *sample *= gain;
            }
        }
    }

    /// Averages the channels into one.
    pub fn to_mono(&mut self) {
        if self.channels.len() < 2 {
            return;
        }
        let n = self.channels.len() as f32;
        let mono = (0..self.frames())
            .map(|i| self.channels.iter().map(|c| c[i]).sum::<f32>() / n)
            .collect();
        self.channels = vec![mono];
    }
}

/// Reads a PCM (16, 24 or 32-bit integer) or 32-bit float WAV.
pub fn read(path: &Path) -> Result<Audio, String> {
    let error = |e: hound::Error| format!("{}: {e}", path.display());
    let mut reader = WavReader::open(path).map_err(error)?;
    let spec = reader.spec();
    let count = usize::from(spec.channels);
    let mut channels = vec![Vec::with_capacity(reader.len() as usize / count); count];
    let mut full_scale = 0;
    match spec.sample_format {
        SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
            let top = (1i64 << (spec.bits_per_sample - 1)) - 1;
            for (i, sample) in reader.samples::<i32>().enumerate() {
                let value = sample.map_err(error)?;
                if i64::from(value) >= top || i64::from(value) < -top {
                    full_scale += 1;
                }
                channels[i % count].push(value as f32 / max);
            }
        }
        SampleFormat::Float => {
            for (i, sample) in reader.samples::<f32>().enumerate() {
                let value = sample.map_err(error)?;
                if value.abs() >= 1.0 {
                    full_scale += 1;
                }
                channels[i % count].push(value);
            }
        }
    }
    Ok(Audio {
        rate: spec.sample_rate,
        channels,
        source_bits: spec.bits_per_sample,
        full_scale_samples: full_scale,
    })
}

/// Writes 32-bit float (intermediate files).
pub fn write_f32(path: &Path, audio: &Audio) -> Result<(), String> {
    let spec = WavSpec {
        channels: audio.channels.len() as u16,
        sample_rate: audio.rate,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    write_with(path, spec, audio, |w, s| w.write_sample(s))
}

/// Writes 24-bit PCM (game files). Values are clamped to full scale; the
/// tools never let a gain reach it (true peak stays at or below -1 dBTP).
pub fn write_i24(path: &Path, audio: &Audio) -> Result<(), String> {
    let spec = WavSpec {
        channels: audio.channels.len() as u16,
        sample_rate: audio.rate,
        bits_per_sample: 24,
        sample_format: SampleFormat::Int,
    };
    const MAX: f32 = 8_388_607.0;
    write_with(path, spec, audio, |w, s| {
        w.write_sample((s * MAX).round().clamp(-MAX - 1.0, MAX) as i32)
    })
}

fn write_with(
    path: &Path,
    spec: WavSpec,
    audio: &Audio,
    mut put: impl FnMut(&mut WavWriter<std::io::BufWriter<std::fs::File>>, f32) -> hound::Result<()>,
) -> Result<(), String> {
    let error = |e: hound::Error| format!("{}: {e}", path.display());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut writer = WavWriter::create(path, spec).map_err(error)?;
    for i in 0..audio.frames() {
        for channel in &audio.channels {
            put(&mut writer, channel[i]).map_err(error)?;
        }
    }
    writer.finalize().map_err(error)
}
