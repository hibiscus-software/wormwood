/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Render configuration attached to the [`MainCamera`].

use bevy::{
    anti_alias::{smaa::Smaa, taa::TemporalAntiAliasing},
    camera::{Exposure, Hdr},
    core_pipeline::{
        prepass::{DepthPrepass, MotionVectorPrepass},
        tonemapping::Tonemapping,
    },
    pbr::{DistanceFog, FogFalloff, ScreenSpaceTransmission},
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        camera::{MipBias, TemporalJitter},
        view::ColorGrading,
    },
};

use super::MainCamera;
use crate::core::Settings;

pub(super) fn build(app: &mut App) {
    app.add_observer(configure_main_camera).add_systems(
        Update,
        apply_effects
            .run_if(resource_changed::<Settings>.or_else(any_match_filter::<Added<MainCamera>>)),
    );
}

/// Subtle bloom: only very bright highlights (the sun, later emissives) bleed.
const BLOOM: Bloom = Bloom {
    intensity: 0.06,
    ..Bloom::NATURAL
};

fn configure_main_camera(add: On<Add<MainCamera>>, mut commands: Commands) {
    commands.entity(add.entity).insert((
        Hdr,
        // AgX: filmic curve with graceful highlight desaturation.
        Tonemapping::AgX,
        // Physical exposure; the sky's exposure control drives it from the
        // time of day. Grading is set by `render::grading`.
        Exposure::SUNLIGHT,
        ColorGrading::default(),
        // TAA and SMAA both need MSAA off. The grass reads the depth and
        // motion-vector prepasses whether TAA is on or not.
        Msaa::Off,
        DepthPrepass,
        MotionVectorPrepass,
        // One copy of the opaque scene for what is drawn through it: the
        // water's surface (`world::water`).
        ScreenSpaceTransmission::default(),
        // Bevy's fog, clear until the camera goes under water
        // (`world::water`): always there, so that going under does not
        // rebuild every pipeline.
        DistanceFog {
            falloff: FogFalloff::Exponential { density: 0.0 },
            directional_light_color: Color::NONE,
            ..default()
        },
    ));
}

/// Anti-aliasing and bloom from the graphics settings. TAA brings its
/// jitter and mip bias; they go with it, or the image would keep shaking.
fn apply_effects(
    settings: Res<Settings>,
    mut commands: Commands,
    cameras: Query<(Entity, Has<TemporalAntiAliasing>, Has<Bloom>), With<MainCamera>>,
) {
    let graphics = &settings.graphics;
    for (entity, taa, bloom) in &cameras {
        let mut camera = commands.entity(entity);
        match (graphics.taa, taa) {
            (true, false) => {
                camera
                    .remove::<Smaa>()
                    .insert(TemporalAntiAliasing::default());
            }
            (false, true) => {
                camera
                    .remove::<(TemporalAntiAliasing, TemporalJitter, MipBias)>()
                    .insert(Smaa::default());
            }
            (false, false) => {
                camera.insert_if_new(Smaa::default());
            }
            (true, true) => {}
        }
        match (graphics.bloom, bloom) {
            (true, false) => {
                camera.insert(BLOOM);
            }
            (false, true) => {
                camera.remove::<Bloom>();
            }
            _ => {}
        }
    }
}
