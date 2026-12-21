/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Unattended capture run for benchmarks and documentation screenshots.
//!
//! Set `WORMWOOD_CAPTURE=<path.png>` to let the game warm up, measure frame
//! times, log a summary, save a screenshot to `<path.png>` and exit. The F3
//! overlay is shown so the screenshot carries the numbers. Turn vsync off (settings
//! menu, or `video: (vsync: false)` in `assets/settings.ron`) to measure
//! uncapped frame times.
//!
//! `WORMWOOD_CAPTURE_TIME=<hours>` also sets the local time of day and pauses
//! the clock, so screenshots show an exact hour. Player input is ignored
//! during a capture; `WORMWOOD_CAPTURE_VIEW=<azimuth>,<pitch>` (degrees,
//! azimuth clockwise from north) fixes the view direction, and
//! `WORMWOOD_CAPTURE_PAN=<degrees per second>` turns it steadily (to show
//! ghosting in the screenshot).
//!
//! `WORMWOOD_CAPTURE_MENU=pause` (or `settings`, `settings/graphics`,
//! `settings/audio`, `settings/controls`) opens that menu (and tab) once the
//! game is running, for UI screenshots.
//!
//! `WORMWOOD_CAPTURE_POS=<x>,<z>,<height>` detaches the camera into free-fly
//! at world X, Z (metres) and that height above the terrain, for fly-camera
//! shots.
//!
//! `WORMWOOD_CAPTURE_WEATHER=<preset>` (clear, scattered, broken, overcast,
//! low-overcast, fog, rain, showers, thunderstorm) holds that weather
//! instead of the simulated one. `WORMWOOD_CAPTURE_WIND=<m/s>[,<gustiness>]`
//! forces the mean wind at 2 m (and its gustiness).
//! `WORMWOOD_CAPTURE_WEATHER_PANEL=1` opens the weather panel (F4).
//!
//! `WORMWOOD_CAPTURE_SIZE=<width>x<height>` renders the game into an
//! offscreen image of that size and saves that instead of the window, so
//! budgets can be measured at resolutions larger than the monitor (the
//! window then stays black and the F3 overlay is not drawn).
//!
//! The summary also gives GPU time per frame from render-pass timestamp
//! queries, which unlike wall-clock frame time is immune to the compositor
//! pacing an unfocused window, plus the most expensive passes.

use std::{collections::BTreeMap, path::PathBuf};

use bevy::{
    camera::RenderTarget,
    diagnostic::{DiagnosticPath, DiagnosticsStore},
    prelude::*,
    render::{
        diagnostic::RenderDiagnosticsPlugin,
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
};

use bevy_seedling::diagnostics::AudioDiagnosticsPlugin;

use super::overlay::DebugOverlay;
use crate::{
    app::PauseState,
    core::time::{TimeSystems, WorldClock},
    input::{Actions, InputActionSystems},
    player::{CameraMode, PlayerCamera, PlayerLook},
    render::MainCamera,
    ui::{
        PauseScreen,
        menus::settings::{ActiveSettingsTab, SettingsTab},
    },
    weather::{
        WeatherPreset,
        simulation::{Field, WeatherControl},
    },
    world::grass::render::stats::GrassReport,
    world::terrain::Heightmap,
};

const ENV_VAR: &str = "WORMWOOD_CAPTURE";
const TIME_ENV_VAR: &str = "WORMWOOD_CAPTURE_TIME";
const VIEW_ENV_VAR: &str = "WORMWOOD_CAPTURE_VIEW";
const MENU_ENV_VAR: &str = "WORMWOOD_CAPTURE_MENU";
const POS_ENV_VAR: &str = "WORMWOOD_CAPTURE_POS";
const SIZE_ENV_VAR: &str = "WORMWOOD_CAPTURE_SIZE";
const WEATHER_ENV_VAR: &str = "WORMWOOD_CAPTURE_WEATHER";
const PAN_ENV_VAR: &str = "WORMWOOD_CAPTURE_PAN";
const WIND_ENV_VAR: &str = "WORMWOOD_CAPTURE_WIND";
const PANEL_ENV_VAR: &str = "WORMWOOD_CAPTURE_WEATHER_PANEL";

/// Which menu a capture opens.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureMenu {
    Pause,
    Settings(SettingsTab),
}
/// Frames ignored while shaders compile and TAA history fills.
const WARMUP_FRAMES: usize = 300;
const MEASURED_FRAMES: usize = 1200;
/// Frames to wait after the screenshot is saved before exiting, and the
/// most to wait for it (an offscreen readback can take many frames).
const EXIT_DELAY_FRAMES: usize = 5;
const SCREENSHOT_TIMEOUT_FRAMES: usize = 600;

