/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! When the render and compute pipelines compiled.
//!
//! The counts are those of `render::RenderProgress`, taken from the
//! render world's `PipelineCache` during extraction. Every frame in which
//! more became ready is logged: before play that is the load, after it
//! each is a pipeline compiled on first sight, with the length of the
//! frame it landed in.

use bevy::prelude::*;

use super::QUIET_SECONDS;
use crate::{app::AppState, core::profile, render::RenderProgress};

pub(super) fn build(app: &mut App) {
    app.add_systems(Last, report);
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
    counts: Res<RenderProgress>,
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
