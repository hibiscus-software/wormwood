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

mod path;

use bevy::prelude::*;

use crate::{
    core::tiered_textures::on_disk,
    player::{CameraMode, PlayerCamera, PlayerLook},
    world::terrain::Heightmap,
};

use path::{ROUTE_FILE, Route, Sample, turn_towards};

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
}

impl RouteRun {
    /// Reads the route's file. A run that asks for the route cannot do
    /// without it.
    pub(super) fn load() -> Self {
        let file = on_disk(ROUTE_FILE);
        let text = std::fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let route =
            Route::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        info!(
            "route: {} legs, {:.0} m, {:.1} s",
            route.groups().len(),
            route.length(),
            route.duration()
        );
        let now = route.sample(0.0);
        Self {
            route,
            started: None,
            now,
            azimuth: now.azimuth,
        }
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

    /// Called on every frame after the warm-up: sets the camera off on
    /// the first, and says when the route has been run.
    pub(super) fn tick(&mut self, elapsed: f64) -> bool {
        let started = *self.started.get_or_insert(elapsed);
        (elapsed - started) as f32 >= self.route.duration()
    }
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
