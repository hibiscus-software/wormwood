/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The benchmark route: one fixed path across the slice that a capture
//! run follows (`WORMWOOD_CAPTURE_SHOT=route`), so that a change can be
//! measured before and after with the same camera and the same scene.
//! See docs/decisions/0018-performance.md, "Slice baseline".
//!
//! The camera is the capture's free camera moved along
//! `assets/data/debug/benchmark_route.ron`. Nothing is driven or simulated
//! for it: the player stands at the spawn point the whole run.
//!
//! Unless the run says otherwise the conditions are the standard ones:
//! High, 1920 x 1080 borderless, vsync off, 13:00 with the clock stopped,
//! clear, the F3 overlay off, the weather's seed from the route's file,
//! 300 frames of warm-up at the first point. The second standard run adds
//! `WORMWOOD_CAPTURE_TIME=17 WORMWOOD_CAPTURE_WEATHER=thunderstorm`.
//!
//! While the route is run each frame's time goes into a buffer sized
//! beforehand, with the entities in the world and the pipelines compiled,
//! and nothing else is done. When the game is about to close the frames
//! are sorted to their legs (`stats`): a line for each leg, a line for
//! each frame over 25 ms with where it came, and
//! `route-<date>-<commit>.csv` in the folder `WORMWOOD_PROFILE` names (or
//! beside the screenshot).
//!
//! `WORMWOOD_CAPTURE_ROUTE_LOAD=1` stands the fixed load beside the
//! `town` leg (`load`): three parked vehicles and four characters walking
//! on the spot.
//!
//! `WORMWOOD_CAPTURE_ROUTE_DETAIL=1` makes the run the second one: it
//! also reads back the GPU's time by pass and, half a second before each
//! leg ends, counts the entities and what each view holds (the counts
//! need `WORMWOOD_PROFILE`). Its frame times are disturbed by that and
//! are not the ones to quote.

mod load;
mod path;
mod stats;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
};

use bevy::prelude::*;

use crate::{
    core::{profile, tiered_textures::on_disk},
    player::{CameraMode, PlayerCamera, PlayerLook},
    world::terrain::Heightmap,
};

use super::profile::FrameCounts;
use path::{ROUTE_FILE, Route, Sample, turn_towards};
use stats::{Counts, Detail, Frame, GpuTimes, Report};

/// The buffer holds this many frames for each second of the route: more
/// than any machine will draw.
const FRAMES_PER_SECOND: f32 = 1000.0;

/// How long before a leg ends its views are counted, seconds.
const COUNT_BEFORE_END: f32 = 0.5;

/// What a frame of the route asks of the capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Tick {
    /// The route has been run.
    pub finished: bool,
    /// Count what the views hold now.
    pub count: bool,
}

/// A run of the route.
#[derive(Resource, Debug)]
pub(super) struct RouteRun {
    route: Route,
    /// When the camera set off, real seconds: not before the warm-up is
    /// over.
    started: Option<f64>,
    /// Where the camera is this frame.
    now: Sample,
    /// Where it looks, degrees clockwise from north: `now.azimuth`,
    /// followed no faster than the route's turn rate.
    azimuth: f32,
    /// The measured frames, and those the buffer had no room for.
    frames: Vec<Frame>,
    dropped: usize,
    /// The second run's findings.
    detail: Option<Detail>,
    /// When each group ends, how many have been counted, and the one
    /// whose count is awaited.
    ends: Vec<f32>,
    counted: usize,
    counting: Option<usize>,
    /// Whether the fixed load stands beside the route.
    loaded: bool,
}

/// Sets a run of the route up: `detailed` for the second run.
pub(super) fn build(app: &mut App, detailed: bool) {
    let loaded = std::env::var_os(load::ENV_VAR).is_some();
    let run = RouteRun::load(detailed, loaded);
    if loaded {
        load::build(app, run.route.load.clone());
    }
    app.insert_resource(run);
}

