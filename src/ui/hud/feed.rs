/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Keeps the HUD's resources current from the game: the compass from the
//! main camera, the status block from the world clock and the weather.
//! Season stays autumn until seasons exist (the world is set in October).

use bevy::{prelude::*, transform::TransformSystems};

use super::{
    compass::{CompassHeading, heading_from_forward},
    status::{HudStatus, Season, Weather},
};
use crate::{core::time::WorldClock, render::MainCamera, sky::WeatherState};

/// Cover from which the sky reads as overcast rather than clear.
const OVERCAST_COVER: f32 = 0.5;

pub(super) fn build(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (heading, status).after(TransformSystems::Propagate),
    );
}

/// Where the main camera looks: north is -Z, east +X.
fn heading(
    camera: Option<Single<&GlobalTransform, With<MainCamera>>>,
    mut compass: ResMut<CompassHeading>,
) {
    let Some(camera) = camera else {
        return;
    };
    let forward = camera.forward();
    // Looking straight up or down there is no heading; keep the last one.
    if forward.xz().length_squared() < 1e-6 {
        return;
    }
    let value = CompassHeading(heading_from_forward(*forward));
    compass.set_if_neq(value);
}

fn status(clock: Res<WorldClock>, weather: Option<Res<WeatherState>>, mut hud: ResMut<HudStatus>) {
    let local = clock.local();
    let weather = weather.map_or(Weather::Clear, |state| {
        let now = &state.current;
        if now.standing_mist > 0.0 {
            Weather::Fog
        } else if now.cover >= OVERCAST_COVER {
            Weather::Overcast
        } else {
            Weather::Clear
        }
    });
    let value = HudStatus {
        hour: local.hour() as u8,
        minute: local.minute() as u8,
        day: local.day as u8,
        month: local.month as u8,
        weather,
        season: Season::Autumn,
    };
    hud.set_if_neq(value);
}
