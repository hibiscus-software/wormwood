/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The clock of the load profile: seconds since the process started, and a
//! guard that reports how long a piece of startup work took.
//!
//! Off unless `WORMWOOD_PROFILE` is set; then every [`span`] that lasts a
//! millisecond or more is logged with the wall time it ended at. What is
//! reported besides (assets, pipelines, frame counts) lives in
//! `debug::profile`.

use std::{sync::OnceLock, time::Instant};

use bevy::prelude::*;

/// Set to anything to turn the load profile on.
pub const ENV_VAR: &str = "WORMWOOD_PROFILE";

/// Spans shorter than this are not reported, milliseconds.
const SHORTEST_SPAN_MS: f64 = 1.0;

static START: OnceLock<Instant> = OnceLock::new();
static ENABLED: OnceLock<bool> = OnceLock::new();

/// Starts the clock. Call first thing in `main`.
pub fn start() {
    START.get_or_init(Instant::now);
}

/// Whether the load profile is on.
pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os(ENV_VAR).is_some())
}

/// Seconds since [`start`].
pub fn seconds() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Logs a moment of the load, with the wall time it happened at.
pub fn mark(what: &str) {
    if enabled() {
        info!("profile: {:8.3} s  {what}", seconds());
    }
}

/// Times a piece of startup work from here to the end of the scope.
#[must_use = "the span ends when the guard is dropped"]
pub fn span(name: &'static str) -> Span {
    Span {
        name,
        started: enabled().then(Instant::now),
    }
}

/// See [`span`].
pub struct Span {
    name: &'static str,
    started: Option<Instant>,
}

impl Drop for Span {
    fn drop(&mut self) {
        let Some(started) = self.started else {
            return;
        };
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        if ms >= SHORTEST_SPAN_MS {
            info!(
                "profile: {:8.3} s  {} took {ms:.1} ms",
                seconds(),
                self.name
            );
        }
    }
}
