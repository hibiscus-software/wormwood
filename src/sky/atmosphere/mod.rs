/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Bevy's procedural atmosphere (Hillaire 2020) with Earth parameters, and
//! its per-camera settings by quality tier.

pub mod twilight;

use bevy::{
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight,
        atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm},
    },
    pbr::{AtmosphereMode, AtmosphereSettings},
    prelude::*,
};

use crate::{core::GraphicsQuality, render::MainCamera};

/// Earth radius used by the atmosphere, metres.
pub const EARTH_RADIUS: f32 = 6_360_000.0;
/// Ground albedo seen by the atmosphere (multiple scattering off the ground).
const GROUND_ALBEDO: Vec3 = Vec3::splat(0.2);
/// Furthest distance at which aerial perspective is evaluated. The world is
/// 512 m across; anything further is sky. Keeping this short spends the
/// aerial-view LUT's depth slices where there is geometry.
const AERIAL_VIEW_MAX_DISTANCE: f32 = 4_000.0;

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, spawn_atmosphere)
        .add_observer(configure_camera)
        .add_systems(
            Update,
            apply_quality.run_if(resource_changed::<GraphicsQuality>),
        );
}

/// Earth's atmosphere after Hillaire 2020.
///
/// Bevy 0.20.1's `ScatteringMedium::earth` swaps the Mie absorption and
/// scattering coefficients relative to the paper; this uses the paper's
/// values (Mie scattering 3.996e-6 /m, extinction 4.44e-6 /m) with the
/// engine's falloff profiles. See `docs/decisions/0005-sky.md`.
fn earth_medium() -> ScatteringMedium {
    ScatteringMedium::new(
        256,
        256,
        [
            ScatteringTerm {
                absorption: Vec3::ZERO,
                scattering: Vec3::new(5.802e-6, 13.558e-6, 33.100e-6),
                falloff: Falloff::Exponential { scale: 8.0 / 60.0 },
                phase: PhaseFunction::Rayleigh,
            },
            ScatteringTerm {
                absorption: Vec3::splat(0.444e-6),
                scattering: Vec3::splat(3.996e-6),
                falloff: Falloff::Exponential { scale: 1.2 / 60.0 },
                phase: PhaseFunction::Mie { asymmetry: 0.8 },
            },
            ScatteringTerm {
                absorption: Vec3::new(0.650e-6, 1.881e-6, 0.085e-6),
                scattering: Vec3::ZERO,
                falloff: Falloff::Tent {
                    center: 0.75,
                    width: 0.3,
                },
                phase: PhaseFunction::Isotropic,
            },
        ],
    )
    .with_label("wormwood_earth_atmosphere")
}

fn spawn_atmosphere(mut commands: Commands, mut media: ResMut<Assets<ScatteringMedium>>) {
    let mut atmosphere = Atmosphere::earth(media.add(earth_medium()));
    atmosphere.ground_albedo = GROUND_ALBEDO;
    commands.spawn((
        Name::new("Atmosphere"),
        atmosphere,
        // Planet centre below the origin: the terrain sits on the surface.
        Transform::from_xyz(0.0, -EARTH_RADIUS, 0.0),
    ));
}

/// Atmosphere quality per tier.
fn settings_for(quality: GraphicsQuality) -> (AtmosphereSettings, AtmosphereEnvironmentMapLight) {
    let base = AtmosphereSettings {
        aerial_view_lut_max_distance: AERIAL_VIEW_MAX_DISTANCE,
        ..default()
    };
    let (settings, env_size) = match quality {
        GraphicsQuality::Low => (
            AtmosphereSettings {
                transmittance_lut_size: UVec2::new(128, 64),
                transmittance_lut_samples: 20,
                multiscattering_lut_dirs: 32,
                multiscattering_lut_samples: 12,
                sky_view_lut_size: UVec2::new(256, 128),
                sky_view_lut_samples: 10,
                aerial_view_lut_size: UVec3::new(16, 16, 16),
                aerial_view_lut_samples: 6,
                ..base
            },
            64,
        ),
        GraphicsQuality::Medium => (base, 128),
        GraphicsQuality::High => (
            AtmosphereSettings {
                transmittance_lut_size: UVec2::new(512, 256),
                transmittance_lut_samples: 60,
                multiscattering_lut_samples: 30,
                sky_view_lut_size: UVec2::new(512, 256),
                sky_view_lut_samples: 24,
                aerial_view_lut_size: UVec3::new(48, 48, 32),
                aerial_view_lut_samples: 16,
                ..base
            },
            256,
        ),
        GraphicsQuality::Ultra => (
            AtmosphereSettings {
                transmittance_lut_size: UVec2::new(512, 256),
                transmittance_lut_samples: 80,
                multiscattering_lut_samples: 40,
                sky_view_lut_size: UVec2::new(512, 256),
                sky_view_lut_samples: 32,
                aerial_view_lut_size: UVec3::new(64, 64, 32),
                aerial_view_lut_samples: 20,
                // Per-pixel ray marching: no sky-view LUT resolution limit.
                sky_max_samples: 32,
                rendering_method: AtmosphereMode::Raymarched,
                ..base
            },
            256,
        ),
    };
    let environment = AtmosphereEnvironmentMapLight {
        size: UVec2::splat(env_size),
        ..default()
    };
    (settings, environment)
}

fn configure_camera(
    add: On<Add<MainCamera>>,
    quality: Res<GraphicsQuality>,
    mut commands: Commands,
) {
    commands.entity(add.entity).insert(settings_for(*quality));
}

fn apply_quality(
    quality: Res<GraphicsQuality>,
    cameras: Query<Entity, With<MainCamera>>,
    mut commands: Commands,
) {
    for camera in &cameras {
        commands.entity(camera).insert(settings_for(*quality));
    }
}
