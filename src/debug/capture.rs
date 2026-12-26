/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Unattended capture run for benchmarks and documentation screenshots.
//!
//! Set `WORMWOOD_CAPTURE=<path.png>` to let the game warm up, measure frame
//! times, log a summary, save a screenshot to `<path.png>` and exit. The
//! run's frames (warm-up, measurement, a film's, a script's) are counted
//! from the frame play begins: the loading screen is not part of them. The F3
//! overlay is shown so the screenshot carries the numbers. Turn vsync off (settings
//! menu, or `video: (vsync: false)` in `assets/settings.ron`) to measure
//! uncapped frame times.
//!
//! `WORMWOOD_CAPTURE_TIME=<hours>` also sets the local time of day and pauses
//! the clock, so screenshots show an exact hour. Player input is ignored
//! during a capture; `WORMWOOD_CAPTURE_VIEW=<azimuth>,<pitch>` (degrees,
//! azimuth clockwise from north) fixes the view direction, and
//! `WORMWOOD_CAPTURE_PAN=<degrees per second>[,<pitch per second>]` turns
//! it steadily (to show ghosting in the screenshot); the second number
//! tilts it as well, upwards if positive.
//!
//! `WORMWOOD_CAPTURE_MENU=pause` (or `settings`, `settings/graphics`,
//! `settings/audio`, `settings/controls`, `settings/interface`) opens that
//! menu (and tab) once the game is running, for UI screenshots.
//! `WORMWOOD_CAPTURE_OVERLAY=0` leaves the F3 overlay off, so the HUD under
//! it can be seen.
//!
//! `WORMWOOD_CAPTURE_POS=<x>,<z>,<height>` detaches the camera into free-fly
//! at world X, Z (metres) and that height above the terrain, for fly-camera
//! shots.
//!
//! `WORMWOOD_CAPTURE_WEATHER=<preset>` (clear, scattered, broken, overcast,
//! low-overcast, fog, rain, showers, thunderstorm) holds that weather
//! instead of the simulated one. `WORMWOOD_CAPTURE_WIND=<m/s>[,<gustiness>]`
//! forces the mean wind at 2 m (and its gustiness).
//! `WORMWOOD_CAPTURE_RAIN=<mm/h>` forces the precipitation rate and
//! `WORMWOOD_CAPTURE_WETNESS=<0..1>` how wet the ground is.
//! `WORMWOOD_CAPTURE_DRYING=<hours>` starts the surfaces as they stand that
//! long after soaking rain has stopped, dried by the capture's weather and
//! light (the wetness model run forward, not an override).
//! `WORMWOOD_CAPTURE_WEATHER_PANEL=1` opens the weather panel (F4).
//! `WORMWOOD_CAPTURE_STORM=<along>,<across>[,<phase>[,<intensity>]]` places
//! one storm cell and stops the weather from making its own: `along`
//! kilometres short of its nearest point to the camera (negative: past
//! it), `across` kilometres to the right of its track, at a phase of its
//! life (0 to 1, default 0.5) and an intensity (0 to 1, default 0.9).
//! `WORMWOOD_CAPTURE_LIGHTNING=<ground|cloud>,<metres>[,<age>[,<seed>]]`
//! holds one flash that far in front of the camera at `age` seconds after
//! it began (default: the frame of its first stroke), and stops the cells
//! from flashing: a ground strike, or a flash inside the cloud above that
//! place.
//!
//! `WORMWOOD_CAPTURE_SIZE=<width>x<height>` renders the game into an
//! offscreen image of that size and saves that instead of the window, so
//! budgets can be measured at resolutions larger than the monitor (the
//! window then stays black and the F3 overlay is not drawn). Each frame
//! then waits for the GPU to finish the frame before it, as a window's
//! swap chain makes it, so the frame time is the whole frame's.
//!
//! The summary also gives GPU time per frame from render-pass timestamp
//! queries, which unlike wall-clock frame time is immune to the compositor
//! pacing an unfocused window, plus the most expensive passes.
//!
//! `WORMWOOD_FILM=<directory>` makes the run a film of the player doing
//! what a script says (`debug::film`); give it frames enough
//! (`WORMWOOD_CAPTURE_FRAMES`) to outlast the script.
//!
//! For judging the sky (docs/decisions/0014-sky-realism.md):
//!
//! - `WORMWOOD_CAPTURE_SHOT=<shot>` picks a fixed view: `ground10` and
//!   `ground45` (from the ground, 10° and 45° up), `zenith` (straight up),
//!   `above` (300 m above the deck top, 20° down) and `bench` (8° up, the
//!   budget view). All face azimuth 30° (away from the sun at 08:00 to
//!   17:00 in October); `WORMWOOD_CAPTURE_VIEW` overrides the direction.
//!   The four views of the performance work
//!   (docs/decisions/0018-performance.md): `field` (the open field from
//!   the spawn point), `edge` (the forest edge from 60 m), `forest` (inside
//!   the forest), `farbank` (on the slice, from the south bank of the
//!   Tysna across the river to forest 360 m off) and `walk` (60 s at eye height from the field into the
//!   forest; the measurement lasts the walk, not a frame count, and with
//!   `WORMWOOD_CAPTURE_WARMUP=0` it starts as play does). `route` is the
//!   benchmark route across the slice (`debug::route`): it lasts the
//!   route, and where the run does not say otherwise it sets its own
//!   standard conditions. It reports each leg and writes a file under the
//!   folder `WORMWOOD_PROFILE` names; `WORMWOOD_CAPTURE_ROUTE_DETAIL=1`
//!   makes it the second run, which also times the GPU's passes and
//!   counts what each view holds at the end of each leg, and
//!   `WORMWOOD_CAPTURE_ROUTE_LOAD=1` parks three vehicles and stands four
//!   walking characters beside its `town` leg.
//! - `WORMWOOD_CAPTURE_EV=<stops>` offsets the exposure (−1 is a stop
//!   darker).
//! - `WORMWOOD_CAPTURE_QUALITY=<tier>[,<feature>:<tier>…]` sets every
//!   feature's tier (Low, Medium, High, Ultra), then single features
//!   (`textures`, `shadows`, `grass`, `fog`, `clouds`, `weather`), without touching
//!   the settings file.
//! - `WORMWOOD_CAPTURE_WARMUP=<frames>` and `WORMWOOD_CAPTURE_FRAMES=<frames>`
//!   change the warm-up (300) and measured (1200) frame counts.
//! - `WORMWOOD_CAPTURE_CLOCK=run` keeps the clock running at the settings'
//!   speed after `WORMWOOD_CAPTURE_TIME` sets it.
//! - `WORMWOOD_CAPTURE_DISPLAY=<windowed|borderless|fullscreen>`,
//!   `WORMWOOD_CAPTURE_RESOLUTION=<width>x<height>` and
//!   `WORMWOOD_CAPTURE_VSYNC=<0|1>` set the window for the run.
//! - `WORMWOOD_CAPTURE_TRACE=<path.csv>` writes every measured frame: CPU
//!   frame time, GPU total and each top-level pass.
//! - `WORMWOOD_CAPTURE_RAW=1` turns off tone mapping, bloom, grain, vignette
//!   and grading, so a debug view's values reach the image unchanged (as
//!   sRGB-encoded linear values).

