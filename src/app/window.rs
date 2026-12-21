/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Primary window configuration, and keeping it in step with the video
//! settings (display mode, resolution, vsync).

use bevy::{
    prelude::*,
    window::{
        Monitor, MonitorSelection, PresentMode, PrimaryMonitor, PrimaryWindow, VideoMode,
        VideoModeSelection, WindowMode, WindowPosition,
    },
};

use crate::core::{DisplayMode, Settings, VideoSettings};

pub fn window_plugin(settings: &Settings) -> WindowPlugin {
    let video = &settings.video;
    let mut window = Window {
        title: "wormwood".into(),
        resolution: (video.resolution.x, video.resolution.y).into(),
        present_mode: present_mode(video.vsync),
        position: WindowPosition::Centered(MonitorSelection::Primary),
        ..default()
    };
    // The monitor's video modes are not known yet: fullscreen starts in the
    // current mode and `apply_video` picks the exact one once they are.
    window.mode = window_mode(video, None);
    WindowPlugin {
        primary_window: Some(window),
        ..default()
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        apply_video
            .run_if(resource_changed::<Settings>.or_else(any_match_filter::<Added<Monitor>>)),
    );
}

fn present_mode(vsync: bool) -> PresentMode {
    if vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    }
}

/// The window mode for the settings, given the monitor's video modes.
fn window_mode(video: &VideoSettings, modes: Option<&[VideoMode]>) -> WindowMode {
    match video.display_mode {
        DisplayMode::Windowed => WindowMode::Windowed,
        DisplayMode::Borderless => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        DisplayMode::Fullscreen => {
            // The fastest refresh at the chosen size, or the desktop's mode
            // if the monitor does not offer that size.
            let selection = modes
                .and_then(|modes| {
                    modes
                        .iter()
                        .filter(|mode| mode.physical_size == video.resolution)
                        .max_by_key(|mode| (mode.refresh_rate_millihertz, mode.bit_depth))
                })
                .map_or(VideoModeSelection::Current, |mode| {
                    VideoModeSelection::Specific(*mode)
                });
            WindowMode::Fullscreen(MonitorSelection::Current, selection)
        }
    }
}

/// Applies changed video settings to the window. Other settings changes
/// leave the window alone.
fn apply_video(
    settings: Res<Settings>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    monitors: Query<&Monitor, With<PrimaryMonitor>>,
    mut applied: Local<Option<(VideoSettings, bool)>>,
) {
    let monitor = monitors.single().ok();
    let key = (settings.video.clone(), monitor.is_some());
    if applied.as_ref() == Some(&key) {
        return;
    }
    let first = applied.is_none();
    *applied = Some(key);
    let video = &settings.video;

    let mode = window_mode(video, monitor.map(|m| m.video_modes.as_slice()));
    if window.mode != mode {
        // Back to a window: centre it rather than keep the fullscreen origin.
        if mode == WindowMode::Windowed && !first {
            window.position = WindowPosition::Centered(MonitorSelection::Current);
        }
        window.mode = mode;
    }
    if video.display_mode == DisplayMode::Windowed {
        let size = monitor.map_or(video.resolution, |m| {
            video.resolution.min(m.physical_size())
        });
        if window.resolution.physical_size() != size {
            window.resolution.set_physical_resolution(size.x, size.y);
        }
    }
    let present = present_mode(video.vsync);
    if window.present_mode != present {
        window.present_mode = present;
    }
}
