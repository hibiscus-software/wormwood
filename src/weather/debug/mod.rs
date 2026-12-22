/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The weather panel (`F4`): live weather values, and controls to force any
//! value, jump to a regime and change the seed.
//!
//! Up and Down pick a row; Left and Right change it (held, they repeat).
//! Changing a value forces it, starting from its live value, and marks it
//! with `*`. Delete hands the row back to the simulation, Backspace hands
//! back every value. The regime row blends to a regime over
//! [`FORCE_BLEND_SECONDS`] or back to the simulation. Number keys `1` to `5`
//! and `0` still work too. `F6` brings a storm cell in from upwind,
//! `F7` strikes lightning in front of the camera.

use std::fmt::Write;

use bevy::{ecs::system::SystemParam, prelude::*};

use super::{
    WeatherPreset, WeatherState, WeatherSystems,
    climate::ClimateNow,
    precipitation::{Rain, ShowerOverhead, shower_share, showers},
    simulation::{FORCE_BLEND_SECONDS, Field, WeatherControl, WeatherReport, WeatherSimulation},
    storm::{
        Lightning, StormCells, StormLocal,
        lightning::{FlashKind, flash_rate},
    },
    wetness::SurfaceWetness,
    wind::{beaufort, beaufort_name, speed_at_10m, wind_aloft},
};
use crate::{
    audio::weather::rain::{RainEar, Shelter},
    core::time::WorldClock,
    input::{Actions, OpenPanel},
    render::MainCamera,
    world::{
        terrain::ground::PuddleMap,
        wind::{GustField, Wind, from_of},
    },
};

/// Held arrows repeat after this delay, at this interval (seconds).
const REPEAT_DELAY: f32 = 0.35;
const REPEAT_INTERVAL: f32 = 0.05;

#[derive(Component, Debug)]
struct WeatherPanel;

/// A row of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Regime,
    Seed,
    Field(Field),
}

const ROWS: usize = 2 + Field::ALL.len();

fn row(index: usize) -> Row {
    match index {
        0 => Row::Regime,
        1 => Row::Seed,
        i => Row::Field(Field::ALL[i - 2]),
    }
}

/// How a field steps: by a fixed amount or a factor, within a range.
#[derive(Clone, Copy, Debug)]
struct Step {
    by: f32,
    factor: bool,
    min: f32,
    max: f32,
    wrap: bool,
    unit: &'static str,
    decimals: usize,
}

const fn linear(by: f32, min: f32, max: f32, unit: &'static str, decimals: usize) -> Step {
    Step {
        by,
        factor: false,
        min,
        max,
        wrap: false,
        unit,
        decimals,
    }
}

fn step_of(field: Field) -> Step {
    match field {
        Field::CloudCover => linear(0.02, 0.0, 1.0, "", 2),
        Field::CloudType => linear(0.05, 0.0, 1.0, "", 2),
        Field::CloudBase => linear(50.0, 100.0, 4_000.0, " m", 0),
        Field::Mist => linear(0.05, 0.0, 1.0, "", 2),
        Field::FogDensity => Step {
            by: 1.25,
            factor: true,
            min: 0.0,
            max: 0.05,
            wrap: false,
            unit: " /m",
            decimals: 5,
        },
        Field::FogHeight => linear(10.0, 5.0, 500.0, " m", 0),
        Field::WindFrom => Step {
            wrap: true,
            ..linear(5.0, 0.0, 360.0, " deg", 0)
        },
        Field::WindSpeed => linear(0.25, 0.0, 25.0, " m/s", 2),
        Field::GradientWind => linear(0.5, 0.0, 40.0, " m/s", 1),
        Field::Gustiness => linear(0.05, 0.0, 1.0, "", 2),
        Field::Precipitation => Step {
            by: 1.2,
            factor: true,
            min: 0.0,
            max: 100.0,
            wrap: false,
            unit: " mm/h",
            decimals: 2,
        },
        Field::Temperature => linear(0.5, -30.0, 40.0, " C", 1),
        Field::Humidity => linear(0.02, 0.2, 1.0, "", 2),
        Field::Wetness => linear(0.05, 0.0, 1.0, "", 2),
        Field::StormEnergy => linear(0.05, 0.0, 1.0, "", 2),
    }
}

