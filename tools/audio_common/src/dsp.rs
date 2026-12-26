/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Filters, fades and crossfades.

use std::f64::consts::PI;

/// A biquad section (RBJ cookbook), transposed direct form II, in `f64`.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn new(b: [f64; 3], a: [f64; 3]) -> Self {
        Self {
            b0: b[0] / a[0],
            b1: b[1] / a[0],
            b2: b[2] / a[0],
            a1: a[1] / a[0],
            a2: a[2] / a[0],
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn lowpass(rate: u32, cutoff: f64, q: f64) -> Self {
        let w = 2.0 * PI * cutoff / f64::from(rate);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * q);
        Self::new(
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        )
    }

    pub fn highpass(rate: u32, cutoff: f64, q: f64) -> Self {
        let w = 2.0 * PI * cutoff / f64::from(rate);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * q);
        Self::new(
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        )
    }

    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Q of a second-order Butterworth section.
pub const BUTTERWORTH_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;
/// Qs of the two sections of a fourth-order Butterworth filter.
pub const BUTTERWORTH4_Q: [f64; 2] = [0.541_196_1, 1.306_563];

/// Runs a cascade of sections over one channel in place.
pub fn filter(samples: &mut [f32], sections: &[Biquad]) {
    let mut sections = sections.to_vec();
    for sample in samples.iter_mut() {
        let mut x = f64::from(*sample);
        for section in &mut sections {
            x = section.process(x);
        }
        *sample = x as f32;
    }
}

/// Second-order (12 dB per octave) Butterworth high-pass, in place.
pub fn highpass_12db(samples: &mut [f32], rate: u32, cutoff: f64) {
    filter(samples, &[Biquad::highpass(rate, cutoff, BUTTERWORTH_Q)]);
}

/// Raised-cosine gain from 0 to 1 over `t` in [0, 1].
fn rise(t: f64) -> f32 {
    (0.5 - 0.5 * (PI * t.clamp(0.0, 1.0)).cos()) as f32
}

pub fn fade_in(samples: &mut [f32], frames: usize) {
    let frames = frames.min(samples.len());
    for (i, sample) in samples.iter_mut().take(frames).enumerate() {
        *sample *= rise(i as f64 / frames as f64);
    }
}

pub fn fade_out(samples: &mut [f32], frames: usize) {
    let n = samples.len();
    let frames = frames.min(n);
    for i in 0..frames {
        samples[n - 1 - i] *= rise(i as f64 / frames as f64);
    }
}

/// Equal-power gains (out, in) at `t` in [0, 1]: constant summed power for
/// uncorrelated material.
pub fn equal_power(t: f64) -> (f32, f32) {
    let angle = 0.5 * PI * t.clamp(0.0, 1.0);
    (angle.cos() as f32, angle.sin() as f32)
}

/// Appends `next` to `out`, overlapping the last `overlap` frames of `out`
/// with the first `overlap` frames of `next` through an equal-power
/// crossfade.
pub fn append_crossfaded(out: &mut Vec<f32>, next: &[f32], overlap: usize) {
    let overlap = overlap.min(out.len()).min(next.len());
    let start = out.len() - overlap;
    for i in 0..overlap {
        let (g_out, g_in) = equal_power((i as f64 + 0.5) / overlap as f64);
        out[start + i] = out[start + i] * g_out + next[i] * g_in;
    }
    out.extend_from_slice(&next[overlap..]);
}

/// Closes a chain into a seamless circle: the last `overlap` frames are
/// crossfaded into the first ones and removed, so playing the result on
/// repeat continues the tail into the head.
pub fn close_loop(chain: &mut Vec<f32>, overlap: usize) {
    let overlap = overlap.min(chain.len() / 2);
    let tail_start = chain.len() - overlap;
    for i in 0..overlap {
        let (g_out, g_in) = equal_power((i as f64 + 0.5) / overlap as f64);
        chain[i] = chain[tail_start + i] * g_out + chain[i] * g_in;
    }
    chain.truncate(tail_start);
}