use std::{collections::BTreeMap, path::PathBuf};

use bevy::{
    camera::RenderTarget,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    diagnostic::{DiagnosticPath, DiagnosticsStore},
    ecs::{entity::Entities, system::SystemParam},
    platform::time::Instant,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        diagnostic::RenderDiagnosticsPlugin,
        render_resource::{PollType, TextureFormat, TextureUsages},
        renderer::RenderDevice,
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    window::PrimaryWindow,
};

use bevy_seedling::diagnostics::AudioDiagnosticsPlugin;

use super::{
    film,
    overlay::DebugOverlay,
    profile::{FrameCounts, FrameReport},
    route::{self, RouteRun},
};
use crate::{
    app::{PauseState, Play},
    core::{
        CloudQuality, DisplayMode, FogQuality, GradingSettings, GraphicsQuality, GrassQuality,
        Settings, ShadowQuality, TextureQuality, WaterQuality, WeatherQuality,
        time::{TimeSystems, WorldClock},
    },
    input::{Actions, InputOverrideSystems, Unattended},
    player::{CameraMode, PlayerCamera, PlayerLook},
    render::{MainCamera, RenderProgress},
    sky::ExposureBias,
    ui::{
        PauseScreen,
        menus::settings::{ActiveSettingsTab, SettingsTab},
    },
    weather::{
        WeatherPreset, WeatherState,
        simulation::{Field, WeatherControl},
        storm::{
            Lightning, StormCells,
            lightning::{Flash, debug_strike},
        },
        wetness::DriedFor,
    },
    world::grass::render::stats::GrassReport,
    world::map::{MapChoice, MapDef},
    world::terrain::Heightmap,
};

const ENV_VAR: &str = "WORMWOOD_CAPTURE";
const TIME_ENV_VAR: &str = "WORMWOOD_CAPTURE_TIME";
const VIEW_ENV_VAR: &str = "WORMWOOD_CAPTURE_VIEW";
const MENU_ENV_VAR: &str = "WORMWOOD_CAPTURE_MENU";
const OVERLAY_ENV_VAR: &str = "WORMWOOD_CAPTURE_OVERLAY";
const POS_ENV_VAR: &str = "WORMWOOD_CAPTURE_POS";
const SIZE_ENV_VAR: &str = "WORMWOOD_CAPTURE_SIZE";
const WEATHER_ENV_VAR: &str = "WORMWOOD_CAPTURE_WEATHER";
const PAN_ENV_VAR: &str = "WORMWOOD_CAPTURE_PAN";
const WIND_ENV_VAR: &str = "WORMWOOD_CAPTURE_WIND";
const PANEL_ENV_VAR: &str = "WORMWOOD_CAPTURE_WEATHER_PANEL";
const RAIN_ENV_VAR: &str = "WORMWOOD_CAPTURE_RAIN";
const WETNESS_ENV_VAR: &str = "WORMWOOD_CAPTURE_WETNESS";
const DRYING_ENV_VAR: &str = "WORMWOOD_CAPTURE_DRYING";
const STORM_ENV_VAR: &str = "WORMWOOD_CAPTURE_STORM";
const LIGHTNING_ENV_VAR: &str = "WORMWOOD_CAPTURE_LIGHTNING";
const SHOT_ENV_VAR: &str = "WORMWOOD_CAPTURE_SHOT";
const EV_ENV_VAR: &str = "WORMWOOD_CAPTURE_EV";
const QUALITY_ENV_VAR: &str = "WORMWOOD_CAPTURE_QUALITY";
const WARMUP_ENV_VAR: &str = "WORMWOOD_CAPTURE_WARMUP";
const FRAMES_ENV_VAR: &str = "WORMWOOD_CAPTURE_FRAMES";
const CLOCK_ENV_VAR: &str = "WORMWOOD_CAPTURE_CLOCK";
const DISPLAY_ENV_VAR: &str = "WORMWOOD_CAPTURE_DISPLAY";
const RESOLUTION_ENV_VAR: &str = "WORMWOOD_CAPTURE_RESOLUTION";
const VSYNC_ENV_VAR: &str = "WORMWOOD_CAPTURE_VSYNC";
const TRACE_ENV_VAR: &str = "WORMWOOD_CAPTURE_TRACE";
const RAW_ENV_VAR: &str = "WORMWOOD_CAPTURE_RAW";

