/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sun: directional light in physical units, driven by the solar
//! ephemeris, and its cascaded shadows. The visible disc is drawn by the
//! celestial background with limb darkening.

pub mod solar;

use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, SunDisk, light_consts::lux},
    prelude::*,
};

use super::celestial::{SkyState, SkySystems};
use crate::core::GraphicsQuality;

/// Marks the sun's directional light.
#[derive(Component, Debug)]
pub struct Sun;

/// The light only turns once the sun has moved this far, so shadow maps stay
/// still between steps instead of crawling every frame. 0.03° moves the
/// shadow of a 10 m tree by about 5 mm, well under a shadow texel.
const ROTATION_STEP: f32 = 0.03 * std::f32::consts::PI / 180.0;

/// Below this altitude the sun no longer casts shadows (the moon takes over).
pub const SHADOW_MIN_ALTITUDE: f32 = -std::f32::consts::PI / 180.0;

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, spawn_sun)
        .add_systems(Update, follow_ephemeris.in_set(SkySystems::Apply))
        .add_systems(
            Update,
            apply_shadow_quality.run_if(resource_changed::<GraphicsQuality>),
        );
}

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Sun,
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
        Transform::default(),
    ));
}

fn follow_ephemeris(
    state: Res<SkyState>,
    mut suns: Query<(&mut DirectionalLight, &mut Transform, &mut SunDisk), With<Sun>>,
) {
    for (mut light, mut transform, mut disk) in &mut suns {
        light.illuminance = state.sun_illuminance;
        disk.angular_size = 2.0 * state.sun_angular_radius;
        let casts = state.sun_altitude > SHADOW_MIN_ALTITUDE;
        if light.shadow_maps_enabled != casts {
            light.shadow_maps_enabled = casts;
        }
        // A directional light shines along its local -Z.
        let current = transform.forward().as_vec3();
        let target = -state.sun_direction;
        if current.angle_between(target) >= ROTATION_STEP || current.dot(target) < 0.0 {
            *transform = Transform::default().looking_to(target, pick_up(target));
        }
    }
}

/// Any up vector not parallel to `forward`.
fn pick_up(forward: Vec3) -> Vec3 {
    if forward.y.abs() > 0.999 {
        Vec3::NEG_Z
    } else {
        Vec3::Y
    }
}

/// Applies the quality tier's shadow budget (also runs once at startup).
fn apply_shadow_quality(
    mut commands: Commands,
    quality: Res<GraphicsQuality>,
    suns: Query<Entity, With<Sun>>,
) {
    let budget = quality.budget();
    commands.insert_resource(DirectionalLightShadowMap {
        size: budget.shadow_map_size as usize,
    });
    for sun in &suns {
        commands
            .entity(sun)
            .insert(cascades(budget.shadow_cascades, budget.shadow_distance));
    }
}

/// Cascades for a 512 m world: the first ends 8 m out so the area around the
/// player gets most of the resolution; the rest split the remaining distance
/// logarithmically. Bevy snaps cascade origins to texels, which keeps them
/// stable as the camera moves.
pub fn cascades(count: usize, distance: f32) -> bevy::light::CascadeShadowConfig {
    CascadeShadowConfigBuilder {
        num_cascades: count,
        minimum_distance: 0.1,
        maximum_distance: distance,
        first_cascade_far_bound: 8.0,
        overlap_proportion: 0.2,
    }
    .build()
}
