/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The moon: position from a simplified lunar theory, phase and brightness
//! from the real Sun–Moon geometry, a second directional light for
//! moonlight, and the albedo map for the disc the celestial shader draws.

pub mod lunar;
pub mod photometry;
mod texture;

use bevy::{light::SunDisk, prelude::*};

use super::{
    atmosphere::calibration,
    celestial::{
        SkyState, SkySystems,
        lights::{self, CelestialLight, SHADOW_HANDOVER_ALTITUDE},
    },
};
use crate::core::Settings;

/// Marks the moon's directional light.
#[derive(Component, Debug)]
pub struct Moon;

/// Moonlight fades in as the sun sinks through this altitude band (radians,
/// from no moonlight to full). Physically the moon is always there, but its
/// 0.3 lux would only add an unshadowed second light under the sun.
const FADE_BAND: (f32, f32) = (
    3.0 * std::f32::consts::PI / 180.0,
    -3.0 * std::f32::consts::PI / 180.0,
);

/// Moonlight is sunlight reflected by a reddish surface: lunar colour index
/// B−V 0.92 against the Sun's 0.65.
const MOONLIGHT_COLOR: Color = Color::linear_rgb(1.0, 0.94, 0.86);

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, spawn_moon)
        .add_systems(Update, follow_ephemeris.in_set(SkySystems::Apply));
    texture::build(app);
}

fn spawn_moon(mut commands: Commands) {
    let _span = crate::core::profile::span("sky::moon::spawn_moon");
    commands.spawn((
        Moon,
        CelestialLight,
        Name::new("Moon"),
        DirectionalLight {
            color: MOONLIGHT_COLOR,
            illuminance: 0.0,
            shadow_maps_enabled: false,
            ..default()
        },
        // Without a SunDisk the atmosphere would draw a second sun here.
        SunDisk {
            angular_size: 0.009,
            intensity: 0.0,
        },
        crate::render::light_layers(),
        Transform::default(),
    ));
}

/// The moon light's illuminance: the photometric value, faded in as the sun
/// sets and calibrated against the atmosphere like the sun's.
pub(super) fn illuminance(state: &SkyState, multiplier: f32) -> f32 {
    let (fade_start, fade_end) = FADE_BAND;
    let night = ((fade_start - state.sun_altitude) / (fade_start - fade_end)).clamp(0.0, 1.0);
    let night = night * night * (3.0 - 2.0 * night);
    state.moon_illuminance
        * multiplier.max(0.0)
        * night
        * calibration::correction(state.moon_altitude)
}

fn follow_ephemeris(
    state: Res<SkyState>,
    settings: Res<Settings>,
    mut moons: Query<(&mut DirectionalLight, &mut Transform, &mut SunDisk), With<Moon>>,
) {
    for (mut light, mut transform, mut disk) in &mut moons {
        light.illuminance = illuminance(&state, settings.sky.moonlight_multiplier);
        disk.angular_size = 2.0 * state.moon_angular_radius;
        // Only one shadow-casting light: the moon takes over once the sun
        // has set, and only while it is up itself.
        let casts = state.sun_altitude <= SHADOW_HANDOVER_ALTITUDE && state.moon_altitude > 0.0;
        lights::set_shadows(&mut light, casts);
        lights::aim(&mut transform, state.moon_direction);
    }
}