#[derive(Resource, Debug)]
struct CaptureRun {
    path: PathBuf,
    time_of_day: Option<f64>,
    weather: Option<WeatherPreset>,
    /// Forced mean wind speed and gustiness.
    wind: Option<(f32, Option<f32>)>,
    /// Open the weather panel.
    weather_panel: bool,
    /// Azimuth and pitch in degrees.
    view: Option<(f32, f32)>,
    /// Azimuth turn, degrees per real second.
    pan: f32,
    /// Free-fly camera at world X, Z and height above the terrain.
    position: Option<Vec3>,
    /// Offscreen render size, and the image once created.
    size: Option<UVec2>,
    target: Option<Handle<Image>>,
    frame: usize,
    samples_ms: Vec<f64>,
    /// GPU milliseconds per frame, summed over top-level render passes.
    gpu_samples_ms: Vec<f64>,
    /// Summed GPU milliseconds per top-level pass over the measured frames.
    gpu_passes_ms: BTreeMap<String, f64>,
    /// Frame on which the screenshot was saved.
    saved_at: Option<usize>,
}

/// Passes listed by name in the summary.
const LISTED_PASSES: usize = 24;

pub(super) fn build(app: &mut App) {
    let Some(path) = std::env::var_os(ENV_VAR) else {
        return;
    };
    let time_of_day = std::env::var(TIME_ENV_VAR).ok().map(|hours| {
        hours
            .trim()
            .parse::<f64>()
            .unwrap_or_else(|_| panic!("{TIME_ENV_VAR} must be hours, got {hours:?}"))
    });
    let view = std::env::var(VIEW_ENV_VAR).ok().map(|view| {
        let parsed: Vec<f32> = view
            .split(',')
            .map(|part| part.trim().parse::<f32>())
            .collect::<Result<_, _>>()
            .unwrap_or_else(|_| panic!("{VIEW_ENV_VAR} must be <azimuth>,<pitch>, got {view:?}"));
        match parsed[..] {
            [azimuth, pitch] => (azimuth, pitch),
            _ => panic!("{VIEW_ENV_VAR} must be <azimuth>,<pitch>, got {view:?}"),
        }
    });
    let position = std::env::var(POS_ENV_VAR).ok().map(|pos| {
        let parsed: Vec<f32> = pos
            .split(',')
            .map(|part| part.trim().parse::<f32>())
            .collect::<Result<_, _>>()
            .unwrap_or_else(|_| panic!("{POS_ENV_VAR} must be <x>,<z>,<height>, got {pos:?}"));
        match parsed[..] {
            [x, z, height] => Vec3::new(x, height, z),
            _ => panic!("{POS_ENV_VAR} must be <x>,<z>,<height>, got {pos:?}"),
        }
    });
    let size = std::env::var(SIZE_ENV_VAR).ok().map(|size| {
        let parsed: Vec<u32> = size
            .split('x')
            .map(|part| part.trim().parse::<u32>())
            .collect::<Result<_, _>>()
            .unwrap_or_else(|_| panic!("{SIZE_ENV_VAR} must be <width>x<height>, got {size:?}"));
        match parsed[..] {
            [width, height] if width > 0 && height > 0 => UVec2::new(width, height),
            _ => panic!("{SIZE_ENV_VAR} must be <width>x<height>, got {size:?}"),
        }
    });
    let weather = std::env::var(WEATHER_ENV_VAR).ok().map(|name| {
        WeatherPreset::from_name(&name)
            .unwrap_or_else(|| panic!("{WEATHER_ENV_VAR} must name a weather preset, got {name:?}"))
    });
    let wind = std::env::var(WIND_ENV_VAR).ok().map(|wind| {
        let parsed: Vec<f32> = wind
            .split(',')
            .map(|part| part.trim().parse::<f32>())
            .collect::<Result<_, _>>()
            .unwrap_or_else(|_| panic!("{WIND_ENV_VAR} must be <m/s>[,<gustiness>], got {wind:?}"));
        match parsed[..] {
            [speed] => (speed, None),
            [speed, gustiness] => (speed, Some(gustiness)),
            _ => panic!("{WIND_ENV_VAR} must be <m/s>[,<gustiness>], got {wind:?}"),
        }
    });
    let pan = std::env::var(PAN_ENV_VAR).map_or(0.0, |pan| {
        pan.trim()
            .parse::<f32>()
            .unwrap_or_else(|_| panic!("{PAN_ENV_VAR} must be degrees per second, got {pan:?}"))
    });
    let menu = std::env::var(MENU_ENV_VAR)
        .ok()
        .map(|menu| match menu.trim() {
            "pause" => CaptureMenu::Pause,
            "settings" | "settings/video" => CaptureMenu::Settings(SettingsTab::Video),
            "settings/graphics" => CaptureMenu::Settings(SettingsTab::Graphics),
            "settings/audio" => CaptureMenu::Settings(SettingsTab::Audio),
            "settings/controls" => CaptureMenu::Settings(SettingsTab::Controls),
            _ => panic!(
                "{MENU_ENV_VAR} must be pause, settings or settings/<video|graphics|audio|controls>, \
                 got {menu:?}"
            ),
        });
    if let Some(menu) = menu {
        app.insert_resource(menu)
            .add_systems(Update, open_menu.run_if(state_exists::<PauseState>));
    }
    app.add_plugins(RenderDiagnosticsPlugin)
        .insert_resource(CaptureRun {
            path: path.into(),
            time_of_day,
            weather,
            wind,
            weather_panel: std::env::var_os(PANEL_ENV_VAR).is_some(),
            view,
            pan,
            position,
            size,
            target: None,
            frame: 0,
            samples_ms: Vec::with_capacity(MEASURED_FRAMES),
            gpu_samples_ms: Vec::with_capacity(MEASURED_FRAMES),
            gpu_passes_ms: BTreeMap::new(),
            saved_at: None,
        })
        .add_systems(
            PreUpdate,
            hold_input
                .after(InputActionSystems)
                .before(TimeSystems::Advance),
        )
        .add_systems(Last, run_capture)
        .add_systems(Update, (place_camera, offscreen_target));
}

