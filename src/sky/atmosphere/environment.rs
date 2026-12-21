/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How often the image-based light is filtered.
//!
//! Bevy refilters the generated environment map (downsampling, radiance and
//! irradiance: about 0.67 ms) on every frame for every view that holds
//! `GeneratorBindGroups`, which `prepare_generated_environment_map_bind_groups`
//! re-inserts each frame. The filtered maps are persistent images, so on a
//! frame where the bind groups are taken away again the last filtered light
//! simply stays bound. The sky cubemap itself is still written every frame
//! (0.01 ms), so the clouds and fog, which read it unfiltered, never lag.
//!
//! The sky changes slowly (the sun moves 0.0125° a second at the default
//! clock; weather fronts take minutes), so a filtered light one frame older
//! than before is not visible. Filtering on alternate frames halves the cost.

use bevy::{
    diagnostic::FrameCount,
    pbr::generate::{GeneratorBindGroups, downsampling_system},
    prelude::*,
    render::{Render, RenderApp, RenderSystems},
};

/// Frames between refilters of the image-based light.
const FILTER_INTERVAL: u32 = 2;

pub(super) fn build(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app.add_systems(
        Render,
        skip_filtering
            .after(RenderSystems::PrepareBindGroups)
            .before(downsampling_system),
    );
}

/// Removes the filter's bind groups on the frames that keep the last result.
fn skip_filtering(
    frames: Res<FrameCount>,
    views: Query<Entity, With<GeneratorBindGroups>>,
    mut commands: Commands,
) {
    if frames.0.is_multiple_of(FILTER_INTERVAL) {
        return;
    }
    for view in &views {
        commands.entity(view).remove::<GeneratorBindGroups>();
    }
}
