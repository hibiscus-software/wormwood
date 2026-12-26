/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Measurements: loudness and true peak (ITU-R BS.1770 through `ebur128`),
//! stereo correlation, low-frequency share, edge levels and onsets.

use ebur128::{Channel, EbuR128, Mode};

use crate::{
    dsp::{BUTTERWORTH4_Q, Biquad, filter},
    wav::Audio,
};

/// Integrated loudness (LUFS) and true peak (dBTP, highest channel).
/// A mono file is measured as dual mono: it plays on both speakers.
pub fn loudness(audio: &Audio) -> Result<(f64, f64), String> {
    let channels = audio.channels.len() as u32;
    let mut meter = EbuR128::new(channels, audio.rate, Mode::I | Mode::TRUE_PEAK)
        .map_err(|e| format!("loudness meter: {e}"))?;
    if channels == 1 {
        meter
            .set_channel(0, Channel::DualMono)
            .map_err(|e| format!("loudness meter: {e}"))?;
    }
    meter
        .add_frames_f32(&audio.interleaved())
        .map_err(|e| format!("loudness meter: {e}"))?;
    let lufs = meter
        .loudness_global()
        .map_err(|e| format!("loudness: {e}"))?;
    let mut peak = 0.0f64;
    for c in 0..channels {
        peak = peak.max(meter.true_peak(c).map_err(|e| format!("true peak: {e}"))?);
    }
    Ok((lufs, to_db(peak)))
}

pub fn to_db(amplitude: f64) -> f64 {
    20.0 * amplitude.max(1e-12).log10()
}

/// Pearson correlation between left and right (1 for a mono file).
pub fn stereo_correlation(audio: &Audio) -> f64 {
    let [l, r] = match audio.channels.as_slice() {
        [l, r] => [l, r],
        _ => return 1.0,
    };
    let n = l.len() as f64;
    let mean_l = l.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
    let mean_r = r.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
    let (mut lr, mut ll, mut rr) = (0.0, 0.0, 0.0);
    for (&a, &b) in l.iter().zip(r) {
        let (a, b) = (f64::from(a) - mean_l, f64::from(b) - mean_r);
        lr += a * b;
        ll += a * a;
        rr += b * b;
    }
    if ll <= 0.0 || rr <= 0.0 {
        return 1.0;
    }
    lr / (ll * rr).sqrt()
}

/// Share of the energy below `cutoff` Hz (fourth-order Butterworth split).
pub fn low_share(audio: &Audio, cutoff: f64) -> f64 {
    let sections = BUTTERWORTH4_Q.map(|q| Biquad::lowpass(audio.rate, cutoff, q));
    let (mut low, mut total) = (0.0, 0.0);
    for channel in &audio.channels {
        let mut filtered = channel.clone();
        filter(&mut filtered, &sections);
        low += filtered.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
        total += channel.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
    }
    if total <= 0.0 { 0.0 } else { low / total }
}

/// RMS level (dBFS, all channels) of `frames` frames starting at `start`.
pub fn rms_db(audio: &Audio, start: usize, frames: usize) -> f64 {
    let end = (start + frames).min(audio.frames());
    let start = start.min(end);
    let (mut sum, mut count) = (0.0, 0usize);
    for channel in &audio.channels {
        for &v in &channel[start..end] {
            sum += f64::from(v).powi(2);
            count += 1;
        }
    }
    if count == 0 {
        return -120.0;
    }
    10.0 * (sum / count as f64).max(1e-24).log10()
}

/// Levels of the first and last `seconds`, dBFS RMS.
pub fn edge_levels(audio: &Audio, seconds: f64) -> (f64, f64) {
    let frames = (seconds * f64::from(audio.rate)) as usize;
    let n = audio.frames();
    (
        rms_db(audio, 0, frames),
        rms_db(audio, n.saturating_sub(frames), frames),
    )
}

/// Envelope frame for onset counting, seconds.
const ONSET_FRAME: f64 = 0.02;
/// A peak counts only above this level (dBFS)...
const ONSET_FLOOR_DB: f64 = -60.0;
/// ...and no more than this far below the loudest peak: a ripple 20 dB
/// under a drip is its splash, not a second drop.
const ONSET_RANGE_DB: f64 = 20.0;

/// Counts events: peaks more than `separation_db` above the level between
/// them and the previous counted peak.
pub fn count_onsets(audio: &Audio, separation_db: f64) -> usize {
    onset_times(audio, separation_db).len()
}

/// Where each event begins, seconds: events as [`count_onsets`] counts
/// them, each put at the quietest moment before its rise.
pub fn onset_times(audio: &Audio, separation_db: f64) -> Vec<f64> {
    let frame = ((ONSET_FRAME * f64::from(audio.rate)) as usize).max(1);
    let envelope: Vec<f64> = (0..audio.frames().div_ceil(frame))
        .map(|i| rms_db(audio, i * frame, frame))
        .collect();
    let loudest = envelope.iter().copied().fold(f64::MIN, f64::max);
    let floor = ONSET_FLOOR_DB.max(loudest - ONSET_RANGE_DB);
    let mut onsets = Vec::new();
    // Level of the last counted peak (or the highest since it), and the
    // lowest level since then with the frame it was at.
    let mut peak: Option<f64> = None;
    let mut valley = (f64::MAX, 0);
    for (at, &level) in envelope.iter().enumerate() {
        match peak {
            None if level > floor => {
                onsets.push(at);
                peak = Some(level);
                valley = (level, at);
            }
            None => {}
            Some(p) => {
                if level < valley.0 {
                    valley = (level, at);
                }
                if level > floor && level > valley.0 + separation_db && p > valley.0 + separation_db
                {
                    onsets.push(valley.1 + 1);
                    peak = Some(level);
                    valley = (level, at);
                } else if level > p && valley.0 >= p - separation_db {
                    // Still rising into the same event.
                    peak = Some(level);
                    valley = (level, at);
                }
            }
        }
    }
    onsets
        .into_iter()
        .map(|at| (at * frame) as f64 / f64::from(audio.rate))
        .collect()
}