/// Moves the camera to the requested free-fly position once the terrain
/// exists (and keeps it there).
fn place_camera(
    mut commands: Commands,
    run: Res<CaptureRun>,
    heightmap: Option<Res<Heightmap>>,
    mut mode: ResMut<CameraMode>,
    camera: Single<(Entity, &mut Transform), With<PlayerCamera>>,
) {
    let (Some(position), Some(heightmap)) = (run.position, heightmap) else {
        return;
    };
    let (entity, mut transform) = camera.into_inner();
    if *mode != CameraMode::FreeFly {
        commands.entity(entity).remove::<ChildOf>();
        *mode = CameraMode::FreeFly;
    }
    let ground = heightmap.height_at(position.x, position.z);
    transform.translation = Vec3::new(position.x, ground + position.y, position.z);
}

/// Points the main camera at an offscreen image of the requested size.
fn offscreen_target(
    mut commands: Commands,
    mut run: ResMut<CaptureRun>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<Entity, With<MainCamera>>,
) {
    let Some(size) = run.size else {
        return;
    };
    if run.target.is_some() {
        return;
    }
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let handle = images.add(image);
    commands
        .entity(*camera)
        .insert(RenderTarget::Image(handle.clone().into()));
    info!("capture: rendering offscreen at {}x{}", size.x, size.y);
    run.target = Some(handle);
}

/// Opens the requested menu and keeps it open.
fn open_menu(
    menu: Res<CaptureMenu>,
    pause: Res<State<PauseState>>,
    screen: Option<Res<State<PauseScreen>>>,
    mut next_pause: ResMut<NextState<PauseState>>,
    mut next_screen: ResMut<NextState<PauseScreen>>,
    mut tab: ResMut<ActiveSettingsTab>,
) {
    match (pause.get(), screen.as_deref().map(State::get), *menu) {
        (PauseState::Running, ..) => next_pause.set(PauseState::Paused),
        (PauseState::Paused, Some(PauseScreen::Main), CaptureMenu::Settings(_)) => {
            next_screen.set(PauseScreen::Settings)
        }
        (PauseState::Paused, Some(PauseScreen::Settings), CaptureMenu::Settings(which)) => {
            tab.set_if_neq(ActiveSettingsTab(which));
        }
        _ => {}
    }
}