impl RouteRun {
    /// Reads the route's file. A run that asks for the route cannot do
    /// without it.
    fn load(detailed: bool, loaded: bool) -> Self {
        let file = on_disk(ROUTE_FILE);
        let text = std::fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let mut route =
            Route::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        route.displace(crate::world::map::world_offset());
        info!(
            "route: {} legs, {:.0} m, {:.1} s",
            route.groups().len(),
            route.length(),
            route.duration()
        );
        if detailed && !profile::enabled() {
            warn!(
                "route: the views are counted only with {} set",
                profile::ENV_VAR
            );
        }
        let now = route.sample(0.0);
        let groups = route.groups().len();
        Self {
            started: None,
            now,
            azimuth: now.azimuth,
            frames: Vec::with_capacity((route.duration() * FRAMES_PER_SECOND) as usize),
            dropped: 0,
            detail: detailed.then(|| Detail {
                gpu: vec![GpuTimes::default(); groups],
                counts: vec![None; groups],
            }),
            ends: route.group_ends(),
            counted: 0,
            counting: None,
            loaded,
            route,
        }
    }

    /// Whether this is the second run, which reads the GPU's times.
    pub(super) fn detailed(&self) -> bool {
        self.detail.is_some()
    }

    /// The map the route is on, and the weather's seed for it.
    pub(super) fn map(&self) -> &str {
        &self.route.map
    }

    pub(super) fn seed(&self) -> u64 {
        self.route.seed
    }

    /// Seconds into the route at `elapsed` real seconds.
    fn time(&self, elapsed: f64) -> f32 {
        self.started
            .map_or(0.0, |started| (elapsed - started) as f32)
    }

    /// Called on every frame after the warm-up, with the time the frame
    /// before took: sets the camera off on the first, notes each one
    /// after, and says when the route has been run.
    pub(super) fn tick(&mut self, elapsed: f64, ms: f32, entities: u32, pipelines: u32) -> Tick {
        let Some(started) = self.started else {
            self.started = Some(elapsed);
            return Tick::default();
        };
        let t = (elapsed - started) as f32;
        if self.frames.len() < self.frames.capacity() {
            self.frames.push(Frame {
                at: (t - ms / 1000.0).max(0.0),
                ms,
                entities,
                pipelines,
            });
        } else {
            self.dropped += 1;
        }
        let count = self.detail.is_some()
            && self.counting.is_none()
            && self
                .ends
                .get(self.counted)
                .is_some_and(|end| t >= end - COUNT_BEFORE_END);
        if count {
            self.counting = Some(self.counted);
            self.counted += 1;
        }
        Tick {
            finished: t >= self.route.duration(),
            count,
        }
    }

    /// Whether a count asked for by [`Self::tick`] has not come yet.
    pub(super) fn awaits_counts(&self) -> bool {
        self.counting.is_some()
    }

    /// Takes the count asked for.
    pub(super) fn counted(&mut self, counts: &FrameCounts) {
        if let (Some(group), Some(detail)) = (self.counting.take(), &mut self.detail) {
            detail.counts[group] = Some(Counts {
                entities: counts.entities,
                mesh_entities: counts.mesh_entities,
                views: counts.views.clone(),
            });
        }
    }

    /// Adds a frame of the GPU's times by pass to the leg the camera is
    /// on (second run only).
    pub(super) fn gpu(&mut self, passes: &BTreeMap<String, f64>) {
        if let (Some(group), Some(detail)) = (self.now.group, &mut self.detail) {
            let times = &mut detail.gpu[group];
            times.frames += 1;
            for (pass, ms) in passes {
                *times.passes.entry(pass.clone()).or_default() += ms;
            }
        }
    }

