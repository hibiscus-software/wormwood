/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How many render and compute pipelines have compiled, and when.
//!
//! The counts are taken from the render world's `PipelineCache` during
//! extraction and handed to the main world, which logs every frame in
//! which more became ready: before play that is the load, after it each
//! is a pipeline compiled on first sight, with the length of the frame it
//! landed in.

use bevy::{
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, RenderApp,
        render_resource::{CachedPipelineState, PipelineCache},
    },
};

use super::QUIET_SECONDS;
use crate::{app::AppState, core::profile};

/// Pipelines by state, as last seen in the render world.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PipelineCounts {
    pub ready: usize,
    pub waiting: usize,
    pub failed: usize,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<PipelineCounts>()
        .add_systems(Last, report);
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.add_systems(ExtractSchedule, count);
    }
}

fn count(mut main_world: ResMut<MainWorld>, cache: Res<PipelineCache>) {
    let mut counts = PipelineCounts::default();
    for pipeline in cache.pipelines() {
        match pipeline.state {
            CachedPipelineState::Ok(_) => counts.ready += 1,
            CachedPipelineState::Queued | CachedPipelineState::Creating(_) => counts.waiting += 1,
            CachedPipelineState::Err(_) => counts.failed += 1,
        }
    }
    if let Some(mut seen) = main_world.get_resource_mut::<PipelineCounts>() {
        seen.set_if_neq(counts);
    }
}

/// What has been logged so far.
#[derive(Default)]
struct Logged {
    ready: usize,
    /// When the count last rose, and whether the quiet after it was noted.
    last_rise: f64,
    settled: bool,
    /// Whether the load's own pipelines are done: any after are late.
    late: bool,
}

fn report(
    counts: Res<PipelineCounts>,
    time: Res<Time<Real>>,
    state: Res<State<AppState>>,
    mut logged: Local<Logged>,
) {
    let now = profile::seconds();
    if counts.ready > logged.ready {
        let more = counts.ready - logged.ready;
        logged.ready = counts.ready;
        logged.last_rise = now;
        // During the load the batches are many and mean little; in the
        // game each is a pipeline that compiled on first sight.
        if *state.get() == AppState::InGame && logged.late {
            info!(
                "profile: {now:8.3} s  {more} more pipelines ({} ready, {} waiting) in a frame of \
                 {:.1} ms",
                counts.ready,
                counts.waiting,
                time.delta_secs_f64() * 1000.0
            );
        }
        logged.settled = false;
    } else if !logged.settled
        && logged.ready > 0
        && counts.waiting == 0
        && now - logged.last_rise > QUIET_SECONDS
    {
        logged.settled = true;
        logged.late = true;
        info!(
            "profile: {:8.3} s  last pipeline compiled ({} ready, {} failed)",
            logged.last_rise, counts.ready, counts.failed
        );
    }
}
