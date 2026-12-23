/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Unattended photometric calibration of the sky against the clear-sky table.
//!
//! `WORMWOOD_CALIBRATE=<path.csv>` sweeps the sun through a list of
//! altitudes, morning and evening, and meters a horizontal grey card
//! (albedo 0.18) from straight above. The camera is exposed with the plain
//! incident-light meter equation for the table's illuminance, tone mapping,
//! bloom and grading are off, and the moon, airglow floor and fog are
//! switched off, so a card lit exactly as the table says reads
//! `0.18 / π × 250 / 120 = 0.1194` (linear). The ratio of the measured value
//! to that is rendered ÷ table illuminance.
//!
//! The run writes one CSV row per altitude and logs the corrected
//! `atmosphere::calibration` table (current factor ÷ measured ratio, morning
//! and evening averaged geometrically). See docs/decisions/0005-sky.md.
//!
//! `WORMWOOD_CALIBRATE_WEATHER=<preset>` holds a weather preset instead of
//! the clear sky. The expected illuminance is then the table's times Kasten
//! & Czeplak's cloudy global fraction for the preset's cover, so a ratio of
//! 1 means the light under the clouds has the measured level; the log also
//! gives the card's colour spread ((max − min) / mean of R, G and B). The
//! corrected table is only meaningful for the clear sky. See
//! docs/decisions/0014-sky-realism.md.
//!
//! The card's material is chosen so its BRDF is Lambertian to within 4% at
//! every sun altitude when viewed from above: Bevy's Burley diffuse has
//! `f90 = 0.5 + 2 α (L·H)²`, which is exactly 1 at grazing light for
//! α = 0.5 (perceptual roughness 0.707), and specular is zero with zero
//! reflectance.

