/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Bevy's procedural atmosphere (Hillaire 2020) with Earth parameters, and
//! its per-camera settings by quality tier.

pub mod calibration;
mod environment;

use bevy::{
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight,
        atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm},
    },
    pbr::AtmosphereSettings,
    prelude::*,
};

use crate::{
    core::{FogQuality, GraphicsQuality},
    render::MainCamera,
};

/// Earth radius used by the atmosphere, metres.
pub const EARTH_RADIUS: f32 = 6_360_000.0;
/// Ground albedo seen by the atmosphere (multiple scattering off the ground).
pub const GROUND_ALBEDO: Vec3 = Vec3::splat(0.2);
/// Furthest distance at which aerial perspective is evaluated. The world is
/// 512 m across; anything further is sky. Keeping this short spends the
/// aerial-view LUT's depth slices where there is geometry.
const AERIAL_VIEW_MAX_DISTANCE: f32 = 4_000.0;

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, spawn_atmosphere)
        .add_observer(configure_camera)
        .add_systems(Update, apply_quality.run_if(resource_changed::<FogQuality>));
    environment::build(app);
}

/// Height of the atmosphere shell in metres (`Atmosphere::earth`: 6360 to
/// 6460 km). The medium's falloff profiles are parameterised over it.
const ATMOSPHERE_HEIGHT: f32 = 100_000.0;
/// Rayleigh (molecular) scale height, metres.
const RAYLEIGH_SCALE_HEIGHT: f32 = 8_000.0;
/// Aerosol scale height, metres: a mixed boundary layer.
const AEROSOL_SCALE_HEIGHT: f32 = 1_200.0;
/// Aerosol optical depth at 550 nm: a hazy, damp autumn day over the
/// Polesia lowlands (continental aerosol swollen by humidity). Hillaire's
/// clear reference is 0.005; 0.2 gives about 20 km visibility at the ground.
const AEROSOL_OPTICAL_DEPTH: f32 = 0.2;
/// Aerosol single-scattering albedo (continental aerosol at high humidity,
/// OPAC: about 0.92).
const AEROSOL_ALBEDO: f32 = 0.92;
/// Ångström exponent of the aerosol extinction. Humid aerosol has larger
/// particles and a flatter spectrum (about 1) than dry haze (1.3 to 1.5).
const AEROSOL_ANGSTROM: f32 = 1.0;
/// Henyey-Greenstein asymmetry of the aerosol phase function at 550 nm.
const AEROSOL_ASYMMETRY: f32 = 0.75;
/// Wavelengths (nm) the RGB channels stand for; Hillaire's Rayleigh
/// coefficients are given at these.
const CHANNEL_WAVELENGTHS: [f32; 3] = [680.0, 550.0, 440.0];
/// Samples of the falloff profiles over the shell: 195 m per texel.
const FALLOFF_RESOLUTION: u32 = 512;

/// Aerosol (scattering, absorption) coefficients at the ground per channel,
/// per metre.
fn aerosol_coefficients() -> (Vec3, Vec3) {
    let extinction_550 = AEROSOL_OPTICAL_DEPTH / AEROSOL_SCALE_HEIGHT;
    let spectral =
        Vec3::from_array(CHANNEL_WAVELENGTHS.map(|lambda| (550.0 / lambda).powf(AEROSOL_ANGSTROM)));
    let extinction = spectral * extinction_550;
    (
        extinction * AEROSOL_ALBEDO,
        extinction * (1.0 - AEROSOL_ALBEDO),
    )
}

/// Earth's atmosphere after Hillaire 2020, retuned for the art direction.
///
/// Two departures from Bevy 0.20.1's `ScatteringMedium::earth` (see
/// `docs/decisions/0002b-fog.md`):
/// - The engine writes its exponential falloffs for a 60 km shell
///   (`8 / 60`, `1.2 / 60`) but `Atmosphere::earth` is 100 km thick, so its
///   scale heights come out at 13.3 km and 2 km. These use the real 8 km and
///   1.2 km. (Its ozone tent is already in 100 km units.)
/// - The aerosol is a humid continental haze (optical depth 0.2, albedo 0.92,
///   Ångström exponent 1) instead of Hillaire's near-pristine reference with
///   Mie absorption and scattering swapped.
fn earth_medium() -> ScatteringMedium {
    let (aerosol_scattering, aerosol_absorption) = aerosol_coefficients();
    ScatteringMedium::new(
        FALLOFF_RESOLUTION,
        256,
        [
            ScatteringTerm {
                absorption: Vec3::ZERO,
                scattering: Vec3::new(5.802e-6, 13.558e-6, 33.100e-6),
                falloff: Falloff::Exponential {
                    scale: RAYLEIGH_SCALE_HEIGHT / ATMOSPHERE_HEIGHT,
                },
                phase: PhaseFunction::Rayleigh,
            },
            ScatteringTerm {
                absorption: aerosol_absorption,
                scattering: aerosol_scattering,
                falloff: Falloff::Exponential {
                    scale: AEROSOL_SCALE_HEIGHT / ATMOSPHERE_HEIGHT,
                },
                phase: PhaseFunction::Mie {
                    asymmetry: AEROSOL_ASYMMETRY,
                },
            },
            ScatteringTerm {
                // Ozone layer centred at 25 km, 30 km wide.
                absorption: Vec3::new(0.650e-6, 1.881e-6, 0.085e-6),
                scattering: Vec3::ZERO,
                falloff: Falloff::Tent {
                    center: 1.0 - 25_000.0 / ATMOSPHERE_HEIGHT,
                    width: 30_000.0 / ATMOSPHERE_HEIGHT,
                },
                phase: PhaseFunction::Isotropic,
            },
        ],
    )
    .with_label("wormwood_earth_atmosphere")
}

fn spawn_atmosphere(mut commands: Commands, mut media: ResMut<Assets<ScatteringMedium>>) {
    let _span = crate::core::profile::span("sky::atmosphere::spawn_atmosphere");
    let mut atmosphere = Atmosphere::earth(media.add(earth_medium()));
    debug_assert_eq!(
        atmosphere.outer_radius - atmosphere.inner_radius,
        ATMOSPHERE_HEIGHT
    );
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
                // A sky-view table 1.5 times High's instead of per-pixel ray
                // marching: no visible difference at noon, sunset or
                // twilight, at 0.16 ms more than High rather than 3 ms
                // (0014-sky-realism.md).
                sky_view_lut_size: UVec2::new(768, 384),
                sky_view_lut_samples: 32,
                aerial_view_lut_size: UVec3::new(48, 48, 32),
                aerial_view_lut_samples: 16,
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

fn configure_camera(add: On<Add<MainCamera>>, quality: Res<FogQuality>, mut commands: Commands) {
    commands.entity(add.entity).insert(settings_for(quality.0));
}

fn apply_quality(
    quality: Res<FogQuality>,
    cameras: Query<Entity, With<MainCamera>>,
    mut commands: Commands,
) {
    for camera in &cameras {
        commands.entity(camera).insert(settings_for(quality.0));
    }
}
