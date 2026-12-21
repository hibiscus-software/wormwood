/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The selector options: what each shows and how its arrows step it.

use bevy::{
    prelude::*,
    window::{Monitor, PrimaryMonitor},
};

use crate::{
    core::{DisplayMode, FlashLevel, GraphicsQuality, QualityLevels, Settings},
    render::scale::MIN_RENDER_SCALE,
};

/// Field of view range and step, degrees.
const FOV: (f32, f32, f32) = (60.0, 110.0, 5.0);
/// Render scale range and step.
const RENDER_SCALE: (f32, f32, f32) = (MIN_RENDER_SCALE, 1.0, 0.05);
/// Brightness range and step, stops.
const BRIGHTNESS: (f32, f32, f32) = (-1.0, 1.0, 0.1);
/// Volume range and step (perceptual, 0 to 1).
const VOLUME: (f32, f32, f32) = (0.0, 1.0, 0.05);
/// Mouse sensitivity range and step.
const SENSITIVITY: (f32, f32, f32) = (0.2, 3.0, 0.1);
/// Smallest resolution offered.
const MIN_RESOLUTION: UVec2 = UVec2::new(1280, 720);
/// Offered when the monitor does not list its modes.
const FALLBACK_RESOLUTIONS: [UVec2; 5] = [
    UVec2::new(1280, 720),
    UVec2::new(1600, 900),
    UVec2::new(1920, 1080),
    UVec2::new(2560, 1440),
    UVec2::new(3840, 2160),
];

/// One selector in the settings menu.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    DisplayMode,
    Resolution,
    Vsync,
    Fov,
    Preset,
    Textures,
    Shadows,
    Grass,
    Fog,
    Clouds,
    Weather,
    Taa,
    Bloom,
    FilmGrain,
    Vignette,
    LightningFlashes,
    RenderScale,
    Brightness,
    MasterVolume,
    AmbienceVolume,
    WeatherVolume,
    EffectsVolume,
    Sensitivity,
    InvertY,
}

/// Resolutions the primary monitor offers, smallest first.
#[derive(Resource, Default, Debug)]
pub struct Resolutions(pub Vec<UVec2>);

impl Resolutions {
    pub fn from_monitor(monitor: Option<&Monitor>) -> Self {
        let mut sizes: Vec<UVec2> = monitor
            .map(|m| {
                m.video_modes
                    .iter()
                    .map(|mode| mode.physical_size)
                    .filter(|size| size.cmpge(MIN_RESOLUTION).all())
                    .collect()
            })
            .unwrap_or_default();
        if sizes.is_empty() {
            sizes = FALLBACK_RESOLUTIONS.to_vec();
        }
        sizes.sort_by_key(|size| (size.x * size.y, size.x));
        sizes.dedup();
        Self(sizes)
    }
}

/// Fills [`Resolutions`] when the settings screen opens.
pub(super) fn list_resolutions(
    mut commands: Commands,
    monitors: Query<&Monitor, With<PrimaryMonitor>>,
) {
    commands.insert_resource(Resolutions::from_monitor(monitors.single().ok()));
}

