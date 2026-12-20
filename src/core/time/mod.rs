/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! World time: [`WorldClock`], calendar maths and time controls.

pub mod calendar;
mod clock;

use bevy::prelude::*;

pub use clock::WorldClock;

use crate::{app::not_paused, core::Settings, input::Actions};

/// Scrub speed for `[` / `]`, in game hours per real second.
const SCRUB_HOURS_PER_SECOND: f64 = 3.0;

/// Ordering for systems that read the clock: run them after
/// [`TimeSystems::Advance`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimeSystems {
    Advance,
}

pub(super) fn build(app: &mut App) {
    let clock = WorldClock::from_settings(&app.world().resource::<Settings>().time);
    app.insert_resource(clock).add_systems(
        PreUpdate,
        (apply_time_controls, advance_clock.run_if(not_paused))
            .chain()
            .in_set(TimeSystems::Advance)
            .after(crate::input::InputActionSystems),
    );
}

fn advance_clock(time: Res<Time<Real>>, mut clock: ResMut<WorldClock>) {
    clock.advance(time.delta_secs_f64());
}

fn apply_time_controls(
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    mut clock: ResMut<WorldClock>,
) {
    if actions.time_scrub != 0.0 {
        let hours = actions.time_scrub as f64 * SCRUB_HOURS_PER_SECOND * time.delta_secs_f64();
        clock.advance_game_seconds(hours * 3600.0);
    }
    if actions.day_step != 0 {
        clock.advance_game_seconds(actions.day_step as f64 * clock::SECONDS_PER_DAY);
    }
    if actions.toggle_time_pause {
        clock.paused = !clock.paused;
        info!("world clock paused: {}", clock.paused);
    }
    if actions.time_slower || actions.time_faster {
        let factor = if actions.time_faster { 2.0 } else { 0.5 };
        clock.time_scale = (clock.time_scale * factor)
            .clamp(WorldClock::MIN_TIME_SCALE, WorldClock::MAX_TIME_SCALE);
        info!(
            "time scale x{} (one game day = {:.2} real hours)",
            clock.time_scale,
            clock.real_day_length_hours()
        );
    }
}
