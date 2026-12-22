/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sun: directional light in physical units, driven by the solar
//! ephemeris. The visible disc is drawn by the celestial background with
//! limb darkening.

pub mod solar;

use bevy::{
    light::{SunDisk, light_consts::lux},
    prelude::*,
};

use super::{
    atmosphere::calibration,
    celestial::{
        SkyState, SkySystems,
        lights::{self, CelestialLight, SHADOW_HANDOVER_ALTITUDE},
    },
};

/// Marks the sun's directional light.
#[derive(Component, Debug)]
pub struct Sun;

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, spawn_sun)
        .add_systems(Update, follow_ephemeris.in_set(SkySystems::Apply));
}

fn spawn_sun(mut commands: Commands) {
    let _span = crate::core::profile::span("sky::sun::spawn_sun");
    commands.spawn((
        Sun,
        CelestialLight,
        Name::new("Sun"),
        DirectionalLight {
            // Solar illuminance above the atmosphere; the atmosphere's
            // transmittance LUT turns it into ground-level sunlight with the
            // right colour at every elevation.
            illuminance: lux::RAW_SUNLIGHT,
            shadow_maps_enabled: true,
            ..default()
        },
        // The atmosphere uses the disc size for partial occlusion at the
        // horizon; intensity 0 leaves the drawing to the celestial shader.
        SunDisk {
            angular_size: 0.009_3,
            intensity: 0.0,
        },
        crate::render::light_layers(),
        Transform::default(),
    ));
}

/// The sun light's illuminance above the atmosphere. Below the horizon only
/// the atmosphere sees the sun. Calibrated so sky and ground match the
/// clear-sky table (see `atmosphere::calibration`).
pub(super) fn illuminance(state: &SkyState) -> f32 {
    state.sun_illuminance * calibration::correction(state.sun_altitude)
}

fn follow_ephemeris(
    state: Res<SkyState>,
    mut suns: Query<(&mut DirectionalLight, &mut Transform, &mut SunDisk), With<Sun>>,
) {
    for (mut light, mut transform, mut disk) in &mut suns {
        light.illuminance = illuminance(&state);
        disk.angular_size = 2.0 * state.sun_angular_radius;
        lights::set_shadows(&mut light, state.sun_altitude > SHADOW_HANDOVER_ALTITUDE);
        lights::aim(&mut transform, state.sun_direction);
    }
}