impl Choice {
    pub fn label(self) -> &'static str {
        match self {
            Self::DisplayMode => "Display mode",
            Self::Resolution => "Resolution",
            Self::Vsync => "Vsync",
            Self::Fov => "Field of view",
            Self::Preset => "Preset",
            Self::Textures => "Textures",
            Self::Shadows => "Shadows",
            Self::Grass => "Grass",
            Self::Fog => "Fog and sky",
            Self::Clouds => "Clouds",
            Self::Weather => "Rain",
            Self::Taa => "Temporal AA",
            Self::Bloom => "Bloom",
            Self::FilmGrain => "Film grain",
            Self::Vignette => "Vignette",
            Self::LightningFlashes => "Lightning flashes",
            Self::RenderScale => "Render scale",
            Self::Brightness => "Brightness",
            Self::MasterVolume => "Master",
            Self::AmbienceVolume => "Ambience",
            Self::WeatherVolume => "Weather",
            Self::EffectsVolume => "Effects",
            Self::Sensitivity => "Sensitivity",
            Self::InvertY => "Invert Y",
        }
    }

    /// The shown value (upper-cased by the caller).
    pub fn value(self, s: &Settings) -> String {
        let on_off = |on: bool| if on { "On" } else { "Off" }.to_string();
        match self {
            Self::DisplayMode => format!("{:?}", s.video.display_mode),
            Self::Resolution if s.video.display_mode == DisplayMode::Borderless => "Desktop".into(),
            Self::Resolution => format!("{} x {}", s.video.resolution.x, s.video.resolution.y),
            Self::Vsync => on_off(s.video.vsync),
            Self::Fov => format!("{:.0}°", s.video.fov_degrees),
            Self::Preset => s
                .graphics
                .quality
                .preset()
                .map_or("Custom".into(), |tier| tier.to_string()),
            Self::Textures => s.graphics.quality.textures.to_string(),
            Self::Shadows => s.graphics.quality.shadows.to_string(),
            Self::Grass => s.graphics.quality.grass.to_string(),
            Self::Fog => s.graphics.quality.fog.to_string(),
            Self::Clouds => s.graphics.quality.clouds.to_string(),
            Self::Weather => s.graphics.quality.weather.to_string(),
            Self::Taa => on_off(s.graphics.taa),
            Self::Bloom => on_off(s.graphics.bloom),
            Self::FilmGrain => on_off(s.graphics.film_grain),
            Self::Vignette => on_off(s.graphics.vignette),
            Self::LightningFlashes => s.graphics.lightning_flashes.label().into(),
            Self::RenderScale => format!("{:.0}%", s.graphics.render_scale * 100.0),
            // 0 to 100 with the default exposure at 50.
            Self::Brightness => format!("{:.0}", 50.0 + s.graphics.brightness * 50.0),
            Self::MasterVolume => percent(s.audio.master),
            Self::AmbienceVolume => percent(s.audio.ambience),
            Self::WeatherVolume => percent(s.audio.weather),
            Self::EffectsVolume => percent(s.audio.effects),
            Self::Sensitivity => format!("{:.1}", s.controls.mouse_sensitivity),
            Self::InvertY => on_off(s.controls.invert_y),
        }
    }

    /// Borderless always runs at the desktop resolution.
    pub fn enabled(self, s: &Settings) -> bool {
        !(self == Self::Resolution && s.video.display_mode == DisplayMode::Borderless)
    }

    /// Steps the option one value back (`-1`) or on (`1`).
    pub fn step(self, s: &mut Settings, delta: i32, resolutions: &[UVec2]) {
        let quality = &mut s.graphics.quality;
        match self {
            Self::DisplayMode => {
                s.video.display_mode = cycle(
                    &[
                        DisplayMode::Fullscreen,
                        DisplayMode::Borderless,
                        DisplayMode::Windowed,
                    ],
                    s.video.display_mode,
                    delta,
                );
            }
            Self::Resolution => {
                s.video.resolution = step_resolution(resolutions, s.video.resolution, delta);
            }
            Self::Vsync => s.video.vsync = !s.video.vsync,
            Self::Fov => s.video.fov_degrees = step_number(s.video.fov_degrees, delta, FOV),
            Self::Preset => *quality = step_preset(*quality, delta),
            Self::Textures => quality.textures = cycle_tier(quality.textures, delta),
            Self::Shadows => quality.shadows = cycle_tier(quality.shadows, delta),
            Self::Grass => quality.grass = cycle_tier(quality.grass, delta),
            Self::Fog => quality.fog = cycle_tier(quality.fog, delta),
            Self::Clouds => quality.clouds = cycle_tier(quality.clouds, delta),
            Self::Weather => quality.weather = cycle_tier(quality.weather, delta),
            Self::Taa => s.graphics.taa = !s.graphics.taa,
            Self::Bloom => s.graphics.bloom = !s.graphics.bloom,
            Self::FilmGrain => s.graphics.film_grain = !s.graphics.film_grain,
            Self::Vignette => s.graphics.vignette = !s.graphics.vignette,
            Self::LightningFlashes => {
                let all = FlashLevel::ALL;
                let at = all
                    .iter()
                    .position(|level| *level == s.graphics.lightning_flashes)
                    .unwrap_or(0) as i32;
                s.graphics.lightning_flashes =
                    all[(at + delta).rem_euclid(all.len() as i32) as usize];
            }
            Self::RenderScale => {
                s.graphics.render_scale = step_number(s.graphics.render_scale, delta, RENDER_SCALE);
            }
            Self::Brightness => {
                s.graphics.brightness = step_number(s.graphics.brightness, delta, BRIGHTNESS);
            }
            Self::MasterVolume => s.audio.master = step_number(s.audio.master, delta, VOLUME),
            Self::AmbienceVolume => {
                s.audio.ambience = step_number(s.audio.ambience, delta, VOLUME);
            }
            Self::WeatherVolume => s.audio.weather = step_number(s.audio.weather, delta, VOLUME),
            Self::EffectsVolume => s.audio.effects = step_number(s.audio.effects, delta, VOLUME),
            Self::Sensitivity => {
                s.controls.mouse_sensitivity =
                    step_number(s.controls.mouse_sensitivity, delta, SENSITIVITY);
            }
            Self::InvertY => s.controls.invert_y = !s.controls.invert_y,
        }
    }
}