/// The channels averaged, low-passed at `cutoff` Hz and thinned to every
/// `step`th frame.
fn thinned(audio: &Audio, cutoff: f64, step: usize) -> Vec<f32> {
    let n = audio.frames();
    let mut mono = vec![0.0f32; n];
    for channel in &audio.channels {
        for (sum, sample) in mono.iter_mut().zip(channel) {
            *sum += sample / audio.channels.len() as f32;
        }
    }
    filter(
        &mut mono,
        &BUTTERWORTH4_Q.map(|q| Biquad::lowpass(audio.rate, cutoff, q)),
    );
    mono.into_iter().step_by(step.max(1)).collect()
}

/// The strongest tones of a sound between `low` and `high` Hz (an
/// engine's firing and its harmonics), strongest first: each a frequency
/// in Hz and its level in dB under the strongest. Up to `count`, no two
/// within 4% of each other.
pub fn strongest_tones(audio: &Audio, low: f64, high: f64, count: usize) -> Vec<(f64, f64)> {
    const STEP: usize = 8;
    /// Hz between the frequencies tried.
    const FINE: f64 = 0.2;
    let signal = thinned(audio, (2.0 * high).min(2_500.0), STEP);
    let rate = f64::from(audio.rate) / STEP as f64;
    if signal.len() < 64 {
        return Vec::new();
    }
    let n = signal.len() as f64;
    // Each frequency's power, with a Hann window (Goertzel).
    let powers: Vec<(f64, f64)> = (0..((high - low) / FINE) as usize)
        .map(|at| {
            let hz = low + at as f64 * FINE;
            let turn = std::f64::consts::TAU * hz / rate;
            let coefficient = 2.0 * turn.cos();
            let (mut a, mut b) = (0.0f64, 0.0f64);
            for (i, sample) in signal.iter().enumerate() {
                let window = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
                let next = f64::from(*sample) * window + coefficient * a - b;
                b = a;
                a = next;
            }
            (hz, a * a + b * b - coefficient * a * b)
        })
        .collect();
    let mut peaks: Vec<(f64, f64)> = (1..powers.len().saturating_sub(1))
        .filter(|&i| powers[i].1 > powers[i - 1].1 && powers[i].1 >= powers[i + 1].1)
        .map(|i| powers[i])
        .collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let Some(&(_, top)) = peaks.first() else {
        return Vec::new();
    };
    let mut kept: Vec<(f64, f64)> = Vec::new();
    for (hz, power) in peaks {
        if kept.len() < count
            && kept
                .iter()
                .all(|(other, _)| (hz / other - 1.0).abs() > 0.04)
        {
            kept.push((hz, 10.0 * (power / top).max(1e-12).log10()));
        }
    }
    kept
}

/// The edges of the bands [`band_levels`] measures, Hz.
pub const BANDS_HZ: [f64; 3] = [250.0, 1_000.0, 4_000.0];

/// The sound split into four bands (below 250 Hz, to 1 kHz, to 4 kHz and
/// above), each with the channels averaged: for comparing the colour of
/// two moments.
pub fn bands(audio: &Audio) -> [Vec<f32>; 4] {
    let whole = thinned(audio, 20_000.0, 1);
    let below = |cutoff: f64| {
        let mut low = whole.clone();
        filter(
            &mut low,
            &BUTTERWORTH4_Q.map(|q| Biquad::lowpass(audio.rate, cutoff, q)),
        );
        low
    };
    let lows = BANDS_HZ.map(below);
    let minus = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a - b).collect::<Vec<f32>>();
    [
        lows[0].clone(),
        minus(&lows[1], &lows[0]),
        minus(&lows[2], &lows[1]),
        minus(&whole, &lows[2]),
    ]
}

/// Level of `frames` frames of each band from `start`, dB, wrapping round
/// the end as a loop does.
pub fn band_levels(bands: &[Vec<f32>; 4], start: usize, frames: usize) -> [f64; 4] {
    bands.each_ref().map(|band| {
        let n = band.len().max(1);
        let power: f64 = (0..frames)
            .map(|i| f64::from(band[(start + i) % n]).powi(2))
            .sum::<f64>()
            / frames.max(1) as f64;
        10.0 * power.max(1e-12).log10()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clicks(times: &[f64]) -> Audio {
        let rate = 48_000;
        let mut samples = vec![0.0f32; rate as usize * 2];
        for &t in times {
            let start = (t * f64::from(rate)) as usize;
            for i in 0..2_400 {
                // 50 ms decaying burst.
                let decay = (-(i as f32) / 300.0).exp();
                samples[start + i] += 0.5 * decay * if i % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        Audio::new(rate, vec![samples])
    }

    #[test]
    fn counts_separate_events() {
        assert_eq!(count_onsets(&clicks(&[0.2]), 12.0), 1);
        assert_eq!(count_onsets(&clicks(&[0.2, 1.0]), 12.0), 2);
        assert_eq!(count_onsets(&clicks(&[0.2, 0.6, 1.4]), 12.0), 3);
    }

    #[test]
    fn mono_correlates_fully() {
        let a: Vec<f32> = (0..4800)
            .map(|i| ((i * 7919) % 101) as f32 / 101.0 - 0.5)
            .collect();
        let audio = Audio::new(48_000, vec![a.clone(), a]);
        assert!(stereo_correlation(&audio) > 0.999);
    }
}
