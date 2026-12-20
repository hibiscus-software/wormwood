/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Render configuration attached to the [`MainCamera`].

use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::{Exposure, Hdr},
    core_pipeline::tonemapping::Tonemapping,
    post_process::bloom::Bloom,
    prelude::*,
    render::view::ColorGrading,
};

use super::MainCamera;

pub(super) fn build(app: &mut App) {
    app.add_observer(configure_main_camera);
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
        BLOOM,
        // TAA requires MSAA off; it pulls in the depth and motion-vector
        // prepasses, jitter and mip bias it needs.
        Msaa::Off,
        TemporalAntiAliasing::default(),
    ));
}
