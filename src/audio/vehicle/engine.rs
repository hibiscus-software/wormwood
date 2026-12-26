/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The engine's note, as functions of numbers.
//!
//! Every loop under throttle stands for one engine speed (its home).
//! The two around the speed now are heard, with equal power between them
//! on a logarithmic scale, each played at the engine's speed over its
//! own home (within the pitch range, so that none is stretched far). As
//! the throttle closes in gear above idle the whole of that gives way,
//! again with equal power, to the overrun loop. Load makes all of it
//! louder and brighter.

use crate::vehicle::definition::audio::{EngineSound, StarterSound};

/// What the engine is doing, as the mix takes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Running {
    pub rpm: f32,
    /// The throttle in effect, 0 to 1.
    pub throttle: f32,
    /// The share of full torque at this speed, 0 to 1.
    pub load: f32,
    /// How far the engine is coupled to the wheels, 0 to 1: in gear with
    /// the clutch home.
    pub coupled: f32,
}

/// What each of the engine's loops plays at.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineMix {
    /// One for each layer: its share of the amplitude and its pitch.
    pub layers: Vec<(f32, f32)>,
    /// The overrun loop's.
    pub overrun: (f32, f32),
    /// What all of them are multiplied by for the load.
    pub level: f32,
    /// The low-pass on all of them, Hz.
    pub cutoff_hz: f32,
}

