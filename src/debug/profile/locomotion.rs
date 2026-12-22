/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What moving the player costs on the CPU: the controller's fixed step
//! and the animation of a frame, timed from the outside.
//!
//! The controller is the player's fixed step ([`PlayerStep`]): ground,
//! stance, locomotion, move and slide, pushing. The animation is
//! everything from the driver to the camera's eye
//! ([`AnimationStages`]), with Bevy's own animation systems between
//! them; it is for every character in the world, not the player's alone.
//! Each is the wall time between a system that runs before the first of
//! them and one that runs after the last, so anything else the scheduler
//! fits in between is counted too: read them as upper bounds.

use std::time::Instant;

use bevy::prelude::*;

use super::FrameReport;
use crate::{character::animation::AnimationStages, player::PlayerStep};

/// The samples kept: the last this many frames or steps.
const KEPT: usize = 600;

#[derive(Default)]
struct Timer {
    started: Option<Instant>,
    /// Milliseconds.
    samples: Vec<f32>,
    next: usize,
}

impl Timer {
    fn start(&mut self) {
        self.started = Some(Instant::now());
    }

    fn stop(&mut self) {
        let Some(started) = self.started.take() else {
            return;
        };
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        if self.samples.len() < KEPT {
            self.samples.push(ms);
        } else {
            self.samples[self.next] = ms;
        }
        self.next = (self.next + 1) % KEPT;
    }

    /// The mean, the 99th percentile and the worst, milliseconds.
    fn summary(&self) -> Option<(f32, f32, f32)> {
        let mut sorted = self.samples.clone();
        sorted.sort_by(f32::total_cmp);
        let last = *sorted.last()?;
        let mean = sorted.iter().sum::<f32>() / sorted.len() as f32;
        let high = sorted[(sorted.len() * 99 / 100).min(sorted.len() - 1)];
        Some((mean, high, last))
    }
}

#[derive(Resource, Default)]
struct Timers {
    controller: Timer,
    animation: Timer,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Timers>()
        .add_systems(
            FixedUpdate,
            (
                (|mut timers: ResMut<Timers>| timers.controller.start()).before(PlayerStep),
                (|mut timers: ResMut<Timers>| timers.controller.stop()).after(PlayerStep),
            ),
        )
        .add_systems(
            PostUpdate,
            (
                (|mut timers: ResMut<Timers>| timers.animation.start())
                    .before(AnimationStages::Drive),
                (|mut timers: ResMut<Timers>| timers.animation.stop())
                    .after(AnimationStages::Camera),
            ),
        )
        .add_systems(Last, report.run_if(resource_exists::<FrameReport>));
}

fn report(timers: Res<Timers>, fixed: Res<Time<Fixed>>) {
    if let Some((mean, high, worst)) = timers.controller.summary() {
        info!(
            "profile: controller: {mean:.3} ms a step (99th {high:.3}, worst {worst:.3}), {:.0} steps a second, over {} steps",
            1.0 / fixed.timestep().as_secs_f64(),
            timers.controller.samples.len()
        );
    }
    if let Some((mean, high, worst)) = timers.animation.summary() {
        info!(
            "profile: animation: {mean:.3} ms a frame (99th {high:.3}, worst {worst:.3}), over {} frames",
            timers.animation.samples.len()
        );
    }
}
