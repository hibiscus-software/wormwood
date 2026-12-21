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
    let frame = ((ONSET_FRAME * f64::from(audio.rate)) as usize).max(1);
    let envelope: Vec<f64> = (0..audio.frames().div_ceil(frame))
        .map(|i| rms_db(audio, i * frame, frame))
        .collect();
    let loudest = envelope.iter().copied().fold(f64::MIN, f64::max);
    let floor = ONSET_FLOOR_DB.max(loudest - ONSET_RANGE_DB);
    let mut count = 0;
    // Level of the last counted peak (or the highest since it), and the
    // lowest level since then.
    let mut peak: Option<f64> = None;
    let mut valley = f64::MAX;
    for &level in &envelope {
        match peak {
            None if level > floor => {
                count = 1;
                peak = Some(level);
                valley = level;
            }
            None => {}
            Some(p) => {
                valley = valley.min(level);
                if level > floor && level > valley + separation_db && p > valley + separation_db {
                    count += 1;
                    peak = Some(level);
                    valley = level;
                } else if level > p && valley >= p - separation_db {
                    // Still rising into the same event.
                    peak = Some(level);
                    valley = level;
                }
            }
        }
    }
    count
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
