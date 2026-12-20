/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Unattended capture run for benchmarks and documentation screenshots.
//!
//! Set `WORMWOOD_CAPTURE=<path.png>` to let the game warm up, measure frame
//! times, log a summary, save a screenshot to `<path.png>` and exit. The F3
//! overlay is shown so the screenshot carries the numbers. Disable vsync in
//! `assets/settings.ron` to measure uncapped frame times.

use std::path::PathBuf;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};

use super::overlay::DebugOverlay;

const ENV_VAR: &str = "WORMWOOD_CAPTURE";
/// Frames ignored while shaders compile and TAA history fills.
const WARMUP_FRAMES: usize = 300;
const MEASURED_FRAMES: usize = 1200;
/// Frames to wait after requesting the screenshot before exiting.
const EXIT_DELAY_FRAMES: usize = 30;

#[derive(Resource, Debug)]
struct CaptureRun {
    path: PathBuf,
    frame: usize,
    samples_ms: Vec<f64>,
}

pub(super) fn build(app: &mut App) {
    let Some(path) = std::env::var_os(ENV_VAR) else {
        return;
    };
    app.insert_resource(CaptureRun {
        path: path.into(),
        frame: 0,
        samples_ms: Vec::with_capacity(MEASURED_FRAMES),
    })
    .add_systems(Last, run_capture);
}

fn run_capture(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut run: ResMut<CaptureRun>,
    mut exit: MessageWriter<AppExit>,
    mut overlay: Query<&mut Visibility, With<DebugOverlay>>,
) {
    run.frame += 1;
    let frame = run.frame;
    if frame == 1 {
        for mut visibility in &mut overlay {
            *visibility = Visibility::Inherited;
        }
    }
    if frame > WARMUP_FRAMES && frame <= WARMUP_FRAMES + MEASURED_FRAMES {
        run.samples_ms.push(time.delta_secs_f64() * 1000.0);
    }
    if frame == WARMUP_FRAMES + MEASURED_FRAMES {
        let mut sorted = run.samples_ms.clone();
        sorted.sort_by(f64::total_cmp);
        let percentile = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
        let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
        info!(
            "capture: {} frames, mean {mean:.2} ms ({:.0} FPS), p50 {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, max {:.2} ms",
            sorted.len(),
            1000.0 / mean,
            percentile(0.5),
            percentile(0.95),
            percentile(0.99),
            sorted[sorted.len() - 1],
        );
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(run.path.clone()));
    }
    if frame == WARMUP_FRAMES + MEASURED_FRAMES + EXIT_DELAY_FRAMES {
        exit.write(AppExit::Success);
    }
}
