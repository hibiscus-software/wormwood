/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weather: the presets, the blend between them, the weather map, the cloud
//! drift with the wind aloft, and the fog that goes with each sky.
//!
//! [`WeatherState`] holds the current blend. The default sky is broken,
//! drifting towards overcast over [`DEFAULT_DRIFT_HOURS`] of game time; the
//! keys `1` to `5` blend to a preset over [`KEY_BLEND_SECONDS`] of real
//! time and stop the drift.

pub mod map;
pub mod presets;

use bevy::prelude::*;

use super::super::fog::{FogLayer, FogState, FogSystems};
use crate::{
    core::time::WorldClock,
    input::Actions,
    world::wind::{Wind, WindSystems},
};
pub use presets::{Weather, WeatherPreset};

/// Game hours the default broken sky takes to close to overcast.
pub const DEFAULT_DRIFT_HOURS: f32 = 6.0;
/// Real seconds a preset key takes to blend to its sky.
pub const KEY_BLEND_SECONDS: f32 = 20.0;
/// World metres per repeat of the shape and detail noise volumes.
pub const SHAPE_TILE_METRES: f32 = 6_400.0;
pub const DETAIL_TILE_METRES: f32 = 640.0;
/// The shape noise drifts this much faster than the weather map, and the
/// detail noise faster still, so clouds change shape as they move.
const SHAPE_SPEEDUP: f32 = 1.12;
const DETAIL_SPEEDUP: f32 = 1.3;
/// The detail noise rises through the layer, m/s (convective boil).
const DETAIL_RISE: f32 = 0.6;
/// Wind aloft from the 2 m wind: power law with this exponent (rough,
/// neutral boundary layer)...
const WIND_PROFILE_EXPONENT: f32 = 0.2;
/// ...from this reference height, metres...
const WIND_REFERENCE_HEIGHT: f32 = 2.0;
/// ...veered clockwise by this angle (Ekman turning, northern hemisphere).
const WIND_VEER_DEGREES: f32 = 25.0;
/// Scale height of the standing mist of low overcast, metres.
const STANDING_MIST_HEIGHT: f32 = 80.0;

/// A blend in progress.
#[derive(Clone, Copy, Debug)]
struct Transition {
    from: Weather,
    to: WeatherPreset,
    /// 0 to 1.
    progress: f32,
    /// Seconds (game seconds if `game_time`, otherwise real seconds).
    duration: f32,
    game_time: bool,
}

/// The weather now.
#[derive(Resource, Clone, Debug)]
pub struct WeatherState {
    pub current: Weather,
    transition: Transition,
}

impl Default for WeatherState {
    fn default() -> Self {
        let broken = WeatherPreset::Broken.weather();
        Self {
            current: broken,
            transition: Transition {
                from: broken,
                to: WeatherPreset::Overcast,
                progress: 0.0,
                duration: DEFAULT_DRIFT_HOURS * 3600.0,
                game_time: true,
            },
        }
    }
}

impl WeatherState {
    /// Starts a blend from the current sky to `preset` over real seconds.
    pub fn blend_to(&mut self, preset: WeatherPreset, seconds: f32) {
        self.transition = Transition {
            from: self.current,
            to: preset,
            progress: 0.0,
            duration: seconds.max(1e-3),
            game_time: false,
        };
    }

    /// Jumps to `preset` and stays there (captures).
    pub fn hold(&mut self, preset: WeatherPreset) {
        self.current = preset.weather();
        self.transition = Transition {
            from: self.current,
            to: preset,
            progress: 1.0,
            duration: 1.0,
            game_time: false,
        };
    }

    /// The preset being blended to and how far the blend is.
    pub fn target(&self) -> (WeatherPreset, f32) {
        (self.transition.to, self.transition.progress)
    }

    fn advance(&mut self, real_seconds: f32, game_seconds: f32) {
        let t = &mut self.transition;
        let dt = if t.game_time {
            game_seconds
        } else {
            real_seconds
        };
        t.progress = (t.progress + dt / t.duration).clamp(0.0, 1.0);
        let eased = t.progress * t.progress * (3.0 - 2.0 * t.progress);
        self.current = t.from.lerp(&t.to.weather(), eased);
    }
}

/// How far the cloud mass and its noise have drifted, metres, now and last
/// frame. Each offset wraps by its own texture's tile, so nothing jumps.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct CloudDrift {
    /// The cloud mass (weather map), XZ.
    pub weather: Vec2,
    pub previous_weather: Vec2,
    /// Shape noise, XZ.
    pub shape: Vec2,
    /// Detail noise, XYZ (it also rises).
    pub detail: Vec3,
    /// Wind velocity at the layer, m/s, XZ.
    pub velocity: Vec2,
}

