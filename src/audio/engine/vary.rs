/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! One-shots with few takes, played often: each playing is a take other
//! than the last one, at a pitch and a gain a little either side of its
//! own. Used by the vehicles and the weapons (it was the vehicles' own
//! until handoff W7).

use serde::Deserialize;

/// How one-shots are varied each time they are played.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Variation {
    /// The pitch is within this share either side.
    pub pitch: f32,
    /// The gain is within this many dB either side.
    pub gain_db: f32,
}

/// An amplitude from decibels.
pub fn amp(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// A number from 0 up to 1.
pub fn chance(rng: &mut u64) -> f32 {
    // xorshift64*
    *rng ^= *rng >> 12;
    *rng ^= *rng << 25;
    *rng ^= *rng >> 27;
    ((rng.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32) / (1u64 << 24) as f32
}

/// Which of `count` takes to play: any but the last one played.
pub fn pick(count: usize, last: Option<usize>, rng: &mut u64) -> usize {
    match (count, last) {
        (0 | 1, _) => 0,
        (_, Some(last)) if last < count => {
            let other = (chance(rng) * (count - 1) as f32) as usize;
            let other = other.min(count - 2);
            if other >= last { other + 1 } else { other }
        }
        _ => ((chance(rng) * count as f32) as usize).min(count - 1),
    }
}

/// What this playing's pitch and amplitude are multiplied by.
pub fn varied(variation: Variation, rng: &mut u64) -> (f32, f32) {
    let pitch = 1.0 + variation.pitch * (2.0 * chance(rng) - 1.0);
    let gain = amp(variation.gain_db * (2.0 * chance(rng) - 1.0));
    (pitch, gain)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With two or three takes the same one is never played twice
    /// running, and every take gets played.
    #[test]
    fn a_take_is_never_played_twice_running() {
        let mut rng = 0x1234_5678_9abc_def1;
        for count in [2, 3] {
            let mut last = None;
            let mut played = vec![0; count];
            for _ in 0..500 {
                let take = pick(count, last, &mut rng);
                assert!(take < count);
                assert_ne!(Some(take), last, "{count} takes");
                played[take] += 1;
                last = Some(take);
            }
            assert!(played.iter().all(|times| *times > 100), "{played:?}");
        }
        assert_eq!(pick(1, Some(0), &mut rng), 0);
        assert_eq!(pick(0, None, &mut rng), 0);
    }

    /// Pitch within 4 % and gain within 1.5 dB either side, and spread
    /// over both.
    #[test]
    fn each_playing_is_varied_within_its_bounds() {
        let variation = Variation {
            pitch: 0.04,
            gain_db: 1.5,
        };
        let mut rng = 0x1234_5678_9abc_def1;
        let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for _ in 0..2_000 {
            let (pitch, gain) = varied(variation, &mut rng);
            assert!((0.96..=1.04).contains(&pitch), "{pitch}");
            let db = 20.0 * gain.log10();
            assert!((-1.5..=1.5).contains(&db), "{db}");
            low = (low.0.min(pitch), low.1.min(db));
            high = (high.0.max(pitch), high.1.max(db));
        }
        assert!(low.0 < 0.965 && high.0 > 1.035, "{low:?} to {high:?}");
        assert!(low.1 < -1.3 && high.1 > 1.3, "{low:?} to {high:?}");
    }
}