/// How alike the last `overlap` frames before `end` and the first
/// `overlap` frames are, -1 to 1, over every channel: 1 where the end
/// carries straight on into the start.
pub fn seam_likeness(channels: &[Vec<f32>], end: usize, overlap: usize) -> f64 {
    let (mut across, mut tail, mut head) = (0.0f64, 0.0f64, 0.0f64);
    for channel in channels {
        for i in 0..overlap {
            let (a, b) = (f64::from(channel[end - overlap + i]), f64::from(channel[i]));
            across += a * b;
            tail += a * a;
            head += b * b;
        }
    }
    across / (tail * head).sqrt().max(1e-12)
}

/// Closes one take into a loop of nearly its own length. Up to
/// `max_trim` frames come off its end, as many as make the end carry on
/// into the start best; the last `overlap` frames left are then
/// crossfaded into the first and removed. The crossfade keeps the level
/// whatever the likeness: equal power for unlike ends, nearer equal gain
/// the more alike they are. Hands back the frames trimmed and the
/// likeness there.
pub fn close_own_loop(channels: &mut [Vec<f32>], overlap: usize, max_trim: usize) -> (usize, f64) {
    let n = channels[0].len();
    let overlap = overlap.min(n / 4).max(1);
    let max_trim = max_trim.min(n / 4);
    let (trim, likeness) = (0..=max_trim)
        .map(|trim| (trim, seam_likeness(channels, n - trim, overlap)))
        .fold(
            (0, f64::MIN),
            |best, tried| {
                if tried.1 > best.1 { tried } else { best }
            },
        );
    let alike = likeness.clamp(0.0, 1.0);
    for channel in channels.iter_mut() {
        channel.truncate(n - trim);
        let tail_start = channel.len() - overlap;
        for i in 0..overlap {
            let (g_out, g_in) = equal_power((i as f64 + 0.5) / overlap as f64);
            let level = (1.0 + 2.0 * alike * f64::from(g_out) * f64::from(g_in)).sqrt() as f32;
            channel[i] = (channel[tail_start + i] * g_out + channel[i] * g_in) / level;
        }
        channel.truncate(tail_start);
    }
    (trim, likeness)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone that does not fit its take a whole number of times is
    /// trimmed until it does, and closes without a step or a swell.
    #[test]
    fn a_tone_closes_on_its_own_period() {
        let rate = 48_000.0;
        let tone = |i: usize| (2.0 * PI * 23.7 * i as f64 / rate).sin() as f32;
        let mut channels = vec![(0..96_000).map(tone).collect::<Vec<f32>>()];
        let (trim, likeness) = close_own_loop(&mut channels, 4_800, 4_800);
        assert!(likeness > 0.999, "{likeness}");
        assert!(trim > 0);
        let looped = &channels[0];
        let n = looped.len();
        // The largest step anywhere, the wrap included, is a sample's.
        let step = (0..n)
            .map(|i| (looped[(i + 1) % n] - looped[i]).abs())
            .fold(0.0f32, f32::max);
        assert!(step < 0.004, "{step}");
        let peak = looped.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 0.01, "{peak}");
    }

    #[test]
    fn highpass_removes_dc_keeps_highs() {
        let rate = 48_000;
        let mut dc = vec![1.0f32; rate as usize];
        highpass_12db(&mut dc, rate, 70.0);
        assert!(dc[dc.len() - 1].abs() < 1e-3);
        let mut tone: Vec<f32> = (0..rate)
            .map(|i| (2.0 * PI * 2_000.0 * f64::from(i) / f64::from(rate)).sin() as f32)
            .collect();
        highpass_12db(&mut tone, rate, 70.0);
        let peak = tone[rate as usize / 2..]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 0.01, "{peak}");
    }

    #[test]
    fn closed_loop_is_continuous() {
        // A ramp closed into a loop: the head now starts where the tail was.
        let mut chain: Vec<f32> = (0..1000).map(|i| i as f32).collect();
        close_loop(&mut chain, 100);
        assert_eq!(chain.len(), 900);
        // Wrapping from the last frame (899) to the first (≈ 900 · g_out).
        let jump = (chain[0] - 900.0 * equal_power(0.005).0).abs();
        assert!(jump < 1.0, "{}", chain[0]);
    }
}
