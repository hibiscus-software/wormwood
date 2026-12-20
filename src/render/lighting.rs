/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Placeholder lighting so the scene is visible until stage 02 adds the sky,
//! sun and time of day.

use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, light_consts::lux},
    prelude::*,
};

use crate::core::GraphicsQuality;

/// The stand-in sun. Stage 02 replaces it.
#[derive(Component, Debug)]
pub struct PlaceholderSun;

pub(super) fn build(app: &mut App) {
    app.insert_resource(ClearColor(Color::srgb(0.55, 0.70, 0.90)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.75, 0.85, 1.0),
            brightness: 3000.0,
            ..default()
        })
        .add_systems(Startup, spawn_placeholder_sun)
        .add_systems(
            Update,
            apply_shadow_quality.run_if(resource_changed::<GraphicsQuality>),
        );
}

fn spawn_placeholder_sun(mut commands: Commands) {
    commands.spawn((
        PlaceholderSun,
        Name::new("Placeholder sun"),
        DirectionalLight {
            color: Color::srgb(1.0, 0.96, 0.9),
            illuminance: lux::DIRECT_SUNLIGHT,
            shadow_maps_enabled: true,
            ..default()
        },
        // Afternoon sun, 38° above the horizon.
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
    suns: Query<Entity, With<PlaceholderSun>>,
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
