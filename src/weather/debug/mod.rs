/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Weather tab of the debug panel (`debug::panel`): live weather
//! values, and controls to force any value, jump to a regime and change
//! the seed.
//!
//! A button for each regime blends to it over [`FORCE_BLEND_SECONDS`], and
//! one more blends back to the simulation. Each value has a slider and a
//! pair of step buttons: changing a value forces it, starting from its
//! live value, and ticks its box. Unticking the box hands the value back
//! to the simulation, and one button hands back every value. The storm
//! section brings a storm cell in from upwind and strikes lightning in
//! front of the camera, as their keys do, at a distance and strength that
//! can be set.

use std::fmt::Write;

use bevy::{ecs::system::SystemParam, prelude::*};
use bevy_mod_imgui::ImguiContext;
use imgui::{Drag, SliderFlags, TreeNodeFlags, Ui};

use super::{
    WeatherPreset, WeatherState, WeatherSystems,
    climate::ClimateNow,
    precipitation::{Rain, ShowerOverhead, shower_share, showers},
    simulation::{FORCE_BLEND_SECONDS, Field, WeatherControl, WeatherReport, WeatherSimulation},
    storm::{
        Lightning, LightningFlash, StormCells, StormLocal,
        lightning::{FlashKind, debug_strike, flash_rate},
    },
    wetness::SurfaceWetness,
    wind::{beaufort, beaufort_name, speed_at_10m, wind_aloft},
};
use crate::{
    audio::weather::rain::{RainEar, Shelter},
    core::time::WorldClock,
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
    render::MainCamera,
    world::{
        terrain::{Heightmap, ground::PuddleMap},
        wind::{GustField, Wind, from_of},
    },
};

/// A summoned cell: how far upwind it is put (metres) and how strong it
/// is, to begin with, and how far through its life, so that it is mature
/// when it arrives.
const SUMMON_DISTANCE: f32 = 5_500.0;
const SUMMON_INTENSITY: f32 = 0.9;
const SUMMON_PHASE: f32 = 0.34;
/// How far ahead a strike lands, metres, to begin with.
const STRIKE_DISTANCE: f32 = 900.0;
/// The regime buttons stand this many to a line.
const REGIMES_A_LINE: usize = 5;
/// How wide the value sliders are, pixels.
const SLIDER_WIDTH: f32 = 260.0;
/// How far in the readouts stand from their names, pixels.
const READOUT_INDENT: f32 = 90.0;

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
    /// The value `delta` steps on from `value` (the step buttons).
    fn apply(self, value: f32, delta: i32) -> f32 {
        let next = if self.factor {
            // Leave zero for the smallest useful value.
            let from = if value <= 0.0 { 1e-4 } else { value };
            let next = from * self.by.powi(delta);
            if next < 1e-4 { 0.0 } else { next }
        } else {
            value + self.by * delta as f32
        };
        self.settle(next)
    }

    /// A value brought into the range (the slider, and a typed value).
    fn settle(self, value: f32) -> f32 {
        if self.wrap {
            value.rem_euclid(self.max - self.min) + self.min
        } else {
            value.clamp(self.min, self.max)
        }
    }

    /// How the slider writes the value (a C format string).
    fn format(self) -> String {
        format!("%.{}f{}", self.decimals, self.unit)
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

/// What the storm section's buttons make, and how many strikes there
/// have been.
#[derive(Clone, Copy, Debug)]
struct Tools {
    summon_distance: f32,
    summon_intensity: f32,
    strike_distance: f32,
    strikes: u32,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            summon_distance: SUMMON_DISTANCE,
            summon_intensity: SUMMON_INTENSITY,
            strike_distance: STRIKE_DISTANCE,
            strikes: 0,
        }
    }
}

/// What was asked for under the tab this frame.
#[derive(Debug, Default)]
struct Asked {
    /// A regime to blend to, or `Some(None)` to go back to the simulation.
    regime: Option<Option<WeatherPreset>>,
    seed: Option<u64>,
    /// Values to force, or to hand back with `None`.
    values: Vec<(Field, Option<f32>)>,
    release_values: bool,
    summon: bool,
    strike: bool,
}

pub(super) fn build(app: &mut App) {
    // The readouts are of the frame before: the tab is drawn ahead of the
    // simulation, so that what it asks for is in this frame's weather.
    app.add_systems(
        Update,
        draw.in_set(PanelSystems::Tabs)
            .before(WeatherSystems::Simulate),
    );
}