#[cfg(test)]
impl EngineMix {
    /// The summed power of the loops' shares: 1 whatever the engine does.
    pub fn power(&self) -> f32 {
        self.layers
            .iter()
            .map(|(share, _)| share * share)
            .sum::<f32>()
            + self.overrun.0 * self.overrun.0
    }
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// An amplitude from decibels.
pub fn amp(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// The shares of a ladder of loops whose homes rise: equal power between
/// the two around `value` on a logarithmic scale, the first alone below
/// it and the last alone above.
pub fn ladder(homes: &[f32], value: f32) -> Vec<f32> {
    let mut shares = vec![0.0; homes.len()];
    let Some(last) = homes.len().checked_sub(1) else {
        return shares;
    };
    if value <= homes[0] {
        shares[0] = 1.0;
    } else if value >= homes[last] {
        shares[last] = 1.0;
    } else {
        let rung = homes
            .windows(2)
            .position(|pair| value < pair[1])
            .unwrap_or(last - 1);
        let (low, high) = (homes[rung].ln(), homes[rung + 1].ln());
        let angle =
            ((value.ln() - low) / (high - low)).clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
        shares[rung] = angle.cos();
        shares[rung + 1] = angle.sin();
    }
    shares
}

/// The engine's loops for what it is doing.
pub fn mix(sound: &EngineSound, engine: &Running) -> EngineMix {
    let homes: Vec<f32> = sound.layers.iter().map(|layer| layer.home_rpm).collect();
    let (lowest, highest) = sound.pitch_range;
    let pitch = |home: f32| (engine.rpm / home).clamp(lowest, highest);
    // How much of it is the overrun: the throttle shut, above idle, the
    // wheels turning the engine.
    let shut = 1.0
        - smoothstep(
            sound.overrun_throttle.0,
            sound.overrun_throttle.1,
            engine.throttle,
        );
    let above = smoothstep(sound.overrun_rpm.0, sound.overrun_rpm.1, engine.rpm);
    let overrun = shut * above * engine.coupled.clamp(0.0, 1.0);
    let angle = overrun * std::f32::consts::FRAC_PI_2;
    let load = engine.load.clamp(0.0, 1.0);
    let (quiet, loud) = sound.load_gain_db;
    let (dull, bright) = sound.load_cutoff_hz;
    EngineMix {
        layers: ladder(&homes, engine.rpm)
            .into_iter()
            .zip(&homes)
            .map(|(share, &home)| (share * angle.cos(), pitch(home)))
            .collect(),
        overrun: (angle.sin(), pitch(sound.overrun.home_rpm)),
        level: amp(quiet + (loud - quiet) * load),
        cutoff_hz: dull * (bright / dull).powf(load),
    }
}

/// What a worn engine's idle is multiplied by, pitch and gain, `phase`
/// turns of its wander on: nothing at roughness 0.
pub fn wobble(sound: &EngineSound, roughness: f32, phase: f32) -> (f32, f32) {
    let turn = phase * std::f32::consts::TAU;
    // Two wanders that do not repeat together, -1 to 1 and 0 to 1.
    let drift = 0.6 * turn.sin() + 0.4 * (2.7 * turn + 1.0).sin();
    let dip = 0.5 + 0.5 * (1.9 * turn + 2.0).sin();
    let roughness = roughness.clamp(0.0, 1.0);
    (
        1.0 + sound.wobble_pitch * roughness * drift,
        1.0 - sound.wobble_gain * roughness * dip,
    )
}

/// The starter's two loops for the speed it turns at: the strong one's
/// share, the weak one's, and the pitch of both.
pub fn starter(sound: &StarterSound, speed: f32) -> (f32, f32, f32) {
    let (weak, strong) = sound.weak_between;
    let angle = smoothstep(weak, strong, speed) * std::f32::consts::FRAC_PI_2;
    let span = (1.0 - sound.slowest).max(1e-3);
    let pitch = sound.slowest_pitch
        + (1.0 - sound.slowest_pitch) * ((speed - sound.slowest) / span).clamp(0.0, 1.0);
    (angle.sin(), angle.cos(), pitch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    fn sound() -> &'static EngineSound {
        &jeep_def().audio.as_ref().expect("the jeep sounds").engine
    }

    fn at(rpm: f32, throttle: f32, coupled: f32) -> EngineMix {
        mix(
            sound(),
            &Running {
                rpm,
                throttle,
                load: throttle,
                coupled,
            },
        )
    }

    /// At idle, 1,500, 2,500, 3,600 rpm and the limiter, on and off the
    /// throttle, in gear and out: the loops' shares sum to constant
    /// power and every pitch is within its range.
    #[test]
    fn the_layers_keep_constant_power_and_their_pitch_in_range() {
        let (lowest, highest) = sound().pitch_range;
        for rpm in [700.0, 1_500.0, 2_500.0, 3_600.0, 4_500.0] {
            for throttle in [0.0, 0.1, 1.0] {
                for coupled in [0.0, 1.0] {
                    let mix = at(rpm, throttle, coupled);
                    assert!(
                        (mix.power() - 1.0).abs() < 1e-4,
                        "{rpm} rpm, throttle {throttle}: {}",
                        mix.power()
                    );
                    for (_, pitch) in mix.layers.iter().chain([&mix.overrun]) {
                        assert!((lowest..=highest).contains(pitch), "{rpm} rpm: {pitch}");
                    }
                }
            }
        }
    }

    /// Which loops are heard where: the idle loop alone at idle, the
    /// overrun loop alone on a shut throttle at speed in gear and not at
    /// all out of gear, at idle or under throttle.
    #[test]
    fn each_loop_is_heard_where_it_belongs() {
        let idle = at(500.0, 0.05, 0.0);
        assert!((idle.layers[0].0 - 1.0).abs() < 1e-4);
        let lifted = at(2_500.0, 0.0, 1.0);
        assert!((lifted.overrun.0 - 1.0).abs() < 1e-4);
        assert!(lifted.layers.iter().all(|(share, _)| *share < 1e-4));
        assert_eq!(at(2_500.0, 0.0, 0.0).overrun.0, 0.0);
        assert_eq!(at(700.0, 0.0, 1.0).overrun.0, 0.0);
        assert_eq!(at(2_500.0, 1.0, 1.0).overrun.0, 0.0);
        let top = at(4_500.0, 1.0, 1.0);
        assert!((top.layers.last().unwrap().0 - 1.0).abs() < 1e-4);
        // Each layer is alone, at its own pitch, at its home.
        for (index, layer) in sound().layers.iter().enumerate() {
            let home = at(layer.home_rpm, 1.0, 1.0);
            assert!((home.layers[index].0 - 1.0).abs() < 1e-3, "{}", layer.sound);
            assert!((home.layers[index].1 - 1.0).abs() < 1e-3, "{}", layer.sound);
        }
    }

    /// Louder and brighter under load.
    #[test]
    fn load_raises_the_level_and_the_cutoff() {
        let (light, heavy) = (at(2_000.0, 0.3, 1.0), at(2_000.0, 1.0, 1.0));
        assert!(heavy.level > light.level);
        assert!(heavy.cutoff_hz > light.cutoff_hz);
        let (dull, bright) = sound().load_cutoff_hz;
        assert!((at(2_000.0, 0.0, 0.0).cutoff_hz - dull).abs() < 1.0);
        assert!((heavy.cutoff_hz - bright).abs() < 1.0);
    }

    /// A sweep of the engine's speed and of the throttle has no step: a
    /// change of 1 rpm, or of a thousandth of the throttle, moves no share
    /// and no pitch by more than a set amount.
    #[test]
    fn a_sweep_has_no_step() {
        const SHARE_STEP: f32 = 0.006;
        const PITCH_STEP: f32 = 0.003;
        const THROTTLE_STEP: f32 = 0.012;
        let near = |a: &EngineMix, b: &EngineMix, share: f32, pitch: f32, what: String| {
            let pairs = a
                .layers
                .iter()
                .chain([&a.overrun])
                .zip(b.layers.iter().chain([&b.overrun]));
            for (a, b) in pairs {
                assert!(
                    (a.0 - b.0).abs() <= share,
                    "{what}: share {} to {}",
                    a.0,
                    b.0
                );
                assert!(
                    (a.1 - b.1).abs() <= pitch,
                    "{what}: pitch {} to {}",
                    a.1,
                    b.1
                );
            }
            assert!((a.level / b.level - 1.0).abs() < 0.02, "{what}");
            assert!((a.cutoff_hz / b.cutoff_hz - 1.0).abs() < 0.03, "{what}");
        };
        for throttle in [0.0, 1.0] {
            let mut last = at(300.0, throttle, 1.0);
            for rpm in 301..=4_700 {
                let now = at(rpm as f32, throttle, 1.0);
                near(&last, &now, SHARE_STEP, PITCH_STEP, format!("{rpm} rpm"));
                last = now;
            }
        }
        for rpm in [700.0, 2_000.0, 4_500.0] {
            let mut last = at(rpm, 0.0, 1.0);
            for step in 1..=1_000 {
                let now = at(rpm, step as f32 / 1_000.0, 1.0);
                near(&last, &now, THROTTLE_STEP, 1e-6, format!("throttle {step}"));
                last = now;
            }
        }
    }

    /// The starter at speed 1.0, 0.7 and 0.55: which loop, what pitch.
    #[test]
    fn a_weak_battery_cranks_slower_and_lower() {
        let starter_sound = &jeep_def().audio.as_ref().unwrap().starter;
        let strong = starter(starter_sound, 1.0);
        assert_eq!((strong.0, strong.2), (1.0, 1.0));
        assert!(strong.1.abs() < 1e-6);
        let tired = starter(starter_sound, 0.7);
        assert!(tired.0 > 0.0 && tired.1 > 0.0, "both loops: {tired:?}");
        assert!((tired.0 * tired.0 + tired.1 * tired.1 - 1.0).abs() < 1e-4);
        assert!(tired.2 < 1.0 && tired.2 > starter_sound.slowest_pitch);
        let weak = starter(starter_sound, 0.55);
        assert!(weak.0.abs() < 1e-6);
        assert_eq!((weak.1, weak.2), (1.0, starter_sound.slowest_pitch));
        // The slowest it turns is where the wear says it only clicks.
        let click = jeep_def().wear.as_ref().unwrap().battery.click_below;
        assert_eq!(starter_sound.slowest, click);
    }

    /// A sound engine does not wander; a rough one does, both ways.
    #[test]
    fn roughness_wobbles_the_idle() {
        assert_eq!(wobble(sound(), 0.0, 0.37), (1.0, 1.0));
        let (mut low, mut high, mut quietest) = (f32::MAX, f32::MIN, f32::MAX);
        for step in 0..400 {
            let (pitch, gain) = wobble(sound(), 1.0, step as f32 / 40.0);
            low = low.min(pitch);
            high = high.max(pitch);
            quietest = quietest.min(gain);
            assert!(gain <= 1.0 && gain > 0.0);
        }
        assert!(low < 0.97 && high > 1.03, "{low} to {high}");
        assert!(quietest < 0.75);
    }
}