use std::{
    fmt::Write as _,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use bevy::{
    camera::Exposure,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    light::NotShadowReceiver,
    post_process::bloom::Bloom,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

use crate::{
    core::{
        GradingSettings, Settings,
        time::{TimeSystems, WorldClock},
    },
    input::{Actions, InputActionSystems, Unattended},
    player::{PlayerCamera, PlayerLook},
    render::MainCamera,
    sky::{
        FogState, FogSystems, SkyState, SkySystems, clear_sky_fraction, cloudy_global_fraction,
        sky_calibration,
    },
    weather::{WeatherPreset, WeatherState, simulation::WeatherControl},
};

const ENV_VAR: &str = "WORMWOOD_CALIBRATE";
/// Optional comma-separated altitudes overriding [`ALTITUDES`].
const ALTITUDES_ENV_VAR: &str = "WORMWOOD_CALIBRATE_ALTITUDES";
/// Optional weather preset to hold during the run.
const WEATHER_ENV_VAR: &str = "WORMWOOD_CALIBRATE_WEATHER";
/// Readings outside this range of the expected value are retaken with the
/// exposure moved to bring them to mid-range.
const RETAKE_RANGE: (f32, f32) = (0.3, 3.0);
/// Sun altitudes to measure, degrees.
const ALTITUDES: [f32; 25] = [
    -18.0, -16.0, -14.0, -12.0, -10.0, -8.0, -6.0, -4.0, -3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.5, 5.0,
    7.5, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0,
];
/// Mid-October (low sun, deep nights) for low altitudes, the June solstice
/// for the high ones.
const LOW_SUN_DAY: u32 = 288;
const HIGH_SUN_DAY: u32 = 172;
const HIGH_SUN_FROM: f32 = 28.0;
/// Frames to let the LUTs, environment map and TAA settle after a change.
const SETTLE_FRAMES: u32 = 24;
/// Frames before the first reading: the render pipelines compile in the
/// background after startup, and until the cloud and sky passes exist the
/// card is lit by an unfinished sky.
const STARTUP_FRAMES: u32 = 300;
/// Linear value of a grey card lit exactly as the table says.
const EXPECTED: f32 = 0.18 / std::f32::consts::PI * 250.0 / 120.0;
const CARD_ALBEDO: f32 = 0.18;
/// Card height below the eye, metres.
const CARD_DROP: f32 = 0.8;
/// Central fraction of the screen that is averaged.
const SAMPLE_FRACTION: f32 = 0.25;

#[derive(Clone, Copy, Debug)]
struct Step {
    altitude: f32,
    evening: bool,
    /// Stops of extra exposure for a retake of a reading too dark or too
    /// bright to resolve in 8 bits.
    ev_offset: f32,
}

#[derive(Resource)]
struct CalibrationRun {
    path: PathBuf,
    altitudes: Vec<f32>,
    steps: Vec<Step>,
    index: usize,
    frames_in_step: u32,
    requested: bool,
    /// Filled by the screenshot observer: (step index, mean linear value).
    readings: Arc<Mutex<Vec<(usize, Vec3)>>>,
    /// Weather held during the run (clear sky if none).
    weather: Option<WeatherPreset>,
}

/// Marks the grey card.
#[derive(Component)]
struct GreyCard;

pub(super) fn build(app: &mut App) {
    let Some(path) = std::env::var_os(ENV_VAR) else {
        return;
    };
    {
        let mut settings = app.world_mut().resource_mut::<Settings>();
        // No moonlight; the card must only see the sun and the sky it lights.
        settings.sky.moonlight_multiplier = 0.0;
        // Neutral grading, no vignette or grain on the card.
        settings.grading = GradingSettings {
            saturation: 1.0,
            temperature: 0.0,
            contrast: 1.0,
            ..default()
        };
        settings.graphics.film_grain = false;
        settings.graphics.vignette = false;
    }
    let altitudes: Vec<f32> = match std::env::var(ALTITUDES_ENV_VAR) {
        Ok(list) => list
            .split(',')
            .map(|a| a.trim().parse().expect("altitudes must be degrees"))
            .collect(),
        Err(_) => ALTITUDES.to_vec(),
    };
    let steps = altitudes
        .iter()
        .flat_map(|&altitude| {
            [false, true].map(|evening| Step {
                altitude,
                evening,
                ev_offset: 0.0,
            })
        })
        .collect();
    let weather = std::env::var(WEATHER_ENV_VAR).ok().map(|name| {
        WeatherPreset::from_name(&name)
            .unwrap_or_else(|| panic!("{WEATHER_ENV_VAR} must name a weather preset, got {name:?}"))
    });
    app.insert_resource(Unattended(true))
        .insert_resource(CalibrationRun {
            path: path.into(),
            altitudes,
            steps,
            index: 0,
            frames_in_step: 0,
            requested: false,
            readings: Arc::default(),
            weather,
        })
        .add_systems(
            PreUpdate,
            hold_input
                .after(InputActionSystems)
                .before(TimeSystems::Advance),
        )
        .add_systems(Update, (setup_view, meter).after(SkySystems::Apply))
        .add_systems(
            Update,
            disable_fog
                .after(FogSystems::Drive)
                .before(FogSystems::Apply),
        )
        // Its frames are frames of play: the loading screen is gone.
        .add_systems(Last, run_calibration.run_if(crate::app::play_begun));
}

/// The table is for the open sky; the card must not sit in mist.
fn disable_fog(mut fog: ResMut<FogState>) {
    fog.enabled = false;
}

fn hold_input(mut actions: ResMut<Actions>, mut look: ResMut<PlayerLook>) {
    *actions = Actions::default();
    look.yaw = 0.0;
    look.pitch = -89.0f32.to_radians();
}

/// Neutral camera, a grey card under it, no ambient floor. Runs every frame
/// so nothing that re-applies render settings can undo it.
fn setup_view(
    mut commands: Commands,
    cameras: Query<(Entity, &GlobalTransform), With<PlayerCamera>>,
    mut cards: Query<&mut Transform, With<GreyCard>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut ambient: ResMut<GlobalAmbientLight>,
) {
    if ambient.brightness != 0.0 {
        ambient.brightness = 0.0;
    }
    let Ok((camera, eye)) = cameras.single() else {
        return;
    };
    commands
        .entity(camera)
        .insert((Tonemapping::None, DebandDither::Disabled))
        .remove::<Bloom>();
    let position = eye.translation() - Vec3::Y * CARD_DROP;
    if let Ok(mut card) = cards.single_mut() {
        card.translation = position;
        return;
    }
    commands.spawn((
        GreyCard,
        Name::new("Calibration card"),
        // Hills would shade it from a sun within a few degrees of the horizon;
        // the table is for an open horizon.
        NotShadowReceiver,
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(4.0)))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::linear_rgb(CARD_ALBEDO, CARD_ALBEDO, CARD_ALBEDO),
            perceptual_roughness: std::f32::consts::FRAC_1_SQRT_2,
            reflectance: 0.0,
            ..default()
        })),
        Transform::from_translation(position),
    ));
}

