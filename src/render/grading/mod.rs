/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Colour grading and lens effects on the [`MainCamera`], from
//! `settings.grading` (`docs/art-direction.md`: muted, slightly cool,
//! gentle; nothing that reads as an effect).
//!
//! - Tone curve: AgX (set in `camera`).
//! - Saturation, contrast and white balance: Bevy's [`ColorGrading`]. The
//!   night look (mesopic vision) is folded in from the sky's illuminance.
//! - Vignette: Bevy's [`Vignette`], in scene light before the tone curve,
//!   like a lens's fall-off.
//! - Film grain: our own pass after the tone curve ([`grain`]).

mod grain;

use bevy::{post_process::effect_stack::Vignette, prelude::*, render::view::ColorGrading};

use super::MainCamera;
use crate::{
    core::{GradingSettings, GraphicsSettings, Settings},
    sky::{LampLight, SkyState, SkySystems, ground_illuminance, mesopic},
};
pub use grain::FilmGrain;

/// Mesopic vision at night: the eye loses colour as the rods take over.
/// Saturation multiplier at full mesopic. There is no blue shift: rods see
/// no hue, and a blue night is a film convention (docs/art-direction.md).
const MESOPIC_SATURATION: f32 = 0.45;

pub(super) fn build(app: &mut App) {
    app.add_systems(Update, apply_grading.after(SkySystems::Apply));
    grain::build(app);
}

/// The camera's grading for the settings at a mesopic level (0 day, 1 night).
/// Brightness is an exposure offset in stops on top of the sky's exposure.
fn color_grading(settings: &GradingSettings, brightness: f32, night: f32) -> ColorGrading {
    let mut grading = ColorGrading::default();
    grading.global.exposure = brightness.clamp(-1.0, 1.0);
    grading.global.temperature = settings.temperature;
    grading.global.post_saturation = 1.0 + (MESOPIC_SATURATION - 1.0) * night;
    for section in [
        &mut grading.shadows,
        &mut grading.midtones,
        &mut grading.highlights,
    ] {
        section.saturation = settings.saturation;
        section.contrast = settings.contrast;
    }
    grading
}

/// A gentle lens fall-off: `strength` is the darkening in the corners.
fn vignette(strength: f32) -> Vignette {
    // With radius 1 and smoothness 1 the corners keep 1 − intensity / 2.
    Vignette {
        intensity: (2.0 * strength).clamp(0.0, 1.0),
        radius: 1.0,
        smoothness: 1.0,
        ..default()
    }
}

fn apply_grading(
    mut commands: Commands,
    settings: Res<Settings>,
    sky: Res<SkyState>,
    lamps: Res<LampLight>,
    frames: Res<bevy::diagnostic::FrameCount>,
    mut cameras: Query<(Entity, &mut ColorGrading), With<MainCamera>>,
) {
    let grading = &settings.grading;
    let GraphicsSettings {
        film_grain,
        vignette: lens_vignette,
        brightness,
        ..
    } = settings.graphics;
    // By lamplight the eye sees colour again.
    let night = mesopic(ground_illuminance(&sky) + lamps.lux.max(0.0));
    for (entity, mut current) in &mut cameras {
        let wanted = color_grading(grading, brightness, night);
        if *current != wanted {
            *current = wanted;
        }
        let mut camera = commands.entity(entity);
        if lens_vignette && grading.vignette_strength > 0.0 {
            camera.insert(vignette(grading.vignette_strength));
        } else {
            camera.remove::<Vignette>();
        }
        if film_grain && grading.grain_strength > 0.0 {
            camera.insert(FilmGrain {
                strength: grading.grain_strength.min(0.1),
                frame: frames.0,
            });
        } else {
            camera.remove::<FilmGrain>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_settings_leave_the_image_alone() {
        let neutral = GradingSettings {
            saturation: 1.0,
            temperature: 0.0,
            contrast: 1.0,
            ..default()
        };
        assert_eq!(color_grading(&neutral, 0.0, 0.0), ColorGrading::default());
    }

    #[test]
    fn vignette_corner_darkening() {
        assert_eq!(vignette(0.15).intensity, 0.3);
        assert_eq!(vignette(2.0).intensity, 1.0);
    }
}