/// The benchmark route's shot, and the conditions it is run under where
/// the run does not set them (handoff 08e).
const ROUTE_SHOT: &str = "route";
const ROUTE_DETAIL_ENV_VAR: &str = "WORMWOOD_CAPTURE_ROUTE_DETAIL";
const ROUTE_CONDITIONS: [(&str, &str); 7] = [
    (QUALITY_ENV_VAR, "High"),
    (DISPLAY_ENV_VAR, "borderless"),
    (RESOLUTION_ENV_VAR, "1920x1080"),
    (VSYNC_ENV_VAR, "0"),
    (TIME_ENV_VAR, "13"),
    (WEATHER_ENV_VAR, "clear"),
    (OVERLAY_ENV_VAR, "0"),
];

/// A variable of the run, or on the benchmark route its standard value.
fn condition(var: &str, routed: bool) -> Option<String> {
    std::env::var(var).ok().or_else(|| {
        ROUTE_CONDITIONS
            .iter()
            .find(|(name, _)| routed && *name == var)
            .map(|(_, value)| (*value).to_owned())
    })
}

/// Azimuth of the fixed shots, degrees: away from the October sun all day.
const SHOT_AZIMUTH: f32 = 30.0;
/// Height of the `above` shot over the deck top, metres.
const ABOVE_DECK: f32 = 300.0;

/// Which menu a capture opens.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureMenu {
    Pause,
    Settings(SettingsTab),
}
/// Frames ignored while shaders compile and TAA history fills.
const WARMUP_FRAMES: usize = 300;
const MEASURED_FRAMES: usize = 1200;

/// A fixed view: direction, for `above` a height over the deck top, and
/// for the performance views a place to stand or a path to walk.
struct Shot {
    view: (f32, f32),
    above_deck: Option<f32>,
    /// World X, height above the terrain, world Z.
    position: Option<Vec3>,
    walk: Option<Walk>,
}

/// A straight walk at eye height over the terrain.
#[derive(Clone, Copy, Debug)]
struct Walk {
    from: Vec2,
    to: Vec2,
    seconds: f32,
}

/// The performance views. The forest closes the north of the map from
/// about z = -150 (`vegetation::placement::land`).
const EDGE_VIEW: Vec2 = Vec2::new(0.0, -90.0);
const FOREST_VIEW: Vec2 = Vec2::new(-40.0, -205.0);
/// On the slice: the south bank of the Tysna in the west of the map. The
/// river is some 80 m wide here; the forest beyond the wet meadow begins
/// about 360 m to the north.
const FARBANK_VIEW: Vec2 = Vec2::new(-800.0, -385.0);
const WALK: Walk = Walk {
    from: Vec2::new(0.0, -60.0),
    to: Vec2::new(0.0, -210.0),
    seconds: 60.0,
};

/// Height of the camera over the ground in the standing shots: the fixed
/// reference views of stages 01 to 09, taken with a free camera and not
/// through a body's eyes.
const STANDING_VIEW_HEIGHT: f32 = 1.65;

fn shot(name: &str) -> Shot {
    let ground = |pitch| Shot {
        view: (SHOT_AZIMUTH, pitch),
        above_deck: None,
        position: None,
        walk: None,
    };
    let standing = |at: Option<Vec2>, view| Shot {
        view,
        above_deck: None,
        position: at.map(|at| Vec3::new(at.x, STANDING_VIEW_HEIGHT, at.y)),
        walk: None,
    };
    match name.trim() {
        "field" => standing(None, (135.0, -3.0)),
        "edge" => standing(Some(EDGE_VIEW), (0.0, 2.0)),
        "forest" => standing(Some(FOREST_VIEW), (300.0, 3.0)),
        "farbank" => standing(Some(FARBANK_VIEW), (0.0, 2.0)),
        "walk" => Shot {
            walk: Some(WALK),
            ..standing(Some(WALK.from), (0.0, 0.0))
        },
        "ground10" => ground(10.0),
        "ground45" => ground(45.0),
        "zenith" => ground(90.0),
        "bench" => ground(8.0),
        "above" => Shot {
            view: (SHOT_AZIMUTH, -20.0),
            above_deck: Some(ABOVE_DECK),
            position: None,
            walk: None,
        },
        _ => panic!(
            "{SHOT_ENV_VAR} must be ground10, ground45, zenith, above, bench, field, edge, \
             forest, farbank, walk or route, got {name:?}"
        ),
    }
}

fn parse_tier(name: &str) -> GraphicsQuality {
    GraphicsQuality::ALL
        .into_iter()
        .find(|tier| tier.to_string().eq_ignore_ascii_case(name.trim()))
        .unwrap_or_else(|| panic!("{QUALITY_ENV_VAR}: unknown tier {name:?}"))
}

/// Applies `WORMWOOD_CAPTURE_QUALITY` to the settings and the feature tiers
/// (the core plugin has already inserted them from the file).
fn override_quality(app: &mut App, spec: &str) {
    let mut parts = spec.split(',');
    let mut levels = crate::core::QualityLevels::uniform(parse_tier(parts.next().unwrap_or("")));
    for part in parts {
        let (feature, tier) = part.split_once(':').unwrap_or_else(|| {
            panic!("{QUALITY_ENV_VAR}: expected <feature>:<tier>, got {part:?}")
        });
        let tier = parse_tier(tier);
        match feature.trim() {
            "textures" => levels.textures = tier,
            "shadows" => levels.shadows = tier,
            "grass" => levels.grass = tier,
            "fog" => levels.fog = tier,
            "clouds" => levels.clouds = tier,
            "weather" => levels.weather = tier,
            "water" => levels.water = tier,
            other => panic!("{QUALITY_ENV_VAR}: unknown feature {other:?}"),
        }
    }
    info!("capture: quality {levels}");
    app.world_mut().resource_mut::<Settings>().graphics.quality = levels;
    app.insert_resource(TextureQuality(levels.textures))
        .insert_resource(ShadowQuality(levels.shadows))
        .insert_resource(GrassQuality(levels.grass))
        .insert_resource(FogQuality(levels.fog))
        .insert_resource(CloudQuality(levels.clouds))
        .insert_resource(WeatherQuality(levels.weather))
        .insert_resource(WaterQuality(levels.water));
}

