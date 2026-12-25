/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The load and frame profile (docs/decisions/0018-performance.md).
//!
//! `WORMWOOD_PROFILE=1` logs, each with the wall time since the process
//! started: every startup system that took a millisecond or more
//! (`core::profile::span`), entering the game, the first frame drawn, the
//! assets read (files, bytes and load time by kind, and the last to
//! finish), and the pipelines compiled (with every batch that compiles
//! after play has begun: those are the hitches). Set it to a folder
//! instead and the per-asset table is also written there as `assets.csv`.
//!
//! At the end of a capture run (`WORMWOOD_CAPTURE`) it adds the entities
//! in the world, the mesh entities each view holds after culling on the
//! CPU, and their triangles, and what the player's controller and the
//! animation cost on the CPU (`locomotion`).

mod assets;
mod frame;
mod locomotion;
mod pipelines;

use std::sync::atomic::{AtomicBool, Ordering};

use bevy::{
    prelude::*,
    render::{Render, RenderApp, RenderSystems},
};

use crate::{app::AppState, core::profile};

pub use assets::register_reader;
pub use frame::{FrameCounts, FrameReport};

/// Seconds without news after which the load is taken to be over.
const QUIET_SECONDS: f64 = 3.0;

/// Set once the game has been entered; the render world reads it.
static IN_GAME: AtomicBool = AtomicBool::new(false);

pub(super) fn build(app: &mut App) {
    if !profile::enabled() {
        return;
    }
    profile::mark("plugins built");
    app.add_systems(PostStartup, || profile::mark("startup schedules done"))
        .add_systems(OnEnter(AppState::InGame), || {
            IN_GAME.store(true, Ordering::Relaxed);
            profile::mark("entered InGame");
        });
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.add_systems(Render, first_frames.in_set(RenderSystems::Cleanup));
    }
    assets::build(app);
    pipelines::build(app);
    frame::build(app);
    locomotion::build(app);
}

/// Marks the first frame drawn, and the first drawn in the game.
fn first_frames(mut drawn: Local<(bool, bool)>) {
    if !drawn.0 {
        drawn.0 = true;
        profile::mark("first frame drawn");
    }
    if !drawn.1 && IN_GAME.load(Ordering::Relaxed) {
        drawn.1 = true;
        profile::mark("first frame drawn in game");
    }
}