/// The weather, what steers it and the climate behind it.
#[derive(SystemParam)]
struct Air<'w> {
    state: Res<'w, WeatherState>,
    report: Res<'w, WeatherReport>,
    control: ResMut<'w, WeatherControl>,
    simulation: Res<'w, WeatherSimulation>,
    climate: Res<'w, ClimateNow>,
}

/// Where the camera is, and the clock and the wind there.
#[derive(SystemParam)]
struct Place<'w, 's> {
    clock: Res<'w, WorldClock>,
    wind: Res<'w, Wind>,
    gusts: Res<'w, GustField>,
    camera: Query<'w, 's, &'static GlobalTransform, With<MainCamera>>,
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
}

/// The storm cells and their lightning, and what a strike needs.
#[derive(SystemParam)]
struct Storms<'w> {
    cells: ResMut<'w, StormCells>,
    local: Res<'w, StormLocal>,
    lightning: ResMut<'w, Lightning>,
    heightmap: Option<Res<'w, Heightmap>>,
    begun: MessageWriter<'w, LightningFlash>,
}

/// Readouts: on each line a name, then what is read.
fn readouts(ui: &Ui, lines: &[(&str, String)]) {
    for (name, reading) in lines {
        ui.text(name);
        ui.same_line_with_pos(READOUT_INDENT);
        ui.text_wrapped(reading);
    }
}

/// The regime that holds, a button for each regime and the seed.
fn regime_section(ui: &Ui, report: &WeatherReport, control: &WeatherControl, asked: &mut Asked) {
    ui.text(match report.forced {
        Some((regime, progress)) if progress < 1.0 => {
            format!("regime: {regime} (forcing {:.0}%)", progress * 100.0)
        }
        Some((regime, _)) => format!("regime: {regime}, held"),
        None => "regime: simulated".to_owned(),
    });
    for (at, regime) in WeatherPreset::ALL.into_iter().enumerate() {
        if at % REGIMES_A_LINE != 0 {
            ui.same_line();
        }
        if ui.button(regime.to_string()) {
            asked.regime = Some(Some(regime));
        }
    }
    ui.same_line();
    if ui.button("back to the simulation") {
        asked.regime = Some(None);
    }
    let mut seed = control.seed;
    ui.set_next_item_width(SLIDER_WIDTH);
    if ui.input_scalar("seed", &mut seed).step(1).build() {
        asked.seed = Some(seed);
    }
}

/// Every value that can be forced: a box that is ticked while it is, step
/// buttons and a slider.
fn values_section(ui: &Ui, state: &WeatherState, control: &WeatherControl, asked: &mut Asked) {
    if ui.button("hand every value back") {
        asked.release_values = true;
    }
    ui.same_line();
    ui.text_disabled("a ticked value is forced");
    for (at, field) in Field::ALL.into_iter().enumerate() {
        let _id = ui.push_id_usize(at);
        let step = step_of(field);
        let live = field.get(state);
        let forced = control.overrides.get(field);
        let from = forced.unwrap_or(live);
        let mut on = forced.is_some();
        if ui.checkbox("##forced", &mut on) {
            asked.values.push((field, on.then_some(live)));
        }
        ui.same_line();
        {
            // Held, a step button goes on stepping.
            let _held = ui.push_button_repeat(true);
            for (name, delta) in [("-", -1), ("+", 1)] {
                if ui.button(name) {
                    asked.values.push((field, Some(step.apply(from, delta))));
                }
                ui.same_line();
            }
        }
        let flags = if step.factor {
            SliderFlags::LOGARITHMIC
        } else {
            SliderFlags::empty()
        };
        let mut value = from;
        ui.set_next_item_width(SLIDER_WIDTH);
        if ui
            .slider_config(label(field), step.min, step.max)
            .display_format(step.format())
            .flags(flags)
            .build(&mut value)
        {
            asked.values.push((field, Some(step.settle(value))));
        }
    }
}

