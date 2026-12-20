/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sun: directional light in physical units and its shadows.

use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, SunDisk, light_consts::lux},
    prelude::*,
};

use crate::core::GraphicsQuality;

/// Marks the sun's directional light.
#[derive(Component, Debug)]
pub struct Sun;

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, spawn_sun).add_systems(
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
            // transmittance turns it into ground-level sunlight.
            illuminance: lux::RAW_SUNLIGHT,
            shadow_maps_enabled: true,
            ..default()
        },
        SunDisk::EARTH,
        Transform::from_rotation(Quat::from_euler(
            EulerRot::YXZ,
            0.7,
            -38f32.to_radians(),
            0.0,
        )),
    ));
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
    let cascades = CascadeShadowConfigBuilder {
        num_cascades: budget.shadow_cascades,
        maximum_distance: budget.shadow_distance,
        first_cascade_far_bound: 8.0,
        ..default()
    }
    .build();
    for sun in &suns {
        commands.entity(sun).insert(cascades.clone());
    }
}