/// Applies the window variables to the video settings.
fn override_video(app: &mut App, routed: bool) {
    let mut settings = app.world_mut().resource_mut::<Settings>();
    if let Some(mode) = condition(DISPLAY_ENV_VAR, routed) {
        settings.video.display_mode = match mode.trim() {
            "windowed" => DisplayMode::Windowed,
            "borderless" => DisplayMode::Borderless,
            "fullscreen" => DisplayMode::Fullscreen,
            _ => panic!("{DISPLAY_ENV_VAR} must be windowed, borderless or fullscreen"),
        };
    }
    if let Some(size) = condition(RESOLUTION_ENV_VAR, routed) {
        let parsed: Vec<u32> = size
            .split('x')
            .map(|part| {
                part.trim()
                    .parse()
                    .expect("resolution must be <width>x<height>")
            })
            .collect();
        settings.video.resolution = UVec2::new(parsed[0], parsed[1]);
    }
    if let Some(vsync) = condition(VSYNC_ENV_VAR, routed) {
        settings.video.vsync = vsync.trim() == "1";
    }
}

/// A number from an environment variable, if it is set.
fn env_number(var: &str) -> Option<f32> {
    std::env::var(var).ok().map(|value| {
        value
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{var} must be a number, got {value:?}"))
    })
}

fn env_count(var: &str, default: usize) -> usize {
    std::env::var(var).map_or(default, |value| {
        value
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{var} must be a frame count, got {value:?}"))
    })
}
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
    /// Forced precipitation rate, mm/h.
    rain: Option<f32>,
    /// Forced wetness of the ground, 0 to 1.
    wetness: Option<f32>,
    /// A storm cell to place: kilometres along and across its track, its
    /// phase and its intensity.
    storm: Option<[f32; 4]>,
    /// A flash to hold.
    lightning: Option<HeldFlash>,
    /// Open the weather panel.
    weather_panel: bool,
    /// Azimuth and pitch in degrees.
    view: Option<(f32, f32)>,
    /// Azimuth turn and upward tilt, degrees per real second.
    pan: Vec2,
    /// Free-fly camera at world X, Z and height above the terrain.
    position: Option<Vec3>,
    /// A walk the camera makes while the frames are measured, when it
    /// began (real seconds) and the frame the measurement ended on.
    walk: Option<Walk>,
    walk_started: Option<f32>,
    finished_at: Option<usize>,
    /// Free-fly camera this far above the deck top instead.
    above_deck: Option<f32>,
    /// Keep the clock running after setting the time.
    run_clock: bool,
    warmup: usize,
    measured: usize,
    /// Per-frame trace: path, and each frame's CPU ms, GPU ms and passes.
    trace: Option<PathBuf>,
    trace_rows: Vec<(f64, Option<f64>, BTreeMap<String, f64>)>,
    /// Offscreen render size, and the image once created.
    size: Option<UVec2>,
    target: Option<Handle<Image>>,
    frame: usize,
    samples_ms: Vec<f64>,
    /// GPU milliseconds per frame, summed over top-level render passes.
    gpu_samples_ms: Vec<f64>,
    /// Summed GPU milliseconds per top-level pass over the measured frames.
    gpu_passes_ms: BTreeMap<String, f64>,
    /// The same for spans inside passes, by path.
    gpu_nested_ms: BTreeMap<String, f64>,
    /// Instant of the last frame of GPU timings counted.
    gpu_seen: Option<Instant>,
    /// Frame on which the screenshot was saved.
    saved_at: Option<usize>,
}

/// No tone curve or dithering on the main camera (re-applied every frame so
/// nothing that re-applies render settings undoes it).
fn raw_camera(mut commands: Commands, cameras: Query<Entity, With<MainCamera>>) {
    for camera in &cameras {
        commands
            .entity(camera)
            .insert((Tonemapping::None, DebandDither::Disabled));
    }
}

/// A frame longer than this is a hitch (the walk's target), milliseconds,
/// and how many of the worst are listed.
const LONG_FRAME_MS: f64 = 25.0;
const LISTED_LONG_FRAMES: usize = 12;

/// Passes listed by name in the summary.
const LISTED_PASSES: usize = 24;