impl Step {
    fn apply(self, value: f32, delta: i32) -> f32 {
        let next = if self.factor {
            // Leave zero for the smallest useful value.
            let from = if value <= 0.0 { 1e-4 } else { value };
            let next = from * self.by.powi(delta);
            if next < 1e-4 { 0.0 } else { next }
        } else {
            value + self.by * delta as f32
        };
        if self.wrap {
            next.rem_euclid(self.max - self.min) + self.min
        } else {
            next.clamp(self.min, self.max)
        }
    }
}

/// Field names as shown.
fn label(field: Field) -> &'static str {
    match field {
        Field::CloudCover => "cloud cover",
        Field::CloudType => "cloud type",
        Field::CloudBase => "cloud base",
        Field::Mist => "mist",
        Field::FogDensity => "fog density",
        Field::FogHeight => "fog height",
        Field::WindFrom => "wind from",
        Field::WindSpeed => "wind speed",
        Field::GradientWind => "gradient wind",
        Field::Gustiness => "gustiness",
        Field::Precipitation => "precipitation",
        Field::Temperature => "temperature",
        Field::Humidity => "humidity",
        Field::Wetness => "wetness",
        Field::StormEnergy => "storm energy",
    }
}

/// Which row is picked and the arrow repeat.
#[derive(Resource, Debug, Default)]
struct PanelCursor {
    row: usize,
    held: IVec2,
    held_for: f32,
    repeat: f32,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<PanelCursor>()
        .add_systems(Startup, spawn_panel)
        .add_systems(
            Update,
            (toggle_panel, steer)
                .chain()
                .before(WeatherSystems::Simulate),
        )
        .add_systems(Update, show_panel.after(WeatherSystems::Wind));
}

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Weather panel"),
            Node {
                position_type: PositionType::Absolute,
                top: px(80.0),
                right: px(8.0),
                padding: px(6.0).all(),
                border_radius: BorderRadius::all(px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Visibility::Hidden,
            WeatherPanel,
        ))
        .with_child((
            Text::default(),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
}

/// The panels share the arrow keys, so only one is open at a time.
fn toggle_panel(
    actions: Res<Actions>,
    mut open: ResMut<OpenPanel>,
    mut panel: Single<&mut Visibility, With<WeatherPanel>>,
) {
    if actions.toggle_weather_panel {
        *open = match *open {
            OpenPanel::Weather => OpenPanel::None,
            _ => OpenPanel::Weather,
        };
    }
    let wanted = match *open {
        OpenPanel::Weather => Visibility::Visible,
        _ => Visibility::Hidden,
    };
    if **panel != wanted {
        **panel = wanted;
    }
}

/// Arrow presses this frame, with held keys repeating.
fn presses(cursor: &mut PanelCursor, axis: IVec2, dt: f32) -> IVec2 {
    if axis != cursor.held {
        cursor.held = axis;
        cursor.held_for = 0.0;
        cursor.repeat = 0.0;
        return axis;
    }
    if axis == IVec2::ZERO {
        return IVec2::ZERO;
    }
    cursor.held_for += dt;
    if cursor.held_for < REPEAT_DELAY {
        return IVec2::ZERO;
    }
    cursor.repeat += dt;
    if cursor.repeat >= REPEAT_INTERVAL {
        cursor.repeat = 0.0;
        return axis;
    }
    IVec2::ZERO
}

fn steer(
    time: Res<Time>,
    actions: Res<Actions>,
    panel: Single<&Visibility, With<WeatherPanel>>,
    state: Res<WeatherState>,
    simulation: Res<WeatherSimulation>,
    mut cursor: ResMut<PanelCursor>,
    mut control: ResMut<WeatherControl>,
) {
    if **panel == Visibility::Hidden {
        return;
    }
    let press = presses(&mut cursor, actions.panel_axis, time.delta_secs());
    if press.y != 0 {
        cursor.row = (cursor.row as i32 - press.y).rem_euclid(ROWS as i32) as usize;
    }
    if actions.panel_clear_all {
        control.overrides = default();
        info!("weather: every value back to the simulation");
    }
    let selected = row(cursor.row);
    if actions.panel_clear {
        match selected {
            Row::Regime => control.release(simulation.regime_values(), FORCE_BLEND_SECONDS),
            Row::Seed => {}
            Row::Field(field) => control.overrides.set(field, None),
        }
    }
    if press.x == 0 {
        return;
    }
    match selected {
        Row::Regime => {
            // Simulated, then each regime in turn.
            let options = WeatherPreset::ALL.len() as i32 + 1;
            let current = control.forced().map_or(0, |regime| {
                WeatherPreset::ALL
                    .iter()
                    .position(|&r| r == regime)
                    .map_or(0, |i| i as i32 + 1)
            });
            let next = (current + press.x).rem_euclid(options);
            match next {
                0 => control.release(simulation.regime_values(), FORCE_BLEND_SECONDS),
                i => {
                    let regime = WeatherPreset::ALL[i as usize - 1];
                    control.force(simulation.regime_values(), regime, FORCE_BLEND_SECONDS);
                }
            }
        }
        Row::Seed => {
            control.seed = control.seed.wrapping_add_signed(i64::from(press.x));
        }
        Row::Field(field) => {
            let from = control.overrides.get(field).unwrap_or(field.get(&state));
            let next = step_of(field).apply(from, press.x);
            control.overrides.set(field, Some(next));
        }
    }
}

/// The rain, the water it leaves and how it is heard.
#[derive(SystemParam)]
struct Water<'w> {
    rain: Res<'w, Rain>,
    wetness: Res<'w, SurfaceWetness>,
    puddles: Option<Res<'w, PuddleMap>>,
    ear: Option<Res<'w, RainEar>>,
    shelter: Res<'w, Shelter>,
    overhead: Res<'w, ShowerOverhead>,
    storms: Res<'w, StormCells>,
    storm: Res<'w, StormLocal>,
    lightning: Res<'w, Lightning>,
}

