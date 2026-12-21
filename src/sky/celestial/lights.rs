/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the sun and moon lights share: stepped aiming, shadow cascades and
//! the shadow budget, and the rule that only one of them casts at a time.

use bevy::{
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    prelude::*,
};

use crate::core::ShadowQuality;

/// Marks the sun and moon directional lights.
#[derive(Component, Debug)]
pub struct CelestialLight;

/// A light only turns once its body has moved this far, so shadow maps stay
/// still between steps instead of crawling every frame. 0.03° moves the
/// shadow of a 10 m tree by about 5 mm, well under a shadow texel.
const ROTATION_STEP: f32 = 0.03 * std::f32::consts::PI / 180.0;

/// The sun casts shadows above this altitude, the moon below it.
pub const SHADOW_HANDOVER_ALTITUDE: f32 = -std::f32::consts::PI / 180.0;

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        apply_shadow_quality.run_if(resource_changed::<ShadowQuality>),
    );
}

/// Points a directional light from `towards` (a unit vector to the body),
/// in steps of [`ROTATION_STEP`]. Only the rotation changes: translation and
/// scale place the light's cloud-shadow texture (`sky::clouds::shadows`).
pub fn aim(transform: &mut Transform, towards: Vec3) {
    // A directional light shines along its local -Z.
    let current = transform.forward().as_vec3();
    let target = -towards;
    if current.angle_between(target) >= ROTATION_STEP || current.dot(target) < 0.0 {
        let up = if target.y.abs() > 0.999 {
            Vec3::NEG_Z
        } else {
            Vec3::Y
        };
        transform.rotation = Transform::default().looking_to(target, up).rotation;
    }
}

/// Turns shadows on or off without touching change detection needlessly.
pub fn set_shadows(light: &mut Mut<DirectionalLight>, enabled: bool) {
    if light.shadow_maps_enabled != enabled {
        light.shadow_maps_enabled = enabled;
    }
}

/// Applies the quality tier's shadow budget (also runs once at startup).
fn apply_shadow_quality(
    mut commands: Commands,
    quality: Res<ShadowQuality>,
    lights: Query<Entity, With<CelestialLight>>,
) {
    let budget = quality.budget();
    commands.insert_resource(DirectionalLightShadowMap {
        size: budget.shadow_map_size as usize,
    });
    for light in &lights {
        commands
            .entity(light)
            .insert(cascades(budget.shadow_cascades, budget.shadow_distance));
    }
}

/// Cascades for a 512 m world: the first ends 8 m out so the area around the
/// player gets most of the resolution; the rest split the remaining distance
/// logarithmically. Bevy snaps cascade origins to texels, which keeps them
/// stable as the camera moves.
fn cascades(count: usize, distance: f32) -> CascadeShadowConfig {
    CascadeShadowConfigBuilder {
        num_cascades: count,
        minimum_distance: 0.1,
        maximum_distance: distance,
        first_cascade_far_bound: 8.0,
        overlap_proportion: 0.2,
    }
    .build()
}