fn percent(level: f32) -> String {
    format!("{:.0}%", level * 100.0)
}

/// The next value in `list`, wrapping around.
fn cycle<T: Copy + PartialEq>(list: &[T], current: T, delta: i32) -> T {
    let index = list.iter().position(|&v| v == current).unwrap_or(0) as i32;
    list[(index + delta).rem_euclid(list.len() as i32) as usize]
}

fn cycle_tier(tier: GraphicsQuality, delta: i32) -> GraphicsQuality {
    cycle(&GraphicsQuality::ALL, tier, delta)
}

/// Presets wrap from Ultra to Low; a custom mix sits after Ultra.
fn step_preset(levels: QualityLevels, delta: i32) -> QualityLevels {
    let tier = match levels.preset() {
        Some(tier) => cycle_tier(tier, delta),
        None if delta > 0 => GraphicsQuality::Low,
        None => GraphicsQuality::Ultra,
    };
    QualityLevels::uniform(tier)
}

/// Steps a number on its grid, clamped to its range.
fn step_number(value: f32, delta: i32, (min, max, step): (f32, f32, f32)) -> f32 {
    let index = ((value - min) / step).round() + delta as f32;
    (min + index * step).clamp(min, max)
}

/// The next offered resolution; from one not on the list, the nearest.
fn step_resolution(list: &[UVec2], current: UVec2, delta: i32) -> UVec2 {
    if list.is_empty() {
        return current;
    }
    let area = |size: UVec2| size.x as i64 * size.y as i64;
    match list.iter().position(|&size| size == current) {
        Some(index) => list[(index as i32 + delta).clamp(0, list.len() as i32 - 1) as usize],
        None => *list
            .iter()
            .min_by_key(|&&size| (area(size) - area(current)).abs())
            .unwrap_or(&current),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_step_on_their_grid() {
        assert_eq!(step_number(75.0, 1, FOV), 80.0);
        assert_eq!(step_number(110.0, 1, FOV), 110.0);
        assert_eq!(step_number(1.0, 1, RENDER_SCALE), 1.0);
        assert!((step_number(1.0, -1, RENDER_SCALE) - 0.95).abs() < 1e-6);
        assert!((step_number(0.0, -3, BRIGHTNESS) + 0.3).abs() < 1e-6);
    }

    #[test]
    fn presets_and_custom() {
        let custom = QualityLevels {
            grass: GraphicsQuality::Low,
            ..default()
        };
        assert_eq!(step_preset(custom, 1).preset(), Some(GraphicsQuality::Low));
        assert_eq!(
            step_preset(QualityLevels::uniform(GraphicsQuality::Ultra), 1).preset(),
            Some(GraphicsQuality::Low)
        );
    }

    #[test]
    fn resolutions_clamp_and_snap() {
        let list = FALLBACK_RESOLUTIONS;
        assert_eq!(step_resolution(&list, list[0], -1), list[0]);
        assert_eq!(step_resolution(&list, list[1], 1), list[2]);
        // 1700 x 950 is nearest 1600 x 900.
        assert_eq!(step_resolution(&list, UVec2::new(1700, 950), 1), list[1]);
    }

    #[test]
    fn every_option_changes_and_comes_back() {
        let list = FALLBACK_RESOLUTIONS;
        for choice in [
            Choice::DisplayMode,
            Choice::Vsync,
            Choice::Fov,
            Choice::Textures,
            Choice::Taa,
            Choice::RenderScale,
            Choice::Brightness,
            Choice::MasterVolume,
            Choice::WeatherVolume,
            Choice::Sensitivity,
            Choice::InvertY,
        ] {
            let mut s = Settings::default();
            // Step down where the default sits at the top of its range.
            let delta = if matches!(choice, Choice::RenderScale | Choice::WeatherVolume) {
                -1
            } else {
                1
            };
            choice.step(&mut s, delta, &list);
            assert_ne!(s, Settings::default(), "{choice:?}");
            if choice != Choice::DisplayMode {
                choice.step(&mut s, -delta, &list);
                assert_eq!(s, Settings::default(), "{choice:?}");
            }
        }
    }
}