/// The Weather tab: the regime and the seed, the values that can be
/// forced, the storm cells and lightning, and what the weather is doing.
fn draw(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    air: Air,
    place: Place,
    water: Water,
    mut storms: Storms,
    mut tools: Local<Tools>,
) {
    let Air {
        state,
        report,
        mut control,
        simulation,
        climate,
    } = air;
    let Place {
        clock,
        wind,
        gusts,
        camera,
    } = place;
    let Water {
        rain,
        wetness,
        puddles,
        ear,
        shelter,
        overhead,
    } = water;
    let at = camera
        .single()
        .map_or(Vec2::ZERO, |camera| camera.translation().xz());
    let mut asked = Asked::default();
    panel::tab(&mut context, &open, OpenPanel::Weather, |ui| {
        if ui.collapsing_header("Regime and seed", TreeNodeFlags::DEFAULT_OPEN) {
            regime_section(ui, &report, &control, &mut asked);
        }
        if ui.collapsing_header("Values", TreeNodeFlags::DEFAULT_OPEN) {
            values_section(ui, &state, &control, &mut asked);
        }
        if ui.collapsing_header("Storm and lightning", TreeNodeFlags::DEFAULT_OPEN) {
            if ui.button("summon a storm cell") {
                asked.summon = true;
            }
            ui.same_line();
            ui.set_next_item_width(SLIDER_WIDTH * 0.5);
            Drag::new("m upwind")
                .range(1_000.0, 12_000.0)
                .speed(50.0)
                .display_format("%.0f")
                .build(ui, &mut tools.summon_distance);
            ui.same_line();
            ui.set_next_item_width(SLIDER_WIDTH * 0.5);
            ui.slider_config("intensity", 0.0, 1.0)
                .display_format("%.2f")
                .build(&mut tools.summon_intensity);
            if ui.button("strike lightning") {
                asked.strike = true;
            }
            ui.same_line();
            ui.set_next_item_width(SLIDER_WIDTH * 0.5);
            Drag::new("m ahead")
                .range(100.0, 5_000.0)
                .speed(10.0)
                .display_format("%.0f")
                .build(ui, &mut tools.strike_distance);
            let mut lines = Vec::new();
            match storms.cells.nearest(at) {
                Some((cell, distance)) => {
                    lines.push((
                        "storm",
                        format!(
                            "{} cells  nearest {:.1} km at {:.0} deg  {} {:.0}%  top {:.1} km",
                            storms.cells.cells.len(),
                            distance / 1000.0,
                            from_of(at - cell.position),
                            cell.stage(),
                            cell.phase() * 100.0,
                            cell.top_now(state.cloud_top) / 1000.0
                        ),
                    ));
                    lines.push((
                        "here",
                        format!(
                            "rain {:.1} mm/h  outflow {:.1} m/s  {:+.1} C  sky {:.0}%  light x{:.2}",
                            storms.local.rain,
                            storms.local.outflow.length(),
                            storms.local.cooling,
                            storms.local.cover * 100.0,
                            storms.local.gloom
                        ),
                    ));
                }
                None => lines.push(("storm", "no cells".to_owned())),
            }
            let rate: f32 = storms.cells.cells.iter().map(flash_rate).sum();
            let mut flashes = format!("{rate:.1} flashes/min");
            if let Some(last) = storms.lightning.last {
                let kind = match last.kind {
                    FlashKind::Ground => "ground",
                    FlashKind::InCloud => "cloud",
                };
                let _ = write!(
                    flashes,
                    "  last: {kind} {:.1} km at {:.0} deg, {} strokes, {:.1} lx, {:.0} s ago",
                    last.distance / 1000.0,
                    last.bearing,
                    last.strokes,
                    last.lux,
                    last.seconds_ago
                );
                if last.thunder_in() > 0.0 {
                    let _ = write!(flashes, ", thunder in {:.1} s", last.thunder_in());
                }
            }
            lines.push(("lightning", flashes));
            readouts(ui, &lines);
        }
        if ui.collapsing_header("Now", TreeNodeFlags::DEFAULT_OPEN) {
            let mut lines = vec![
                (
                    "simulated",
                    format!(
                        "{} > {} ({:.0}%)  next {}",
                        report.from,
                        report.to,
                        report.progress * 100.0,
                        report.next
                    ),
                ),
                (
                    "climate",
                    format!(
                        "{:+.1} C ({:+.1}..{:+.1})  cloud {:.2}  fog {:.0}%  wet {:.0}%  storm {:.0}%",
                        climate.temperature_mean,
                        climate.temperature_min,
                        climate.temperature_max,
                        climate.cloud_cover,
                        climate.fog_chance * 100.0,
                        climate.precipitation_chance * 100.0,
                        climate.thunder_chance * 100.0
                    ),
                ),
            ];
            let here = camera
                .single()
                .map_or(wind.speed, |c| wind.speed_at(&gusts, c.translation().xz()));
            let force = beaufort(speed_at_10m(state.wind_speed));
            lines.push((
                "wind",
                format!(
                    "F{force} {}  here {here:.1} m/s  aloft {:.1} m/s  x{} time",
                    beaufort_name(force),
                    wind_aloft(&state, state.cloud_mid_height()).length(),
                    clock.time_scale
                ),
            ));
            lines.push((
                "rain",
                format!(
                    "{} {:.1} mm/h  drops {:.1} mm  {:.1} m/s  {:.0} /m3 ({:.0}%)  streaks {:.0} cm",
                    rain.class(),
                    rain.rate,
                    rain.drop_diameter,
                    rain.fall_speed,
                    rain.density,
                    rain.density_fraction() * 100.0,
                    rain.streak_length * 100.0
                ),
            ));
            lines.push((
                "surfaces",
                format!(
                    "film {:.2} mm  soak {:.2} mm  puddles {:.1} mm  water {:.0}% of 8 m",
                    wetness.film,
                    wetness.soak,
                    wetness.puddles,
                    match (&puddles, camera.single()) {
                        (Some(puddles), Ok(camera)) => {
                            let at = camera.translation();
                            100.0 * puddles.water_share(at.x, at.z, 8.0, wetness.surface().puddles)
                        }
                        _ => 0.0,
                    }
                ),
            ));
            if shower_share(&state) > 0.0 {
                lines.push((
                    "showers",
                    format!(
                        "{:.0}% of the rain  cores {:.1} mm/h  overhead {:.0}%",
                        shower_share(&state) * 100.0,
                        showers::core_rate(&state),
                        overhead.0 * 100.0
                    ),
                ));
            }
            if let Some(ear) = &ear {
                lines.push((
                    "rain sound",
                    format!(
                        "{:.2} mm/h  grass {:.0}%  soil {:.0}%  water {:.0}%  cover {:.0}%",
                        ear.rate,
                        ear.around.grass * 100.0,
                        ear.around.soil * 100.0,
                        ear.around.water * 100.0,
                        shelter.cover * 100.0
                    ),
                ));
            }
            readouts(ui, &lines);
        }
    });

    match asked.regime {
        Some(Some(regime)) => {
            control.force(simulation.regime_values(), regime, FORCE_BLEND_SECONDS);
            info!("weather: forcing {regime}");
        }
        Some(None) if control.forced().is_some() => {
            control.release(simulation.regime_values(), FORCE_BLEND_SECONDS);
            info!("weather: back to the simulation");
        }
        _ => {}
    }
    if let Some(seed) = asked.seed {
        control.seed = seed;
    }
    if asked.release_values {
        control.overrides = default();
        info!("weather: every value back to the simulation");
    }
    for (field, value) in asked.values {
        control.overrides.set(field, value);
    }
    if asked.summon {
        storms.cells.place(
            &state,
            at,
            (tools.summon_distance, 0.0),
            SUMMON_PHASE,
            tools.summon_intensity,
        );
        info!("storm: a cell {:.0} m upwind", tools.summon_distance);
    }
    if let (true, Ok(camera)) = (asked.strike, camera.single()) {
        tools.strikes += 1;
        let flash = debug_strike(
            camera.translation(),
            camera.forward().as_vec3(),
            tools.strike_distance,
            &state,
            storms.heightmap.as_deref(),
            0x7AB5 ^ tools.strikes.wrapping_mul(0x9E37_79B9),
        );
        storms.begun.write(LightningFlash(flash.clone()));
        storms.lightning.strike(flash, camera.translation());
    }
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
    fn sliders_stay_in_range() {
        for field in Field::ALL {
            let step = step_of(field);
            for value in [f32::MIN, step.min, step.max, f32::MAX] {
                let settled = step.settle(value);
                assert!(
                    settled >= step.min && settled <= step.max,
                    "{field:?} {settled}"
                );
            }
            // A value in the range is left as it is.
            let middle = (step.min + step.max) * 0.5;
            assert_eq!(step.settle(middle), middle);
        }
        // The far end of the wind direction is its near end.
        assert_eq!(step_of(Field::WindFrom).settle(360.0), 0.0);
        assert_eq!(step_of(Field::CloudBase).format(), "%.0f m");
        assert_eq!(step_of(Field::FogDensity).format(), "%.5f /m");
    }
}
