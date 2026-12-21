/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Moves the weather on. For now the stage 04 behaviour: the default sky is
//! broken, drifting towards overcast over [`DEFAULT_DRIFT_HOURS`] of game
//! time; the keys `1` to `5` blend to a regime over [`KEY_BLEND_SECONDS`] of
//! real time and stop the drift.

use bevy::prelude::*;

use super::{WeatherPreset, WeatherState, WeatherSystems};
use crate::{core::time::WorldClock, input::Actions};

/// Game hours the default broken sky takes to close to overcast.
pub const DEFAULT_DRIFT_HOURS: f32 = 6.0;
/// Real seconds a regime key takes to blend.
pub const KEY_BLEND_SECONDS: f32 = 20.0;

/// A blend in progress.
#[derive(Clone, Copy, Debug)]
struct Transition {
    from: WeatherState,
    to: WeatherPreset,
    /// 0 to 1.
    progress: f32,
    /// Seconds (game seconds if `game_time`, otherwise real seconds).
    duration: f32,
    game_time: bool,
}

/// Where the weather is heading.
#[derive(Resource, Clone, Debug)]
pub struct WeatherBlend {
    transition: Transition,
}

impl Default for WeatherBlend {
    fn default() -> Self {
        Self {
            transition: Transition {
                from: WeatherPreset::Broken.state(),
                to: WeatherPreset::Overcast,
                progress: 0.0,
                duration: DEFAULT_DRIFT_HOURS * 3600.0,
                game_time: true,
            },
        }
    }
}

impl WeatherBlend {
    /// Starts a blend from `now` to `preset` over real seconds.
    pub fn blend_to(&mut self, now: &WeatherState, preset: WeatherPreset, seconds: f32) {
        self.transition = Transition {
            from: *now,
            to: preset,
            progress: 0.0,
            duration: seconds.max(1e-3),
            game_time: false,
        };
    }

    /// Jumps to `preset` and stays there (captures).
    pub fn hold(&mut self, state: &mut WeatherState, preset: WeatherPreset) {
        *state = preset.state();
        self.transition = Transition {
            from: *state,
            to: preset,
            progress: 1.0,
            duration: 1.0,
            game_time: false,
        };
    }

    /// The regime being blended to and how far the blend is.
    pub fn target(&self) -> (WeatherPreset, f32) {
        (self.transition.to, self.transition.progress)
    }

    fn advance(&mut self, real_seconds: f32, game_seconds: f32) -> WeatherState {
        let t = &mut self.transition;
        let dt = if t.game_time {
            game_seconds
        } else {
            real_seconds
        };
        t.progress = (t.progress + dt / t.duration).clamp(0.0, 1.0);
        let eased = t.progress * t.progress * (3.0 - 2.0 * t.progress);
        t.from.lerp(&t.to.state(), eased)
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<WeatherBlend>().add_systems(
        Update,
        (select_preset, advance)
            .chain()
            .in_set(WeatherSystems::Simulate),
    );
}

fn select_preset(actions: Res<Actions>, state: Res<WeatherState>, mut blend: ResMut<WeatherBlend>) {
    if let Some(preset) = actions
        .weather_preset
        .and_then(|index| WeatherPreset::ALL.get(index))
    {
        blend.blend_to(&state, *preset, KEY_BLEND_SECONDS);
        info!("weather: blending to {preset}");
    }
}

/// Moves the blend on. Game time comes from the clock, so scrubbing or
/// fast-forwarding the day also moves the default drift; backwards scrubs
/// and day jumps do not.
fn advance(
    time: Res<Time>,
    clock: Res<WorldClock>,
    mut last_day: Local<Option<f64>>,
    mut blend: ResMut<WeatherBlend>,
    mut state: ResMut<WeatherState>,
) {
    let day = clock.julian_day();
    let game_seconds = last_day
        .replace(day)
        .map_or(0.0, |last| ((day - last) * 86_400.0).clamp(0.0, 3600.0))
        as f32;
    let next = blend.advance(time.delta_secs(), game_seconds);
    state.set_if_neq(next.sanitized());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_drifts_to_overcast_on_game_time() {
        let mut blend = WeatherBlend::default();
        let broken = WeatherPreset::Broken.state();
        // Real time alone does not move the default drift.
        assert_eq!(blend.advance(100.0, 0.0), broken);
        let half = blend.advance(0.0, DEFAULT_DRIFT_HOURS * 1800.0).cloud_cover;
        let overcast = WeatherPreset::Overcast.state().cloud_cover;
        assert!(half > broken.cloud_cover && half < overcast);
        let end = blend.advance(0.0, DEFAULT_DRIFT_HOURS * 1800.0);
        assert_eq!(blend.target(), (WeatherPreset::Overcast, 1.0));
        assert!((end.cloud_cover - overcast).abs() < 1e-6);
    }

    #[test]
    fn key_blend_is_smooth() {
        let mut blend = WeatherBlend::default();
        let start = WeatherPreset::Broken.state();
        blend.blend_to(&start, WeatherPreset::Clear, KEY_BLEND_SECONDS);
        let mut previous = start.cloud_cover;
        let frames = (KEY_BLEND_SECONDS * 60.0) as usize;
        let mut last = start;
        for _ in 0..frames {
            last = blend.advance(1.0 / 60.0, 0.0);
            let step = (last.cloud_cover - previous).abs();
            assert!(step < 0.002, "cover step {step}");
            previous = last.cloud_cover;
        }
        assert!((last.cloud_cover - WeatherPreset::Clear.state().cloud_cover).abs() < 1e-3);
    }
}
