/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! F3 overlay: FPS, frame time, camera position and quality tier.

use std::fmt::Write;

use bevy::{
    diagnostic::{DiagnosticPath, DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    prelude::*,
};

use crate::{
    core::{Settings, time::WorldClock},
    input::Actions,
    player::LocomotionState,
    render::MainCamera,
    sky::{FogState, SkyState},
    weather::{
        WeatherState,
        simulation::WeatherReport,
        wind::{beaufort, beaufort_name, speed_at_10m, wind_aloft},
    },
    world::wind::{GustField, Wind},
};

#[derive(Component, Debug)]
pub(super) struct DebugOverlay;

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, spawn_overlay)
        .add_systems(Update, (toggle_overlay, update_overlay).chain());
}

fn spawn_overlay(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Debug overlay"),
            Node {
                position_type: PositionType::Absolute,
                // Under the HUD's status block, which has the corner (and
                // is this high at its largest scale).
                top: px(124.0),
                left: px(16.0),
                padding: px(6.0).all(),
                border_radius: BorderRadius::all(px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Visibility::Hidden,
            DebugOverlay,
        ))
        .with_child((
            Text::default(),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
}

fn toggle_overlay(actions: Res<Actions>, mut overlay: Single<&mut Visibility, With<DebugOverlay>>) {
    if actions.toggle_overlay {
        overlay.toggle_visible_hidden();
    }
}

fn update_overlay(
    (diagnostics, settings, clock): (Res<DiagnosticsStore>, Res<Settings>, Res<WorldClock>),
    (sky, fog, weather, report): (
        Res<SkyState>,
        Res<FogState>,
        Res<WeatherState>,
        Res<WeatherReport>,
    ),
    (wind, gusts): (Res<Wind>, Res<GustField>),
    overlay: Single<(&Visibility, &Children), With<DebugOverlay>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    player: Query<&LocomotionState>,
    mut texts: Query<&mut Text>,
) {
    let (visibility, children) = overlay.into_inner();
    if *visibility == Visibility::Hidden {
        return;
    }
    let Some(mut text) = children.first().and_then(|&c| texts.get_mut(c).ok()) else {
        return;
    };
    let smoothed = |path: DiagnosticPath| {
        diagnostics
            .get(&path)
            .and_then(|d| d.smoothed())
            .unwrap_or(f64::NAN)
    };
    let fps = smoothed(FrameTimeDiagnosticsPlugin::FPS);
    let frame_ms = smoothed(FrameTimeDiagnosticsPlugin::FRAME_TIME);

    let mut out = String::new();
    let _ = writeln!(out, "FPS        {fps:>7.1}");
    let _ = writeln!(out, "Frame time {frame_ms:>7.2} ms");
    let eye = camera.single().ok().map(GlobalTransform::translation);
    match eye {
        Some(p) => {
            let _ = writeln!(out, "Camera     {:>7.1} {:>7.1} {:>7.1}", p.x, p.y, p.z);
        }
        None => {
            let _ = writeln!(out, "Camera     -");
        }
    }
    if let Ok(moving) = player.single() {
        let ground = match moving.ground {
            Some(cell) => format!(
                "on {} ({:.0}% wet)",
                if cell.trampled > 0.5 {
                    "trampled ground"
                } else if cell.coverage > 0.5 {
                    "grass"
                } else {
                    "bare ground"
                },
                cell.wetness * 100.0
            ),
            None if moving.grounded => "on something built".to_owned(),
            None => "in the air".to_owned(),
        };
        let step = match moving.last_step {
            Some(step) if step.left => ", last step left",
            Some(_) => ", last step right",
            None => "",
        };
        let _ = writeln!(
            out,
            "Player     {:>4.1} m/s, stance {:.2}, {:?}, {ground}{step}",
            moving.speed, moving.stance, moving.posture
        );
    }
    let _ = writeln!(out, "Quality    {}", settings.graphics.quality);
    let local = clock.local();
    let _ = writeln!(
        out,
        "Clock      {}-{:02}-{:02} {:02}:{:02} UTC{:+} (day {})",
        local.year,
        local.month,
        local.day,
        local.hour(),
        local.minute(),
        clock.utc_offset_hours,
        local.day_of_year()
    );
    let _ = writeln!(
        out,
        "Sky        sun alt {:+.1}  moon alt {:+.1} ({:.0}% lit)",
        sky.sun_altitude.to_degrees(),
        sky.moon_altitude.to_degrees(),
        sky.moon_illuminated_fraction * 100.0
    );
    let w = &*weather;
    let regime = match report.forced {
        Some((forced, progress)) if progress < 1.0 => {
            format!("{forced} (forced, {:.0}%)", progress * 100.0)
        }
        Some((forced, _)) => format!("{forced} (forced)"),
        None if report.from == report.to => format!("{}", report.to),
        None => format!(
            "{} > {} ({:.0}%)",
            report.from,
            report.to,
            report.progress * 100.0
        ),
    };
    let _ = writeln!(
        out,
        "Weather    {regime}  next {}  seed {}",
        report.next, report.seed
    );
    let _ = writeln!(
        out,
        "Air        {:+.1} C  rh {:.0}%  wet {:.2}",
        w.temperature,
        w.humidity * 100.0,
        w.wetness
    );
    let here = eye.map_or(wind.speed, |p| wind.speed_at(&gusts, p.xz()));
    let force = beaufort(speed_at_10m(w.wind_speed));
    let _ = writeln!(
        out,
        "Wind       {:.1} m/s from {:.0} (F{force} {})  here {here:.1}  gust {:.2}  aloft {:.1}",
        w.wind_speed,
        w.wind_from,
        beaufort_name(force),
        w.gustiness,
        wind_aloft(w, w.cloud_mid_height()).length()
    );
    let _ = writeln!(
        out,
        "Clouds     cover {:.2}  base {:.0} m  top {:.0} m  rain {:.1} mm/h",
        w.cloud_cover, w.cloud_base, w.cloud_top, w.precipitation
    );
    if fog.enabled {
        let height = eye.map_or(fog.base_height, |p| p.y);
        let _ = writeln!(
            out,
            "Fog        visibility {:.0} m",
            fog.visibility_at(height)
        );
    } else {
        let _ = writeln!(out, "Fog        off");
    }
    let _ = write!(
        out,
        "Time       x{} ({:.2} h/day){}  {:.2}N {:.2}E",
        clock.time_scale,
        clock.real_day_length_hours(),
        if clock.paused { " paused" } else { "" },
        clock.latitude_deg,
        clock.longitude_deg
    );
    text.0 = out;
}