/// Plain incident-light metering of the table illuminance (no night
/// compensation, no floor). Grading is bypassed with the tone curve.
fn meter(
    state: Res<SkyState>,
    weather: Res<WeatherState>,
    run: Res<CalibrationRun>,
    mut cameras: Query<&mut Exposure, With<MainCamera>>,
) {
    let illuminance = table_illuminance(&state) * expected_fraction(&run, &weather);
    let offset = run.steps.get(run.index).map_or(0.0, |step| step.ev_offset);
    for mut exposure in &mut cameras {
        exposure.ev100 = (illuminance * 100.0 / 250.0).log2() - offset;
    }
}

/// The share of the table's illuminance the card should get: Kasten &
/// Czeplak's for the held weather's cover, 1 under the clear sky.
fn expected_fraction(run: &CalibrationRun, weather: &WeatherState) -> f32 {
    if run.weather.is_some() {
        cloudy_global_fraction(weather.cloud_cover)
    } else {
        1.0
    }
}

fn table_illuminance(state: &SkyState) -> f32 {
    state.sun_illuminance * clear_sky_fraction(state.sun_altitude)
}

/// Local clock time (hours) at which the sun stands at `altitude`, morning
/// or evening, on the clock's current date. Bisects on the monotonic half of
/// the day.
fn time_for_altitude(clock: &WorldClock, altitude: f32, evening: bool) -> Option<f64> {
    let altitude_at = |hours: f64| {
        let mut probe = clock.clone();
        probe.set_time_of_day(hours);
        SkyState::at(&probe).sun_altitude.to_degrees()
    };
    // Solar noon and midnight, to the nearest minute.
    let (mut noon, mut best) = (12.0, f32::MIN);
    for minute in 0..24 * 60 {
        let hours = minute as f64 / 60.0;
        let a = altitude_at(hours);
        if a > best {
            (noon, best) = (hours, a);
        }
    }
    let midnight = (noon + 12.0) % 24.0;
    let (rising_from, rising_to) = if evening {
        (noon, noon + 12.0)
    } else {
        (midnight - 24.0 * f64::from(midnight > noon), noon)
    };
    let (low, high) = (
        altitude_at(rising_from.rem_euclid(24.0)),
        altitude_at(rising_to.rem_euclid(24.0)),
    );
    if altitude < low.min(high) || altitude > low.max(high) {
        return None;
    }
    let (mut a, mut b) = (rising_from, rising_to);
    for _ in 0..40 {
        let mid = 0.5 * (a + b);
        let above = altitude_at(mid.rem_euclid(24.0)) > altitude;
        // Morning: altitude rises from a to b; evening: it falls.
        if above != evening {
            b = mid;
        } else {
            a = mid;
        }
    }
    Some((0.5 * (a + b)).rem_euclid(24.0))
}