/// Keeps stray mouse and keyboard input out of the capture.
fn hold_input(
    run: Res<CaptureRun>,
    time: Res<Time<Real>>,
    mut actions: ResMut<Actions>,
    mut look: ResMut<PlayerLook>,
) {
    *actions = Actions::default();
    // Opens the weather panel once (frame 0 here, the run counts in Last).
    actions.toggle_weather_panel = run.weather_panel && run.frame == 1;
    if let Some((azimuth, pitch)) = run.view {
        let azimuth = azimuth + run.pan * time.elapsed_secs();
        // Yaw turns -Z (north) towards -X (west); azimuth turns it east.
        look.yaw = (-azimuth).to_radians();
        look.pitch = pitch.to_radians();
    }
}

fn run_capture(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut run: ResMut<CaptureRun>,
    mut exit: MessageWriter<AppExit>,
    mut overlay: Query<&mut Visibility, With<DebugOverlay>>,
    (mut clock, mut weather): (ResMut<WorldClock>, ResMut<WeatherControl>),
    diagnostics: Res<DiagnosticsStore>,
) {
    run.frame += 1;
    let frame = run.frame;
    if frame == 1 {
        for mut visibility in &mut overlay {
            *visibility = Visibility::Inherited;
        }
        if let Some(hours) = run.time_of_day {
            clock.set_time_of_day(hours);
            clock.paused = true;
        }
        if let Some(preset) = run.weather {
            weather.hold(preset);
        }
        if let Some((speed, gustiness)) = run.wind {
            weather.overrides.set(Field::WindSpeed, Some(speed));
            weather.overrides.set(Field::Gustiness, gustiness);
        }
    }
    if frame > WARMUP_FRAMES && frame <= WARMUP_FRAMES + MEASURED_FRAMES {
        run.samples_ms.push(time.delta_secs_f64() * 1000.0);
        // Top-level passes only (`render/<pass>/elapsed_gpu`): nested spans
        // are already inside their parent's time.
        let mut total = 0.0;
        for diagnostic in diagnostics.iter() {
            let components: Vec<&str> = diagnostic.path().components().collect();
            if let (["render", pass, "elapsed_gpu"], Some(value)) =
                (components.as_slice(), diagnostic.value())
            {
                total += value;
                *run.gpu_passes_ms.entry((*pass).to_owned()).or_default() += value;
            }
        }
        run.gpu_samples_ms.push(total);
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
        let frames = run.gpu_samples_ms.len() as f64;
        let gpu_mean = run.gpu_samples_ms.iter().sum::<f64>() / frames;
        let mut passes: Vec<(&String, f64)> = run
            .gpu_passes_ms
            .iter()
            .map(|(pass, ms)| (pass, ms / frames))
            .collect();
        passes.sort_by(|a, b| b.1.total_cmp(&a.1));
        let listed: Vec<String> = passes
            .iter()
            .take(LISTED_PASSES)
            .map(|(pass, ms)| format!("{pass} {ms:.3}"))
            .collect();
        info!("capture gpu: mean {gpu_mean:.3} ms; {}", listed.join(", "));
        // Share of real time the audio thread spends rendering (Firewheel's
        // own profiling, averaged by the diagnostic's history).
        let audio = |path: &DiagnosticPath| diagnostics.get(path).and_then(|d| d.average());
        if let Some(block) = audio(&AudioDiagnosticsPlugin::AUDIO_BLOCK) {
            info!(
                "capture audio: {block:.2}% of the audio thread ({:.2}% graph overhead)",
                audio(&AudioDiagnosticsPlugin::AUDIO_GRAPH_OVERHEAD).unwrap_or(f64::NAN)
            );
        }
        commands.insert_resource(GrassReport);
        let screenshot = match &run.target {
            Some(image) => Screenshot::image(image.clone()),
            None => Screenshot::primary_window(),
        };
        commands
            .spawn(screenshot)
            .observe(save_to_disk(run.path.clone()))
            .observe(|_: On<ScreenshotCaptured>, mut run: ResMut<CaptureRun>| {
                run.saved_at = Some(run.frame);
            });
    }
    let measured = WARMUP_FRAMES + MEASURED_FRAMES;
    let saved = run
        .saved_at
        .is_some_and(|at| frame >= at + EXIT_DELAY_FRAMES);
    if frame > measured && (saved || frame == measured + SCREENSHOT_TIMEOUT_FRAMES) {
        if !saved {
            error!("capture: screenshot not saved after {SCREENSHOT_TIMEOUT_FRAMES} frames");
        }
        exit.write(AppExit::Success);
    }
}
