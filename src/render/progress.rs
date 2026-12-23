/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the renderer has got done, as the main world can see it: how many
//! frames it has drawn and how many pipelines have compiled.
//!
//! Both are known only in the render world. They are handed over during
//! extraction, so the main world reads them a frame late: what it sees is
//! the state after the frame before this one was drawn. The loading
//! screen waits on them (`ui::menus::loading`); the load profile logs
//! them (`debug::profile`).

use bevy::{
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems,
        render_resource::{CachedPipelineState, PipelineCache},
    },
};

/// Frames drawn and pipelines by state, as last seen in the render world.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderProgress {
    /// Frames the renderer has finished.
    pub frames: u64,
    /// Pipelines compiled and usable.
    pub ready: usize,
    /// Pipelines queued or compiling.
    pub waiting: usize,
    pub failed: usize,
}

/// Frames finished, counted where they are drawn.
#[derive(Resource, Default)]
struct FramesDrawn(u64);

pub(super) fn build(app: &mut App) {
    app.init_resource::<RenderProgress>();
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .init_resource::<FramesDrawn>()
            .add_systems(ExtractSchedule, hand_over)
            .add_systems(Render, count_frame.in_set(RenderSystems::Cleanup));
    }
}

fn count_frame(mut drawn: ResMut<FramesDrawn>) {
    drawn.0 += 1;
}

fn hand_over(
    mut main_world: ResMut<MainWorld>,
    cache: Res<PipelineCache>,
    drawn: Res<FramesDrawn>,
) {
    let mut progress = RenderProgress {
        frames: drawn.0,
        ..default()
    };
    for pipeline in cache.pipelines() {
        match pipeline.state {
            CachedPipelineState::Ok(_) => progress.ready += 1,
            CachedPipelineState::Queued | CachedPipelineState::Creating(_) => progress.waiting += 1,
            CachedPipelineState::Err(_) => progress.failed += 1,
        }
    }
    if let Some(mut seen) = main_world.get_resource_mut::<RenderProgress>() {
        seen.set_if_neq(progress);
    }
}