fn run_calibration(
    mut commands: Commands,
    mut run: ResMut<CalibrationRun>,
    mut clock: ResMut<WorldClock>,
    mut weather: ResMut<WeatherControl>,
    mut exit: MessageWriter<AppExit>,
) {
    let run = &mut *run;
    if run.index == 0
        && run.frames_in_step == 0
        && let Some(preset) = run.weather
    {
        weather.hold(preset);
    }
    let reading = run
        .readings
        .lock()
        .unwrap()
        .iter()
        .find(|(i, _)| *i == run.index)
        .map(|(_, rgb)| *rgb);
    if run.requested
        && let Some(rgb) = reading
    {
        let step = &mut run.steps[run.index];
        let ratio = luminance(rgb) / EXPECTED;
        let (low, high) = RETAKE_RANGE;
        if step.ev_offset == 0.0 && ratio.is_finite() && !(low..high).contains(&ratio) {
            // Retake with the reading moved to the expected level.
            step.ev_offset = -ratio.max(1e-4).log2();
            run.readings
                .lock()
                .unwrap()
                .retain(|(i, _)| *i != run.index);
            run.frames_in_step = 1;
        } else {
            run.index += 1;
            run.frames_in_step = 0;
        }
        run.requested = false;
    }
    if run.index >= run.steps.len() {
        report(run);
        exit.write(AppExit::Success);
        return;
    }
    let step = run.steps[run.index];
    if run.frames_in_step == 0 {
        let day = if step.altitude >= HIGH_SUN_FROM {
            HIGH_SUN_DAY
        } else {
            LOW_SUN_DAY
        };
        let year = clock.local().year;
        clock.set_local_date(year, day, 12.0);
        match time_for_altitude(&clock, step.altitude, step.evening) {
            Some(hours) => {
                clock.set_time_of_day(hours);
                clock.paused = true;
            }
            None => {
                warn!(
                    "calibrate: sun never reaches {}° on day {day}",
                    step.altitude
                );
                run.readings
                    .lock()
                    .unwrap()
                    .push((run.index, Vec3::splat(f32::NAN)));
                run.requested = true;
                return;
            }
        }
    }
    run.frames_in_step += 1;
    let settle = if run.index == 0 && step.ev_offset == 0.0 {
        STARTUP_FRAMES
    } else {
        SETTLE_FRAMES
    };
    if run.frames_in_step == settle && !run.requested {
        run.requested = true;
        let readings = run.readings.clone();
        let index = run.index;
        commands.spawn(Screenshot::primary_window()).observe(
            move |captured: On<ScreenshotCaptured>| {
                readings
                    .lock()
                    .unwrap()
                    .push((index, mean_linear(&captured.image)));
            },
        );
    }
}

/// Mean linear RGB over the centre of the image.
fn mean_linear(image: &Image) -> Vec3 {
    let (width, height) = (image.width(), image.height());
    let (half_w, half_h) = (
        (width as f32 * SAMPLE_FRACTION * 0.5) as u32,
        (height as f32 * SAMPLE_FRACTION * 0.5) as u32,
    );
    let (cx, cy) = (width / 2, height / 2);
    let mut sum = Vec3::ZERO;
    let mut count = 0.0f32;
    for y in cy - half_h..cy + half_h {
        for x in cx - half_w..cx + half_w {
            if let Ok(color) = image.get_color_at(x, y) {
                let linear = color.to_linear();
                sum += Vec3::new(linear.red, linear.green, linear.blue);
                count += 1.0;
            }
        }
    }
    sum / count.max(1.0)
}

fn luminance(rgb: Vec3) -> f32 {
    rgb.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

fn report(run: &CalibrationRun) {
    let readings = run.readings.lock().unwrap();
    // Reading relative to the expected value, undoing any retake offset.
    let relative = |index: usize| {
        readings
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, rgb)| *rgb * 2f32.powf(-run.steps[index].ev_offset) / EXPECTED)
            .unwrap_or(Vec3::NAN)
    };
    let ratio = |index: usize| luminance(relative(index));
    let mut csv = String::from("altitude_deg,evening,ratio,r,g,b\n");
    let mut table = String::new();
    for (index, step) in run.steps.iter().enumerate() {
        let rgb = relative(index);
        let _ = writeln!(
            csv,
            "{},{},{:.4},{:.4},{:.4},{:.4}",
            step.altitude,
            step.evening,
            ratio(index),
            rgb.x,
            rgb.y,
            rgb.z
        );
    }
    for (pair, &altitude) in run.altitudes.iter().enumerate() {
        let (morning, evening) = (ratio(2 * pair), ratio(2 * pair + 1));
        let measured = match (morning.is_finite(), evening.is_finite()) {
            (true, true) => (morning * evening).sqrt(),
            (true, false) => morning,
            (false, true) => evening,
            (false, false) => continue,
        };
        let current = sky_calibration(altitude.to_radians());
        let spread = |index: usize| {
            let rgb = relative(index);
            (rgb.max_element() - rgb.min_element()) / (rgb.element_sum() / 3.0)
        };
        let _ = writeln!(
            table,
            "    ({altitude:.1}, {:.3}), // rendered/expected {measured:.3} (morning {morning:.3}, evening {evening:.3}), colour spread {:.1}% / {:.1}%",
            current / measured,
            100.0 * spread(2 * pair),
            100.0 * spread(2 * pair + 1),
        );
    }
    if let Err(err) = std::fs::write(&run.path, csv) {
        error!("calibrate: cannot write {}: {err}", run.path.display());
    }
    info!(
        "calibrate: wrote {}; corrected calibration table:\n{table}",
        run.path.display()
    );
}