/// The weather map texture.
#[derive(Resource, Clone, Debug)]
pub struct WeatherMap(#[expect(dead_code, reason = "sampled by the ray march")] pub Handle<Image>);

/// Weather systems: after the wind, before the fog is applied.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WeatherSystems;

pub(in crate::sky::clouds) fn build(app: &mut App) {
    app.init_resource::<WeatherState>()
        .init_resource::<CloudDrift>()
        .add_systems(Startup, make_map)
        .configure_sets(
            Update,
            WeatherSystems
                .after(WindSystems)
                .after(FogSystems::Drive)
                .before(FogSystems::Apply),
        )
        .add_systems(
            Update,
            (select_preset, advance, drift, override_fog)
                .chain()
                .in_set(WeatherSystems),
        );
}

fn make_map(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let started = std::time::Instant::now();
    let image = map::weather_map(map::MAP_SIZE, 0x5c1d);
    commands.insert_resource(WeatherMap(images.add(image)));
    info!(
        "weather map {0}x{0} made in {1:.0} ms",
        map::MAP_SIZE,
        started.elapsed().as_secs_f64() * 1000.0
    );
}

fn select_preset(actions: Res<Actions>, mut weather: ResMut<WeatherState>) {
    if let Some(preset) = actions
        .weather_preset
        .and_then(|index| WeatherPreset::ALL.get(index))
    {
        weather.blend_to(*preset, KEY_BLEND_SECONDS);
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
    mut weather: ResMut<WeatherState>,
) {
    let day = clock.julian_day();
    let game_seconds = last_day
        .replace(day)
        .map_or(0.0, |last| ((day - last) * 86_400.0).clamp(0.0, 3600.0))
        as f32;
    weather.advance(time.delta_secs(), game_seconds);
}

/// Wind velocity at a height above the ground, from the 2 m wind.
pub fn wind_aloft(wind: &Wind, height: f32) -> Vec2 {
    let factor =
        (height.max(WIND_REFERENCE_HEIGHT) / WIND_REFERENCE_HEIGHT).powf(WIND_PROFILE_EXPONENT);
    // Rotating the XZ vector by +θ turns its compass bearing clockwise.
    Vec2::from_angle(WIND_VEER_DEGREES.to_radians()).rotate(wind.velocity() * factor)
}

fn wrap(value: Vec2, tile: f32) -> Vec2 {
    value - (value / tile).floor() * tile
}

fn drift(
    time: Res<Time>,
    wind: Res<Wind>,
    weather: Res<WeatherState>,
    mut drift: ResMut<CloudDrift>,
) {
    let dt = time.delta_secs();
    let velocity = wind_aloft(&wind, weather.current.mid_height());
    drift.velocity = velocity;
    let next = drift.weather + velocity * dt;
    let wrapped = wrap(next, map::MAP_TILE_METRES);
    // The previous offset wraps by the same whole tiles, so the frame's
    // motion survives the wrap.
    drift.previous_weather = drift.weather + (wrapped - next);
    drift.weather = wrapped;
    drift.shape = wrap(
        drift.shape + velocity * SHAPE_SPEEDUP * dt,
        SHAPE_TILE_METRES,
    );
    let detail = drift.detail.xz() + velocity * DETAIL_SPEEDUP * dt;
    let rise = (drift.detail.y + DETAIL_RISE * dt).rem_euclid(DETAIL_TILE_METRES);
    let detail = wrap(detail, DETAIL_TILE_METRES);
    drift.detail = Vec3::new(detail.x, rise, detail.y);
}

/// The fog that goes with the sky: radiation mist scaled down under cloud
/// (clouds stop the night-time cooling that forms it), haze from the air
/// mass, and the standing mist of low overcast.
fn override_fog(weather: Res<WeatherState>, mut fog: ResMut<FogState>) {
    let w = &weather.current;
    let radiation = fog.mist.extinction * w.mist.max(0.0);
    let standing = w.standing_mist.max(0.0);
    let mist_extinction = radiation + standing;
    let mist_height = if mist_extinction > 0.0 {
        (radiation * fog.mist.scale_height + standing * STANDING_MIST_HEIGHT) / mist_extinction
    } else {
        fog.mist.scale_height
    };
    let next = FogState {
        mist: FogLayer {
            extinction: mist_extinction,
            scale_height: mist_height,
        },
        haze: FogLayer {
            extinction: fog.haze.extinction * w.haze.max(0.0),
            scale_height: fog.haze.scale_height * w.haze_height.max(0.1),
        },
        ..fog.clone()
    };
    fog.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::WindSettings;

    #[test]
    fn default_drifts_to_overcast_on_game_time() {
        let mut state = WeatherState::default();
        assert_eq!(state.current, WeatherPreset::Broken.weather());
        // Real time alone does not move the default drift.
        state.advance(100.0, 0.0);
        assert_eq!(state.current, WeatherPreset::Broken.weather());
        state.advance(0.0, DEFAULT_DRIFT_HOURS * 1800.0);
        let half = state.current.cover;
        let (broken, overcast) = (
            WeatherPreset::Broken.weather().cover,
            WeatherPreset::Overcast.weather().cover,
        );
        assert!(half > broken && half < overcast);
        state.advance(0.0, DEFAULT_DRIFT_HOURS * 1800.0);
        assert_eq!(state.target(), (WeatherPreset::Overcast, 1.0));
        assert!((state.current.cover - overcast).abs() < 1e-6);
    }

    #[test]
    fn key_blend_is_smooth() {
        let mut state = WeatherState::default();
        state.blend_to(WeatherPreset::Clear, KEY_BLEND_SECONDS);
        let mut previous = state.current.cover;
        let frames = (KEY_BLEND_SECONDS * 60.0) as usize;
        for _ in 0..frames {
            state.advance(1.0 / 60.0, 0.0);
            let step = (state.current.cover - previous).abs();
            assert!(step < 0.002, "cover step {step}");
            previous = state.current.cover;
        }
        assert!((state.current.cover - WeatherPreset::Clear.weather().cover).abs() < 1e-3);
    }

    #[test]
    fn wind_aloft_is_faster_and_veered() {
        let wind = Wind::from_settings(&WindSettings {
            from_degrees: 270.0,
            speed: 3.0,
            gustiness: 0.0,
        });
        let aloft = wind_aloft(&wind, 1000.0);
        assert!((aloft.length() / 3.0 - 500f32.powf(0.2)).abs() < 1e-3);
        // A westerly blows east (+X); veered clockwise it gains a southward
        // (+Z) part.
        assert!(aloft.x > 0.0 && aloft.y > 0.0, "{aloft}");
        let angle = aloft.y.atan2(aloft.x).to_degrees();
        assert!((angle - WIND_VEER_DEGREES).abs() < 1e-3, "{angle}");
    }
}