fn show_panel(
    panel: Single<(&Visibility, &Children), With<WeatherPanel>>,
    (state, report, control, climate): (
        Res<WeatherState>,
        Res<WeatherReport>,
        Res<WeatherControl>,
        Res<ClimateNow>,
    ),
    (clock, wind, gusts): (Res<WorldClock>, Res<Wind>, Res<GustField>),
    water: Water,
    cursor: Res<PanelCursor>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut texts: Query<&mut Text>,
) {
    let Water {
        rain,
        wetness,
        puddles,
        ear,
        shelter,
        overhead,
        storms,
        storm,
        lightning,
    } = water;
    let (visibility, children) = panel.into_inner();
    if *visibility == Visibility::Hidden {
        return;
    }
    let Some(mut text) = children.first().and_then(|&c| texts.get_mut(c).ok()) else {
        return;
    };
    let mut out = String::new();
    let _ = writeln!(out, "WEATHER  (F4)   up/down pick, left/right change");
    let _ = writeln!(out, "                del: release row, backspace: all");
    let _ = writeln!(
        out,
        "simulated  {} > {} ({:.0}%)  next {}",
        report.from,
        report.to,
        report.progress * 100.0,
        report.next
    );
    let _ = writeln!(
        out,
        "climate    {:+.1} C ({:+.1}..{:+.1})  cloud {:.2}  fog {:.0}%  wet {:.0}%  storm {:.0}%",
        climate.temperature_mean,
        climate.temperature_min,
        climate.temperature_max,
        climate.cloud_cover,
        climate.fog_chance * 100.0,
        climate.precipitation_chance * 100.0,
        climate.thunder_chance * 100.0
    );
    let here = camera
        .single()
        .map_or(wind.speed, |c| wind.speed_at(&gusts, c.translation().xz()));
    let force = beaufort(speed_at_10m(state.wind_speed));
    let _ = writeln!(
        out,
        "wind       F{force} {}  here {here:.1} m/s  aloft {:.1} m/s  x{} time",
        beaufort_name(force),
        wind_aloft(&state, state.cloud_mid_height()).length(),
        clock.time_scale
    );
    let _ = writeln!(
        out,
        "rain       {} {:.1} mm/h  drops {:.1} mm  {:.1} m/s  {:.0} /m3 ({:.0}%)  streaks {:.0} cm",
        rain.class(),
        rain.rate,
        rain.drop_diameter,
        rain.fall_speed,
        rain.density,
        rain.density_fraction() * 100.0,
        rain.streak_length * 100.0
    );
    let _ = writeln!(
        out,
        "surfaces   film {:.2} mm  soak {:.2} mm  puddles {:.1} mm  water {:.0}% of 8 m",
        wetness.film,
        wetness.soak,
        wetness.puddles,
        match (puddles, camera.single()) {
            (Some(puddles), Ok(camera)) => {
                let at = camera.translation();
                100.0 * puddles.water_share(at.x, at.z, 8.0, wetness.surface().puddles)
            }
            _ => 0.0,
        }
    );
    if shower_share(&state) > 0.0 {
        let _ = writeln!(
            out,
            "showers    {:.0}% of the rain  cores {:.1} mm/h  overhead {:.0}%",
            shower_share(&state) * 100.0,
            showers::core_rate(&state),
            overhead.0 * 100.0
        );
    }
    let at = camera
        .single()
        .map_or(Vec2::ZERO, |camera| camera.translation().xz());
    if let Some((cell, distance)) = storms.nearest(at) {
        let _ = writeln!(
            out,
            "storm      {} cells  nearest {:.1} km at {:.0} deg  {} {:.0}%  top {:.1} km",
            storms.cells.len(),
            distance / 1000.0,
            from_of(at - cell.position),
            cell.stage(),
            cell.phase() * 100.0,
            cell.top_now(state.cloud_top) / 1000.0
        );
        let _ = writeln!(
            out,
            "           here: rain {:.1} mm/h  outflow {:.1} m/s  {:+.1} C  sky {:.0}%  light x{:.2}",
            storm.rain,
            storm.outflow.length(),
            storm.cooling,
            storm.cover * 100.0,
            storm.gloom
        );
        let rate: f32 = storms.cells.iter().map(flash_rate).sum();
        let _ = write!(out, "lightning  {rate:.1} flashes/min");
        if let Some(last) = lightning.last {
            let kind = match last.kind {
                FlashKind::Ground => "ground",
                FlashKind::InCloud => "cloud",
            };
            let _ = write!(
                out,
                "  last: {kind} {:.1} km at {:.0} deg, {} strokes, {:.1} lx, {:.0} s ago",
                last.distance / 1000.0,
                last.bearing,
                last.strokes,
                last.lux,
                last.seconds_ago
            );
            if last.thunder_in() > 0.0 {
                let _ = write!(out, ", thunder in {:.1} s", last.thunder_in());
            }
        }
        let _ = writeln!(out);
    }
    if let Some(ear) = ear {
        let _ = writeln!(
            out,
            "rain sound {:.2} mm/h  grass {:.0}%  soil {:.0}%  water {:.0}%  cover {:.0}%",
            ear.rate,
            ear.around.grass * 100.0,
            ear.around.soil * 100.0,
            ear.around.water * 100.0,
            shelter.cover * 100.0
        );
    }
    let _ = writeln!(out);
    for index in 0..ROWS {
        let marker = if index == cursor.row { '>' } else { ' ' };
        let line = match row(index) {
            Row::Regime => match report.forced {
                Some((regime, progress)) if progress < 1.0 => {
                    format!("regime         {regime} (forcing {:.0}%)", progress * 100.0)
                }
                Some((regime, _)) => format!("regime       * {regime}"),
                None => "regime         simulated".to_owned(),
            },
            Row::Seed => format!("seed           {}", control.seed),
            Row::Field(field) => {
                let step = step_of(field);
                let forced = if control.overrides.get(field).is_some() {
                    '*'
                } else {
                    ' '
                };
                format!(
                    "{:<14} {forced} {:.*}{}",
                    label(field),
                    step.decimals,
                    field.get(&state),
                    step.unit
                )
            }
        };
        let _ = writeln!(out, "{marker} {line}");
    }
    text.0 = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stay_in_range() {
        for field in Field::ALL {
            let step = step_of(field);
            let mut value = step.min;
            for _ in 0..2_000 {
                value = step.apply(value, 1);
                assert!(value >= step.min && value <= step.max, "{field:?} {value}");
            }
            for _ in 0..2_000 {
                value = step.apply(value, -1);
                assert!(value >= step.min && value <= step.max, "{field:?} {value}");
            }
        }
        // Fog density leaves zero and comes back to it.
        let fog = step_of(Field::FogDensity);
        assert!(fog.apply(0.0, 1) > 0.0);
        let mut value = 1e-3;
        for _ in 0..100 {
            value = fog.apply(value, -1);
        }
        assert_eq!(value, 0.0);
        // The wind direction wraps.
        assert_eq!(step_of(Field::WindFrom).apply(357.5, 1), 2.5);
    }

    #[test]
    fn held_keys_repeat() {
        let mut cursor = PanelCursor::default();
        let right = IVec2::X;
        assert_eq!(presses(&mut cursor, right, 0.016), right);
        let mut count = 0;
        for _ in 0..60 {
            count += presses(&mut cursor, right, 1.0 / 60.0).x;
        }
        // About (1 - 0.35) / 0.05 = 13 repeats in the first second.
        assert!((10..=14).contains(&count), "{count}");
        assert_eq!(presses(&mut cursor, IVec2::ZERO, 0.016), IVec2::ZERO);
    }
}