pub(super) fn build(app: &mut App) {
    let Some(path) = std::env::var_os(ENV_VAR) else {
        return;
    };
    let shot_name = std::env::var(SHOT_ENV_VAR).ok();
    let routed = shot_name.as_deref().map(str::trim) == Some(ROUTE_SHOT);
    let time_of_day = condition(TIME_ENV_VAR, routed).map(|hours| {
        hours
            .trim()
            .parse::<f64>()
            .unwrap_or_else(|_| panic!("{TIME_ENV_VAR} must be hours, got {hours:?}"))
    });
    let shot = shot_name.filter(|_| !routed).map(|name| shot(&name));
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
    let view = view.or(shot.as_ref().map(|shot| shot.view));
    let above_deck = shot.as_ref().and_then(|shot| shot.above_deck);
    let shot_position = shot.as_ref().and_then(|shot| shot.position);
    let walk = shot.and_then(|shot| shot.walk);
    if let Ok(stops) = std::env::var(EV_ENV_VAR) {
        let stops = stops
            .trim()
            .parse::<f32>()
            .unwrap_or_else(|_| panic!("{EV_ENV_VAR} must be stops, got {stops:?}"));
        app.insert_resource(ExposureBias { stops });
    }
    if std::env::var_os(RAW_ENV_VAR).is_some() {
        let mut settings = app.world_mut().resource_mut::<Settings>();
        settings.grading = GradingSettings {
            saturation: 1.0,
            temperature: 0.0,
            contrast: 1.0,
            ..default()
        };
        settings.graphics.bloom = false;
        settings.graphics.film_grain = false;
        settings.graphics.vignette = false;
        app.add_systems(Update, raw_camera);
    }
    if let Some(spec) = condition(QUALITY_ENV_VAR, routed) {
        override_quality(app, &spec);
    }
    override_video(app, routed);
    let warmup = env_count(WARMUP_ENV_VAR, WARMUP_FRAMES);
    let measured = env_count(FRAMES_ENV_VAR, MEASURED_FRAMES).max(1);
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
    let weather = condition(WEATHER_ENV_VAR, routed).map(|name| {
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
    let pan = std::env::var(PAN_ENV_VAR).map_or(Vec2::ZERO, |pan| {
        let rate = |part: &str| {
            part.trim().parse::<f32>().unwrap_or_else(|_| {
                panic!("{PAN_ENV_VAR} must be degrees per second[,<pitch>], got {pan:?}")
            })
        };
        match pan.split_once(',') {
            Some((turn, tilt)) => Vec2::new(rate(turn), rate(tilt)),
            None => Vec2::new(rate(&pan), 0.0),
        }
    });
    let menu = std::env::var(MENU_ENV_VAR)
        .ok()
        .map(|menu| match menu.trim() {
            "pause" => CaptureMenu::Pause,
            "settings" | "settings/video" => CaptureMenu::Settings(SettingsTab::Video),
            "settings/graphics" => CaptureMenu::Settings(SettingsTab::Graphics),
            "settings/audio" => CaptureMenu::Settings(SettingsTab::Audio),
            "settings/controls" => CaptureMenu::Settings(SettingsTab::Controls),
            "settings/driving" => CaptureMenu::Settings(SettingsTab::Driving),
            "settings/interface" => CaptureMenu::Settings(SettingsTab::Interface),
            _ => panic!(
                "{MENU_ENV_VAR} must be pause, settings or settings/<video|graphics|audio|controls|interface>, \
                 got {menu:?}"
            ),
        });
    if let Some(menu) = menu {
        app.insert_resource(menu)
            .add_systems(Update, open_menu.run_if(state_exists::<PauseState>));
    }
    let storm = std::env::var(STORM_ENV_VAR).ok().map(|storm| {
        let parsed: Vec<f32> = storm
            .split(',')
            .map(|part| part.trim().parse::<f32>())
            .collect::<Result<_, _>>()
            .unwrap_or_else(|_| panic!("{STORM_ENV_VAR}: numbers expected, got {storm:?}"));
        match parsed[..] {
            [along, across] => [along, across, 0.5, 0.9],
            [along, across, phase] => [along, across, phase, 0.9],
            [along, across, phase, intensity] => [along, across, phase, intensity],
            _ => panic!(
                "{STORM_ENV_VAR} must be <along>,<across>[,<phase>[,<intensity>]], got {storm:?}"
            ),
        }
    });
    let lightning = std::env::var(LIGHTNING_ENV_VAR).ok().map(|flash| {
        let mut parts = flash.split(',').map(str::trim);
        let in_cloud = match parts.next() {
            Some("ground") => false,
            Some("cloud") => true,
            _ => panic!("{LIGHTNING_ENV_VAR} must start with ground or cloud, got {flash:?}"),
        };
        let mut number = |default: Option<f32>| {
            parts
                .next()
                .map(|part| part.parse::<f32>().ok())
                .unwrap_or(default)
                .unwrap_or_else(|| panic!("{LIGHTNING_ENV_VAR}: bad number in {flash:?}"))
        };
        HeldFlash {
            in_cloud,
            distance: number(None),
            age: number(Some(1.0 / 60.0)),
            seed: number(Some(1.0)) as u32,
        }
    });
    if let Some(hours) = env_number(DRYING_ENV_VAR) {
        app.insert_resource(DriedFor(hours));
    }
    if size.is_some()
        && let Some(render_app) = app.get_sub_app_mut(RenderApp)
    {
        render_app.add_systems(
            Render,
            wait_for_gpu
                .after(RenderSystems::Prepare)
                .before(RenderSystems::Render),
        );
    }
    // The route's first run reads nothing back from the GPU.
    let detailed = routed && std::env::var_os(ROUTE_DETAIL_ENV_VAR).is_some();
    if !routed || detailed {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    app.insert_resource(Unattended(true))
        .insert_resource(CaptureRun {
            path: path.into(),
            time_of_day,
            weather,
            wind,
            rain: env_number(RAIN_ENV_VAR),
            wetness: env_number(WETNESS_ENV_VAR),
            storm,
            lightning,
            weather_panel: std::env::var_os(PANEL_ENV_VAR).is_some(),
            view,
            pan,
            position: position.or(shot_position),
            walk,
            walk_started: None,
            finished_at: None,
            above_deck,
            run_clock: std::env::var(CLOCK_ENV_VAR).is_ok_and(|clock| clock.trim() == "run"),
            warmup,
            measured,
            trace: std::env::var_os(TRACE_ENV_VAR).map(PathBuf::from),
            trace_rows: Vec::new(),
            size,
            target: None,
            frame: 0,
            samples_ms: Vec::with_capacity(measured),
            gpu_samples_ms: Vec::with_capacity(measured),
            gpu_passes_ms: BTreeMap::new(),
            gpu_nested_ms: BTreeMap::new(),
            gpu_seen: None,
            saved_at: None,
        })
        .add_systems(
            PreUpdate,
            (
                hold_input,
                route::steer.run_if(resource_exists::<RouteRun>),
                film::act,
            )
                .chain()
                .in_set(InputOverrideSystems)
                .before(TimeSystems::Advance),
        )
        .add_systems(Last, run_capture)
        .add_systems(
            Update,
            (
                place_camera,
                route::place.run_if(resource_exists::<RouteRun>),
                offscreen_target,
                place_storm,
                hold_flash,
            ),
        );
    if routed {
        route::build(app, detailed);
        app.insert_resource(ShowOverlay(
            condition(OVERLAY_ENV_VAR, routed).as_deref() != Some("0"),
        ));
    }
    if let Some(film) = film::from_env() {
        film::build(app, film, warmed_up);
    }
}

/// Whether a run of the benchmark route shows the F3 overlay.
#[derive(Resource, Clone, Copy, Debug)]
struct ShowOverlay(bool);

/// What a run of the benchmark route adds to the capture.
#[derive(SystemParam)]
struct Routed<'w, 's> {
    route: Option<ResMut<'w, RouteRun>>,
    entities: &'w Entities,
    pipelines: Option<Res<'w, RenderProgress>>,
    counts: Option<Res<'w, FrameCounts>>,
    settings: Res<'w, Settings>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    show_overlay: Option<Res<'w, ShowOverlay>>,
    map: Option<Res<'w, MapChoice>>,
}

/// True once the warm-up frames have gone by.
fn warmed_up(run: Res<CaptureRun>) -> bool {
    run.frame > run.warmup
}

/// Holds the frame until the GPU has finished the one before it.
///
/// A window does this by itself: no new frame can be drawn until an image
/// of the swap chain is free. An offscreen capture draws into no window,
/// so with vsync off nothing waited for the GPU: the frame time measured
/// was the CPU's alone, and where the GPU was the slower of the two its
/// queue grew without limit (tens of GB of memory in a minute). Waiting
/// for the frame before, just ahead of drawing this one, leaves the CPU
/// and the GPU most of a frame of overlap, as a swap chain does.
fn wait_for_gpu(device: Res<RenderDevice>) {
    // The most recent submission is still the last frame's here.
    if let Err(err) = device.poll(PollType::wait_indefinitely()) {
        warn!("capture: waiting for the GPU failed: {err}");
    }
}

/// Moves the camera to the requested free-fly position once the terrain
/// exists (and keeps it there).
fn place_camera(
    mut commands: Commands,
    run: Res<CaptureRun>,
    time: Res<Time<Real>>,
    (heightmap, map): (Option<Res<Heightmap>>, Option<Res<MapDef>>),
    weather: Res<WeatherState>,
    mut mode: ResMut<CameraMode>,
    camera: Single<(Entity, &mut Transform), With<PlayerCamera>>,
) {
    let Some(heightmap) = heightmap else {
        return;
    };
    // The views are given in the map's own coordinates.
    let offset = map.map_or(Vec2::ZERO, |map| map.offset);
    // World height of the camera: over the terrain, or over the deck top
    // (deck heights are above the planet's surface, world y = 0).
    let translation = match (run.above_deck, run.position) {
        (Some(above), position) => {
            let xz = position.map_or(Vec2::ZERO, |p| p.xz()) + offset;
            Vec3::new(xz.x, weather.cloud_top + above, xz.y)
        }
        (None, Some(mut position)) => {
            if let Some(walk) = run.walk {
                let gone = run
                    .walk_started
                    .map_or(0.0, |started| time.elapsed_secs() - started);
                let at = walk
                    .from
                    .lerp(walk.to, (gone / walk.seconds).clamp(0.0, 1.0));
                (position.x, position.z) = (at.x, at.y);
            }
            (position.x, position.z) = (position.x + offset.x, position.z + offset.y);
            let ground = heightmap.height_at(position.x, position.z);
            Vec3::new(position.x, ground + position.y, position.z)
        }
        (None, None) => return,
    };
    let (entity, mut transform) = camera.into_inner();
    if *mode != CameraMode::FreeFly {
        commands.entity(entity).remove::<ChildOf>();
        *mode = CameraMode::FreeFly;
    }
    transform.translation = translation;
}

/// Frame on which the storm cell is placed: the held weather (its wind
/// aloft steers the cell) and the camera are in place by then.
///
/// Counted from the frame the player's camera is there (the systems below
/// do not run without it), not from the start of the run: loading takes
/// a number of frames that is not known beforehand.
const STORM_FRAME: usize = 3;

/// Places the requested storm cell once and keeps the weather from making
/// its own.
fn place_storm(
    run: Res<CaptureRun>,
    weather: Res<WeatherState>,
    camera: Single<&Transform, With<PlayerCamera>>,
    mut storms: ResMut<StormCells>,
    mut frame: Local<usize>,
) {
    let Some([along, across, phase, intensity]) = run.storm else {
        return;
    };
    *frame += 1;
    if *frame < STORM_FRAME {
        if !storms.held {
            storms.held = true;
        }
        return;
    }
    if *frame == STORM_FRAME {
        storms.cells.clear();
        storms.place(
            &weather,
            camera.translation.xz(),
            (along * 1000.0, across * 1000.0),
            phase,
            intensity,
        );
        info!("capture: storm cell {along} km along, {across} km across, phase {phase}");
    }
}

/// A flash held for the screenshot.
#[derive(Clone, Copy, Debug)]
struct HeldFlash {
    in_cloud: bool,
    /// Metres in front of the camera.
    distance: f32,
    /// Seconds after it began.
    age: f32,
    seed: u32,
}

/// How high above the cloud base a held in-cloud flash is, metres.
const HELD_FLASH_HEIGHT: f32 = 2_500.0;

/// Holds the requested flash from the frame after the storm is placed.
fn hold_flash(
    run: Res<CaptureRun>,
    weather: Res<WeatherState>,
    heightmap: Option<Res<Heightmap>>,
    camera: Single<&Transform, With<PlayerCamera>>,
    mut lightning: ResMut<Lightning>,
    mut frame: Local<usize>,
) {
    let Some(held) = run.lightning else {
        return;
    };
    if lightning.held.is_none() {
        lightning.held = Some(held.age);
    }
    *frame += 1;
    if *frame != STORM_FRAME + 1 {
        return;
    }
    let eye = camera.translation;
    let mut flash = debug_strike(
        eye,
        camera.forward().as_vec3(),
        held.distance,
        &weather,
        heightmap.as_deref(),
        held.seed,
    );
    if held.in_cloud {
        let source = flash.ground + Vec3::Y * (weather.cloud_base + HELD_FLASH_HEIGHT);
        flash = Flash::in_cloud(source, flash.ground, 4_000.0, 1.0, held.seed);
    }
    info!(
        "capture: {:?} flash {:.0} m ahead, {} strokes, held at {:.3} s",
        flash.kind,
        held.distance,
        flash.strokes.len(),
        held.age
    );
    lightning.strike(flash, eye);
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
    actions.toggle_debug_panel = run.weather_panel && run.frame == 1;
    if let Some((azimuth, pitch)) = run.view {
        let azimuth = azimuth + run.pan.x * time.elapsed_secs();
        // Yaw turns -Z (north) towards -X (west); azimuth turns it east.
        look.yaw = (-azimuth).to_radians();
        look.pitch = (pitch + run.pan.y * time.elapsed_secs()).to_radians();
    }
}

fn run_capture(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut run: ResMut<CaptureRun>,
    mut exit: MessageWriter<AppExit>,
    mut overlay: Query<&mut Visibility, With<DebugOverlay>>,
    (mut clock, mut weather): (ResMut<WorldClock>, ResMut<WeatherControl>),
    (diagnostics, play, mut prepared, routed): (Res<DiagnosticsStore>, Play, Local<bool>, Routed),
) {
    let Routed {
        mut route,
        entities,
        pipelines,
        counts,
        settings,
        windows,
        show_overlay,
        map,
    } = routed;
    // The run is set up on the very first frame; its frames are counted
    // from the first frame of play, so the warm-up is not spent behind
    // the loading screen.
    if !std::mem::replace(&mut *prepared, true) {
        let shown = show_overlay.map_or_else(
            || std::env::var(OVERLAY_ENV_VAR).as_deref() != Ok("0"),
            |show| show.0,
        );
        if shown {
            for mut visibility in &mut overlay {
                *visibility = Visibility::Inherited;
            }
        }
        if let Some(hours) = run.time_of_day {
            clock.set_time_of_day(hours);
            clock.paused = !run.run_clock;
        }
        if let Some(preset) = run.weather {
            weather.hold(preset);
        }
        if let Some((speed, gustiness)) = run.wind {
            weather.overrides.set(Field::WindSpeed, Some(speed));
            weather.overrides.set(Field::Gustiness, gustiness);
        }
        if let Some(rate) = run.rain {
            weather.overrides.set(Field::Precipitation, Some(rate));
        }
        if let Some(wetness) = run.wetness {
            weather.overrides.set(Field::Wetness, Some(wetness));
        }
        if let Some(route) = &route {
            let on = map.map_or("no map", |map| map.name());
            assert!(
                on == route.map(),
                "the benchmark route is on {}, and this run is on {on}",
                route.map()
            );
            weather.seed = route.seed();
        }
    }
    if !play.begun() {
        return;
    }
    run.frame += 1;
    let frame = run.frame;
    let warmup = run.warmup;
    // The route and a walk are measured for as long as they last, anything
    // else for a number of frames.
    if let Some(route) = route.as_deref_mut() {
        if frame > warmup && run.finished_at.is_none() {
            let tick = route.tick(
                time.elapsed_secs_f64(),
                time.delta_secs() * 1000.0,
                entities.count_spawned(),
                pipelines.map_or(0, |pipelines| pipelines.ready as u32),
            );
            if tick.count {
                commands.insert_resource(FrameReport);
            }
            if tick.finished {
                run.finished_at = Some(frame);
            }
        }
        if let Some(counts) = counts
            && route.awaits_counts()
        {
            route.counted(&counts);
            commands.remove_resource::<FrameCounts>();
        }
    } else if let Some(walk) = run.walk
        && frame > warmup
        && run.finished_at.is_none()
    {
        let started = *run.walk_started.get_or_insert(time.elapsed_secs());
        if time.elapsed_secs() - started >= walk.seconds {
            run.finished_at = Some(frame);
        }
    } else if run.walk.is_none() && frame == warmup + run.measured {
        run.finished_at = Some(frame);
    }
    // The route keeps its own frame times; only its second run reads the
    // GPU's.
    let detailed = route.as_ref().is_some_and(|route| route.detailed());
    if frame > warmup
        && run.finished_at.is_none_or(|end| frame <= end)
        && (route.is_none() || detailed)
    {
        let cpu_ms = time.delta_secs_f64() * 1000.0;
        run.samples_ms.push(cpu_ms);
        // Top-level passes only (`render/<pass>/elapsed_gpu`): nested spans
        // are already inside their parent's time. Bevy hands over one frame's
        // timings at a time, all stamped with the same instant, and not on
        // every frame; the store keeps a pass's last value when it did not
        // run. So only a frame of fresh timings counts, and within it only
        // the passes stamped with its instant.
        let timings: Vec<(&str, f64, Instant)> = diagnostics
            .iter()
            .filter_map(|diagnostic| {
                let components: Vec<&str> = diagnostic.path().components().collect();
                match (components.as_slice(), diagnostic.measurement()) {
                    (["render", pass, "elapsed_gpu"], Some(m)) => Some((*pass, m.value, m.time)),
                    _ => None,
                }
            })
            .collect();
        let newest = timings.iter().map(|(_, _, time)| *time).max();
        let fresh = newest.filter(|newest| run.gpu_seen.is_none_or(|seen| *newest > seen));
        // Spans inside a pass (each cascade of the shadow pass, say), by
        // their whole path: shown apart, already counted in their parent.
        if let Some(newest) = fresh {
            for diagnostic in diagnostics.iter() {
                let path = diagnostic.path().as_str();
                if let (Some(inner), Some(m)) = (
                    path.strip_prefix("render/")
                        .and_then(|p| p.strip_suffix("/elapsed_gpu"))
                        .filter(|p| p.contains('/')),
                    diagnostic.measurement(),
                ) && m.time == newest
                {
                    *run.gpu_nested_ms.entry(inner.to_owned()).or_default() += m.value;
                }
            }
        }
        let mut total = 0.0;
        let mut passes = BTreeMap::new();
        if let Some(newest) = fresh {
            run.gpu_seen = Some(newest);
            for (pass, value, _) in timings.iter().filter(|(_, _, time)| *time == newest) {
                total += value;
                *run.gpu_passes_ms.entry((*pass).to_owned()).or_default() += value;
                if run.trace.is_some() || detailed {
                    passes.insert((*pass).to_owned(), *value);
                }
            }
            run.gpu_samples_ms.push(total);
            if let Some(route) = route.as_deref_mut() {
                route.gpu(&passes);
            }
        }
        if run.trace.is_some() {
            run.trace_rows.push((cpu_ms, fresh.map(|_| total), passes));
        }
    }
    if run.finished_at == Some(frame) {
        if let Some(path) = &run.trace {
            write_trace(path, &run.trace_rows);
        }
        if !run.samples_ms.is_empty() {
            summarise(&run, &diagnostics);
        }
        commands.insert_resource(GrassReport);
        commands.insert_resource(FrameReport);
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
    let Some(measured) = run.finished_at else {
        return;
    };
    let saved = run
        .saved_at
        .is_some_and(|at| frame >= at + EXIT_DELAY_FRAMES);
    if frame > measured && (saved || frame == measured + SCREENSHOT_TIMEOUT_FRAMES) {
        if !saved {
            error!("capture: screenshot not saved after {SCREENSHOT_TIMEOUT_FRAMES} frames");
        }
        if let Some(route) = &route {
            let window = windows.iter().next().map_or_else(
                || "no window".to_owned(),
                |window| format!("{} x {}", window.physical_width(), window.physical_height()),
            );
            let conditions = [
                ("quality", settings.graphics.quality.to_string()),
                (
                    "window",
                    format!(
                        "{window}, {:?}, vsync {}",
                        settings.video.display_mode,
                        if settings.video.vsync { "on" } else { "off" }
                    ),
                ),
                (
                    "time of day",
                    run.time_of_day
                        .map_or_else(|| "not set".to_owned(), |hours| format!("{hours:.2} h")),
                ),
                (
                    "weather",
                    run.weather
                        .map_or_else(|| "simulated".to_owned(), |preset| format!("{preset:?}")),
                ),
                ("warm-up", format!("{} frames", run.warmup)),
            ];
            route.finish(&conditions, &run.path);
        }
        exit.write(AppExit::Success);
    }
}

/// Logs the measured frames: the frame times, the hitches, the GPU's time
/// by pass and the audio thread's share.
fn summarise(run: &CaptureRun, diagnostics: &DiagnosticsStore) {
    {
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
        // Hitches, and when in the measurement they came.
        let mut at = 0.0;
        let mut long: Vec<(f64, f64)> = Vec::new();
        for ms in &run.samples_ms {
            at += ms / 1000.0;
            if *ms > LONG_FRAME_MS {
                long.push((at, *ms));
            }
        }
        let count = long.len();
        long.sort_by(|a, b| b.1.total_cmp(&a.1));
        let worst: Vec<String> = long
            .iter()
            .take(LISTED_LONG_FRAMES)
            .map(|(at, ms)| format!("{ms:.0} ms at {at:.1} s"))
            .collect();
        info!(
            "capture: {count} frames over {LONG_FRAME_MS} ms{}{}",
            if worst.is_empty() { "" } else { ": " },
            worst.join(", ")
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
        info!(
            "capture gpu: mean {gpu_mean:.3} ms over {frames} timed frames; {}",
            listed.join(", ")
        );
        let mut nested: Vec<(&String, f64)> = run
            .gpu_nested_ms
            .iter()
            .map(|(pass, ms)| (pass, ms / frames))
            .filter(|(_, ms)| *ms >= 0.05)
            .collect();
        nested.sort_by(|a, b| b.1.total_cmp(&a.1));
        if !nested.is_empty() {
            let listed: Vec<String> = nested
                .iter()
                .take(LISTED_PASSES)
                .map(|(pass, ms)| format!("{pass} {ms:.3}"))
                .collect();
            info!("capture gpu, inside passes: {}", listed.join(", "));
        }
        // Share of real time the audio thread spends rendering (Firewheel's
        // own profiling, averaged by the diagnostic's history).
        let audio = |path: &DiagnosticPath| diagnostics.get(path).and_then(|d| d.average());
        if let Some(block) = audio(&AudioDiagnosticsPlugin::AUDIO_BLOCK) {
            info!(
                "capture audio: {block:.2}% of the audio thread ({:.2}% graph overhead)",
                audio(&AudioDiagnosticsPlugin::AUDIO_GRAPH_OVERHEAD).unwrap_or(f64::NAN)
            );
        }
    }
}

/// Writes the per-frame trace: one row per measured frame, one column per
/// top-level pass seen in any frame (empty where a pass did not report).
fn write_trace(path: &std::path::Path, rows: &[(f64, Option<f64>, BTreeMap<String, f64>)]) {
    use std::fmt::Write as _;

    let mut names: Vec<&String> = rows.iter().flat_map(|(.., passes)| passes.keys()).collect();
    names.sort();
    names.dedup();
    let mut csv = String::from("frame,cpu_ms,gpu_ms");
    for name in &names {
        let _ = write!(csv, ",{name}");
    }
    csv.push('\n');
    for (frame, (cpu, gpu, passes)) in rows.iter().enumerate() {
        // The GPU columns are empty on frames without fresh timings.
        let _ = write!(csv, "{frame},{cpu:.3},");
        if let Some(gpu) = gpu {
            let _ = write!(csv, "{gpu:.3}");
        }
        for name in &names {
            match passes.get(*name) {
                Some(ms) => {
                    let _ = write!(csv, ",{ms:.4}");
                }
                None => csv.push(','),
            }
        }
        csv.push('\n');
    }
    match std::fs::write(path, csv) {
        Ok(()) => info!("capture: trace written to {}", path.display()),
        Err(err) => error!("capture: cannot write {}: {err}", path.display()),
    }
}