    /// Reports the run: a line for each leg and each stall, and the file.
    /// `conditions` is what the run was made under; `screenshot` is where
    /// the file goes if no profile folder is named.
    pub(super) fn finish(&self, conditions: &[(&str, String)], screenshot: &Path) {
        let report = Report::of(&self.route, &self.frames);
        for (name, figures) in &report.legs {
            match figures {
                Some(figures) => info!("route: {name}: {figures}"),
                None => info!("route: {name}: no frames"),
            }
        }
        if let Some(whole) = &report.whole {
            info!("route: the whole route: {whole}");
        }
        for stall in &report.stalls {
            info!(
                "route: stall of {:.0} ms on {} at {:.1} s, at {:.0}, {:.0} ({:+} entities, \
                 {:+} pipelines)",
                stall.ms,
                report.legs[stall.group].0,
                stall.at,
                stall.xz.x,
                stall.xz.y,
                stall.entities,
                stall.pipelines
            );
        }
        if self.dropped > 0 {
            warn!(
                "route: {} frames did not fit the buffer and are left out",
                self.dropped
            );
        }

        let commit = commit();
        let now = chrono::Local::now();
        let mut header = vec![
            ("commit", commit.clone()),
            ("date", now.format("%Y-%m-%d %H:%M:%S").to_string()),
            (
                "run",
                if self.detailed() {
                    "second (GPU times and counts; frame times disturbed)".to_owned()
                } else {
                    "first (frame times)".to_owned()
                },
            ),
            ("weather seed", self.route.seed.to_string()),
            (
                "fixed load",
                if self.loaded {
                    format!(
                        "{} vehicles, {} characters",
                        self.route.load.vehicles.len(),
                        self.route.load.characters.len()
                    )
                } else {
                    "none".to_owned()
                },
            ),
        ];
        header.extend(conditions.iter().cloned());
        let csv = stats::csv(&header, &self.route, &report, self.detail.as_ref());
        let folder = std::env::var_os(profile::ENV_VAR)
            .map(PathBuf::from)
            .filter(|folder| folder.is_dir())
            .or_else(|| screenshot.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let file = folder.join(format!(
            "route-{}-{commit}{}.csv",
            now.format("%Y%m%d-%H%M%S"),
            if self.detailed() { "-detail" } else { "" }
        ));
        match std::fs::write(&file, csv) {
            Ok(()) => info!("route: written to {}", file.display()),
            Err(error) => error!("route: cannot write {}: {error}", file.display()),
        }
    }
}

/// The commit the game was built from, as far as the working tree it is
/// run in tells: its short hash, with `-dirty` if files are changed.
fn commit() -> String {
    Command::new("git")
        .args(["describe", "--always", "--dirty", "--exclude=*"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|hash| hash.trim().to_owned())
        .filter(|hash| !hash.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// Finds the camera's place for this frame and points the view.
pub(super) fn steer(
    time: Res<Time<Real>>,
    mut run: ResMut<RouteRun>,
    mut look: ResMut<PlayerLook>,
) {
    let now = run.route.sample(run.time(time.elapsed_secs_f64()));
    // On the way the view follows; standing before the start or after a
    // cut it is already where the leg begins.
    run.azimuth = if run.started.is_some() && now.group.is_some() {
        turn_towards(
            run.azimuth,
            now.azimuth,
            run.route.turn_rate * time.delta_secs(),
        )
    } else {
        now.azimuth.rem_euclid(360.0)
    };
    run.now = now;
    // Yaw turns -Z (north) towards -X (west); azimuth turns it east.
    look.yaw = (-run.azimuth).to_radians();
    look.pitch = 0.0;
}

/// Puts the free camera there, at eye height over the ground.
pub(super) fn place(
    mut commands: Commands,
    run: Res<RouteRun>,
    heightmap: Option<Res<Heightmap>>,
    mut mode: ResMut<CameraMode>,
    camera: Single<(Entity, &mut Transform), With<PlayerCamera>>,
) {
    let Some(heightmap) = heightmap else {
        return;
    };
    let (entity, mut transform) = camera.into_inner();
    if *mode != CameraMode::FreeFly {
        commands.entity(entity).remove::<ChildOf>();
        *mode = CameraMode::FreeFly;
    }
    let Sample { xz, eye, floor, .. } = run.now;
    let ground = heightmap.height_at(xz.x, xz.y).max(floor);
    transform.translation = Vec3::new(xz.x, ground + eye, xz.y);
}
