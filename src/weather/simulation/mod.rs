/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The weather simulation. Seeded and deterministic: the weather at any
//! moment is a pure function of the seed and the world clock, so it
//! follows the clock's time scale, survives scrubbing and day jumps, and
//! the same seed and date always give the same weather.
//!
//! 1. [`regimes`]: which regime holds in each two-hour slot (a Markov chain
//!    weighted by the month's climate and the time of day). Each slot
//!    blends from the previous slot's regime to its own, so regimes change
//!    over hours without a step.
//! 2. [`compose`]: the blended regime becomes the weather now, from the
//!    climate (temperature, humidity, wind), the daily cycle ([`diurnal`]:
//!    temperature curve, dawn mist, afternoon wind, evening calm), slow
//!    seeded variation within a regime ([`noise`]) and the recent rain
//!    (wetness).
//! 3. A forced regime (keys `1` to `5`, the debug panel, captures) blends in
//!    over real seconds and back out when released (`0`); forced values
//!    from the debug panel replace single fields last.
//!
//! Regimes describe the sky and the anomalies of the air (temperature
//! relative to the month, wind relative to a month with a 2.5 m/s mean);
//! forced blends work on these regime values, before the climate and the
//! daily cycle are applied, so releasing a forced regime cannot jump.

pub mod diurnal;
pub mod noise;
pub mod regimes;

use bevy::prelude::*;

use super::{
    WeatherPreset, WeatherState, WeatherSystems,
    climate::{Climate, ClimateNow, ClimateTable},
};
use crate::{
    core::{Settings, time::WorldClock},
    input::Actions,
};
use regimes::{EPOCH_JULIAN_DAY, Place, RegimeChain};

/// Real seconds a forced regime (or the release back to the simulation)
/// takes to blend.
pub const FORCE_BLEND_SECONDS: f32 = 20.0;
/// Noise streams.
const COVER: u64 = 10;
const BASE: u64 = 11;
const DIRECTION_SLOW: u64 = 12;
const DIRECTION_FAST: u64 = 13;
const SPEED: u64 = 14;
const GRADIENT: u64 = 15;
const TEMPERATURE: u64 = 16;
const SHOWERS: u64 = 17;
const WINDY: u64 = 18;
/// Windy spells: on some days a deep pressure gradient strengthens the
/// wind of any regime by up to this factor.
const WINDY_BOOST: f32 = 1.0;
/// Prevailing wind direction (degrees from), and how far it wanders.
const PREVAILING_FROM: f32 = 270.0;
const DIRECTION_SWING_SLOW: f32 = 75.0;
const DIRECTION_SWING_FAST: f32 = 25.0;
/// The regimes' wind speeds are for a month whose mean 10 m wind is this.
const REFERENCE_WIND: f32 = 2.5;
/// Past precipitation that still wets the ground: bins of this length,
/// three days of them.
const WETNESS_BIN_HOURS: f64 = 0.5;
const WETNESS_BINS: i64 = 144;
/// Precipitation (mm) that wets the ground to 63%.
const WETTING_MM: f32 = 1.5;

/// How the simulation is steered: the seed, a forced regime and forced
/// values (debug panel).
#[derive(Resource, Clone, Debug)]
pub struct WeatherControl {
    pub seed: u64,
    force: Option<Force>,
    /// Values that replace the simulated ones.
    pub overrides: Overrides,
}

/// A blend from a snapshot of the regime values to a regime (or back to
/// the simulation).
#[derive(Clone, Copy, Debug)]
struct Force {
    from: WeatherState,
    to: Option<WeatherPreset>,
    progress: f32,
    seconds: f32,
    /// How much the forced regime's wetness weighs at the start of the
    /// blend, and the forced wetness from the start to the end.
    from_weight: f32,
    wetness: (f32, f32),
}

impl Force {
    /// How much the forced regime's own values weigh now.
    fn weight(&self) -> f32 {
        let t = smootherstep(self.progress);
        match self.to {
            Some(_) => self.from_weight + (1.0 - self.from_weight) * t,
            None => self.from_weight * (1.0 - t),
        }
    }

    /// The forced wetness now (weighed by [`Self::weight`]).
    fn wetness(&self) -> f32 {
        let t = smootherstep(self.progress);
        self.wetness.0 + (self.wetness.1 - self.wetness.0) * t
    }
}

/// Forced values, one per [`Field`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Overrides {
    pub values: [Option<f32>; Field::ALL.len()],
}

impl Overrides {
    pub fn get(&self, field: Field) -> Option<f32> {
        self.values[field.index()]
    }

    #[expect(dead_code, reason = "the weather debug panel sets values")]
    pub fn set(&mut self, field: Field, value: Option<f32>) {
        self.values[field.index()] = value;
    }
}

/// A field of [`WeatherState`] that can be forced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    CloudCover,
    CloudType,
    CloudBase,
    Mist,
    FogDensity,
    FogHeight,
    WindFrom,
    WindSpeed,
    GradientWind,
    Gustiness,
    Precipitation,
    Temperature,
    Humidity,
    Wetness,
    StormEnergy,
}

impl Field {
    pub const ALL: [Self; 15] = [
        Self::CloudCover,
        Self::CloudType,
        Self::CloudBase,
        Self::Mist,
        Self::FogDensity,
        Self::FogHeight,
        Self::WindFrom,
        Self::WindSpeed,
        Self::GradientWind,
        Self::Gustiness,
        Self::Precipitation,
        Self::Temperature,
        Self::Humidity,
        Self::Wetness,
        Self::StormEnergy,
    ];

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|&f| f == self)
            .expect("field is listed")
    }

    #[expect(dead_code, reason = "the weather debug panel shows values")]
    pub fn get(self, w: &WeatherState) -> f32 {
        match self {
            Self::CloudCover => w.cloud_cover,
            Self::CloudType => w.cloud_type,
            Self::CloudBase => w.cloud_base,
            Self::Mist => w.mist,
            Self::FogDensity => w.fog_density,
            Self::FogHeight => w.fog_height,
            Self::WindFrom => w.wind_from,
            Self::WindSpeed => w.wind_speed,
            Self::GradientWind => w.gradient_wind,
            Self::Gustiness => w.gustiness,
            Self::Precipitation => w.precipitation,
            Self::Temperature => w.temperature,
            Self::Humidity => w.humidity,
            Self::Wetness => w.wetness,
            Self::StormEnergy => w.storm_energy,
        }
    }

    pub fn set(self, w: &mut WeatherState, value: f32) {
        match self {
            Self::CloudCover => w.cloud_cover = value,
            Self::CloudType => w.cloud_type = value,
            Self::CloudBase => {
                let depth = w.cloud_top - w.cloud_base;
                w.cloud_base = value;
                w.cloud_top = value + depth;
            }
            Self::Mist => w.mist = value,
            Self::FogDensity => w.fog_density = value,
            Self::FogHeight => w.fog_height = value,
            Self::WindFrom => w.wind_from = value,
            Self::WindSpeed => w.wind_speed = value,
            Self::GradientWind => w.gradient_wind = value,
            Self::Gustiness => w.gustiness = value,
            Self::Precipitation => w.precipitation = value,
            Self::Temperature => w.temperature = value,
            Self::Humidity => w.humidity = value,
            Self::Wetness => w.wetness = value,
            Self::StormEnergy => w.storm_energy = value,
        }
    }
}

/// The ground's wetness under a forced regime: as after a couple of hours
/// of its rain.
fn forced_wetness(regime: WeatherPreset) -> f32 {
    let state = regime.state();
    state
        .wetness
        .max(1.0 - (-state.precipitation * 2.0 / WETTING_MM).exp())
}

impl WeatherControl {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            force: None,
            overrides: Overrides::default(),
        }
    }

    /// Blends to `regime` over `seconds` of real time and holds it. `from`
    /// is the current regime values ([`WeatherSimulation::regime_values`]).
    pub fn force(&mut self, from: &WeatherState, regime: WeatherPreset, seconds: f32) {
        self.force = Some(Force {
            from: *from,
            to: Some(regime),
            progress: 0.0,
            seconds: seconds.max(1e-3),
            from_weight: self.force.map_or(0.0, |f| f.weight()),
            wetness: (
                self.force.map_or(forced_wetness(regime), |f| f.wetness()),
                forced_wetness(regime),
            ),
        });
    }

    /// Jumps to `regime` and holds it (captures).
    pub fn hold(&mut self, regime: WeatherPreset) {
        self.force = Some(Force {
            from: regime.state(),
            to: Some(regime),
            progress: 1.0,
            seconds: 1.0,
            from_weight: 1.0,
            wetness: (forced_wetness(regime), forced_wetness(regime)),
        });
    }

    /// Blends back to the simulated weather from the current regime values.
    pub fn release(&mut self, from: &WeatherState, seconds: f32) {
        if let Some(force) = self.force {
            self.force = Some(Force {
                from: *from,
                to: None,
                progress: 0.0,
                seconds: seconds.max(1e-3),
                from_weight: force.weight(),
                wetness: (force.wetness(), force.wetness()),
            });
        }
    }

    /// The regime being forced, if any.
    pub fn forced(&self) -> Option<WeatherPreset> {
        self.force.and_then(|f| f.to)
    }
}

/// What the simulation is doing, for the overlay and the debug panel.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WeatherReport {
    /// The regimes being blended: from `from` to `to`, `progress` of the
    /// way (each regime is at its fullest mid-slot).
    pub from: WeatherPreset,
    pub to: WeatherPreset,
    pub progress: f32,
    /// The regime after `to`.
    pub next: WeatherPreset,
    /// A forced regime, and how far its blend is.
    pub forced: Option<(WeatherPreset, f32)>,
    pub seed: u64,
}

/// The chain of regimes (cached; rebuilt when the seed or place changes)
/// and the regime values last used.
#[derive(Resource, Clone, Debug)]
pub struct WeatherSimulation {
    chain: RegimeChain,
    regime_values: WeatherState,
}

impl WeatherSimulation {
    /// The regime values behind the current weather (after any forced
    /// blend, before the climate and the daily cycle).
    pub fn regime_values(&self) -> &WeatherState {
        &self.regime_values
    }
}

fn place_of(clock: &WorldClock) -> Place {
    Place {
        latitude_deg: clock.latitude_deg,
        longitude_deg: clock.longitude_deg,
        utc_offset_hours: clock.utc_offset_hours,
    }
}

pub(super) fn build(app: &mut App) {
    let seed = app.world().resource::<Settings>().weather.seed;
    let clock = app.world().resource::<WorldClock>().clone();
    let table = app.world().resource::<Climate>().0.clone();
    let climate = *app.world().resource::<ClimateNow>();
    let mut simulation = WeatherSimulation {
        chain: RegimeChain::new(seed, place_of(&clock)),
        regime_values: WeatherState::default(),
    };
    let control = WeatherControl::new(seed);
    let (state, report) = simulation.weather(&clock, &table, &climate, &control);
    app.insert_resource(state)
        .insert_resource(report)
        .insert_resource(simulation)
        .insert_resource(control)
        .add_systems(
            Update,
            (follow_keys, simulate)
                .chain()
                .in_set(WeatherSystems::Simulate),
        );
}

fn follow_keys(
    actions: Res<Actions>,
    simulation: Res<WeatherSimulation>,
    mut control: ResMut<WeatherControl>,
) {
    if let Some(regime) = actions
        .weather_preset
        .and_then(|index| WeatherPreset::ALL.get(index))
    {
        control.force(simulation.regime_values(), *regime, FORCE_BLEND_SECONDS);
        info!("weather: forcing {regime}");
    }
    if actions.weather_release && control.forced().is_some() {
        control.release(simulation.regime_values(), FORCE_BLEND_SECONDS);
        info!("weather: back to the simulation");
    }
}

fn simulate(
    time: Res<Time>,
    clock: Res<WorldClock>,
    climate: (Res<Climate>, Res<ClimateNow>),
    mut simulation: ResMut<WeatherSimulation>,
    mut control: ResMut<WeatherControl>,
    mut state: ResMut<WeatherState>,
    mut report: ResMut<WeatherReport>,
) {
    let (table, now) = climate;
    let place = place_of(&clock);
    if simulation.chain.seed() != control.seed || simulation.chain.place() != place {
        simulation.chain = RegimeChain::new(control.seed, place);
        info!("weather: seed {}", control.seed);
    }
    // A forced blend moves on real time: it is a control, not weather.
    control.advance(time.delta_secs());
    let (next, next_report) = simulation.weather(&clock, &table.0, &now, &control);
    state.set_if_neq(next);
    report.set_if_neq(next_report);
}

impl WeatherControl {
    fn advance(&mut self, real_seconds: f32) {
        if let Some(force) = &mut self.force {
            force.progress = (force.progress + real_seconds / force.seconds).min(1.0);
            if force.to.is_none() && force.progress >= 1.0 {
                self.force = None;
            }
        }
    }
}

fn smootherstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl WeatherSimulation {
    /// The regime blend for a Julian day: a quadratic B-spline through the
    /// previous, current and next slots' regimes, so the values and their
    /// rates of change are continuous and no regime changes faster than
    /// over one slot.
    fn blend(&mut self, julian_day: f64, table: &ClimateTable) -> (WeatherState, WeatherReport) {
        let (slot, fraction) = RegimeChain::slot_of(julian_day);
        let previous = self.chain.regime(slot - 1, table);
        let current = self.chain.regime(slot, table);
        let next = self.chain.regime(slot + 1, table);
        let f = fraction as f32;
        let w_previous = 0.5 * (1.0 - f) * (1.0 - f);
        let w_next = 0.5 * f * f;
        let w_current = 1.0 - w_previous - w_next;
        let near = previous
            .state()
            .lerp(&current.state(), w_current / (w_previous + w_current));
        let (from, to, progress) = if f < 0.5 {
            (previous, current, 0.5 + f)
        } else {
            (current, next, f - 0.5)
        };
        (
            near.lerp(&next.state(), w_next),
            WeatherReport {
                from,
                to,
                progress,
                next: self.chain.regime(slot + 2, table),
                forced: None,
                seed: self.chain.seed(),
            },
        )
    }

    /// Precipitation (mm/h) the regimes give at a Julian day.
    fn nominal_rate(&mut self, julian_day: f64, table: &ClimateTable) -> f32 {
        self.blend(julian_day, table).0.precipitation
    }

    /// Water fallen recently, weighted by how much of it has dried since,
    /// mm: the regimes' rate summed over half-hour bins fixed in time (the
    /// current bin counts what has fallen so far), so the sum is
    /// continuous as time moves on.
    fn recent_water(&mut self, julian_day: f64, table: &ClimateTable, dry_hours: f32) -> f32 {
        let hours = (julian_day - EPOCH_JULIAN_DAY) * 24.0;
        let bin = (hours / WETNESS_BIN_HOURS).floor();
        let mut water = 0.0;
        for back in 0..WETNESS_BINS {
            let start = (bin - back as f64) * WETNESS_BIN_HOURS;
            let end = (start + WETNESS_BIN_HOURS).min(hours);
            let rate = self.nominal_rate(EPOCH_JULIAN_DAY + start / 24.0, table);
            let age = (hours - 0.5 * (start + end)) as f32;
            // Taper the oldest bins so none drops out with a step.
            let taper = 1.0 - smoothstep(56.0, 71.0, age);
            water += rate * (end - start) as f32 * (-age / dry_hours).exp() * taper;
        }
        water
    }

    /// The weather for the clock: regime blend, forced blend, then the
    /// climate, the daily cycle and variation, then forced values.
    fn weather(
        &mut self,
        clock: &WorldClock,
        table: &ClimateTable,
        climate: &ClimateNow,
        control: &WeatherControl,
    ) -> (WeatherState, WeatherReport) {
        let julian_day = clock.julian_day();
        let (simulated, mut report) = self.blend(julian_day, table);
        let (values, forced_weight) = match control.force {
            Some(f) => {
                let target = f.to.map_or(simulated, WeatherPreset::state);
                (f.from.lerp(&target, smootherstep(f.progress)), f.weight())
            }
            None => (simulated, 0.0),
        };
        self.regime_values = values;
        report.forced = control.force.and_then(|f| f.to.map(|to| (to, f.progress)));

        let local = clock.local();
        let day_of_year = local.day_of_year() as f32 + (local.hours / 24.0) as f32;
        let solar_hour = ((julian_day.fract() + 0.5) * 24.0 + clock.longitude_deg / 15.0)
            .rem_euclid(24.0) as f32;
        let sunrise = diurnal::sunrise_hour(clock.latitude_deg as f32, day_of_year);
        let hours = (julian_day - EPOCH_JULIAN_DAY) * 24.0;
        let mut state = compose(&values, climate, solar_hour, sunrise, hours, control.seed);

        // The ground remembers the rain; it dries faster when warm. A
        // forced regime brings its own wetness in with it.
        let dry_hours = (40.0 * 0.5f32.powf(state.temperature / 10.0)).clamp(6.0, 72.0);
        let water = self.recent_water(julian_day, table, dry_hours);
        let dew = smoothstep(0.88, 0.98, state.humidity) * 0.35;
        let simulated_wetness = (1.0 - (-water / WETTING_MM).exp()).max(dew);
        let forced_wetness = control.force.map_or(0.0, |f| f.wetness());
        state.wetness = simulated_wetness + (forced_wetness - simulated_wetness) * forced_weight;

        for field in Field::ALL {
            if let Some(value) = control.overrides.get(field) {
                field.set(&mut state, value);
            }
        }
        (state.sanitized(), report)
    }
}

/// The weather now from regime values: the climate's temperature,
/// humidity and wind, the daily cycle, and slow variation within the
/// regime. `hours` is the time since the epoch (noise input).
pub fn compose(
    values: &WeatherState,
    climate: &ClimateNow,
    solar_hour: f32,
    sunrise: f32,
    hours: f64,
    seed: u64,
) -> WeatherState {
    let n = |stream: u64, period: f64| noise::smooth(seed, stream, hours, period);
    let mut w = *values;

    // Clouds vary within a regime.
    w.cloud_cover = (w.cloud_cover + 0.06 * n(COVER, 5.0)).clamp(0.0, 1.0);
    let lift = 1.0 + 0.12 * n(BASE, 7.0);
    w.cloud_base *= lift;
    w.cloud_top *= lift;

    // Wind: the month's strength, the daily cycle, slow variation and a
    // direction that veers and backs over the hours.
    let windy = 1.0 + WINDY_BOOST * smoothstep(0.3, 0.95, n(WINDY, 40.0));
    let climate_wind = climate.wind_speed / REFERENCE_WIND * windy;
    w.wind_from = (PREVAILING_FROM
        + DIRECTION_SWING_SLOW * n(DIRECTION_SLOW, 30.0)
        + DIRECTION_SWING_FAST * n(DIRECTION_FAST, 7.0))
    .rem_euclid(360.0);
    w.wind_speed = values.wind_speed
        * climate_wind
        * diurnal::wind_factor(solar_hour, sunrise, w.cloud_cover)
        * (1.0 + 0.25 * n(SPEED, 4.0));
    w.gradient_wind = values.gradient_wind * climate_wind * (1.0 + 0.2 * n(GRADIENT, 9.0));
    w.gustiness = (values.gustiness + 0.25 * (windy - 1.0)).min(1.0);

    // Temperature: the month's mean, the regime's anomaly, the daily curve
    // (wider under a clear sky than under the month's usual sky).
    let range = climate.temperature_max - climate.temperature_min;
    let usual = (1.0 - 0.6 * climate.cloud_cover).max(0.1);
    let amplitude = diurnal::temperature_amplitude(range, w.cloud_cover) / usual;
    w.temperature = climate.temperature_mean
        + values.temperature
        + amplitude * diurnal::temperature_shape(solar_hour, sunrise)
        + 1.5 * n(TEMPERATURE, 30.0);

    // Humidity: the regime's, moved by the month's, highest at dawn.
    w.humidity = (values.humidity
        + (climate.humidity - 0.75)
        + diurnal::humidity_offset(solar_hour, sunrise, w.cloud_cover))
    .clamp(0.2, 1.0);

    // Radiation mist needs damp, still air; wind clears standing fog.
    w.mist *= smoothstep(0.65, 0.9, w.humidity) * (1.0 - smoothstep(2.5, 6.0, w.wind_speed));
    w.fog_density *= 1.0 - smoothstep(4.0, 8.0, w.wind_speed);

    // Showers come and go within their regime; snow when it is cold.
    let gate = smoothstep(-0.4, 0.5, n(SHOWERS, 1.5));
    w.precipitation *= 1.0 - w.cloud_type * (1.0 - gate);
    w.snow_fraction = 1.0 - smoothstep(-1.0, 2.0, w.temperature);
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::climate::climate_for;

    fn clock_at(year: i32, day_of_year: u32, hour: f64) -> WorldClock {
        let mut clock = WorldClock::from_settings(&Settings::default().time);
        clock.set_local_date(year, day_of_year, hour);
        clock
    }

    fn simulation(seed: u64) -> WeatherSimulation {
        WeatherSimulation {
            chain: RegimeChain::new(seed, place_of(&clock_at(2026, 288, 9.0))),
            regime_values: WeatherState::default(),
        }
    }

    fn weather_at(
        sim: &mut WeatherSimulation,
        clock: &WorldClock,
        control: &WeatherControl,
    ) -> WeatherState {
        let table = ClimateTable::builtin();
        let climate = climate_for(&table, clock);
        sim.weather(clock, &table, &climate, control).0
    }

    #[test]
    fn same_seed_and_date_same_weather() {
        let control = WeatherControl::new(5);
        let clock = clock_at(2026, 288, 9.0);
        let (mut a, mut b) = (simulation(5), simulation(5));
        // One simulation is walked there, the other asked directly.
        let mut walk = clock_at(2026, 280, 0.0);
        while walk.julian_day() < clock.julian_day() {
            walk.advance_game_seconds(600.0);
            weather_at(&mut a, &walk, &control);
        }
        assert_eq!(
            weather_at(&mut a, &clock, &control),
            weather_at(&mut b, &clock, &control)
        );
        let other = WeatherControl::new(6);
        let mut c = simulation(6);
        let differs = (0..48).any(|h| {
            let at = clock_at(2026, 288, f64::from(h));
            weather_at(&mut b, &at, &control) != weather_at(&mut c, &at, &other)
        });
        assert!(differs);
    }

    /// No pops: over a fortnight in game-minute steps, nothing jumps.
    #[test]
    fn continuous_in_time() {
        let control = WeatherControl::new(11);
        let mut sim = simulation(11);
        let mut clock = clock_at(2026, 280, 0.0);
        let mut previous = weather_at(&mut sim, &clock, &control);
        for _ in 0..14 * 24 * 60 {
            clock.advance_game_seconds(60.0);
            let now = weather_at(&mut sim, &clock, &control);
            let step = |a: f32, b: f32| (a - b).abs();
            assert!(step(now.cloud_cover, previous.cloud_cover) < 0.01);
            assert!(step(now.cloud_base, previous.cloud_base) < 50.0);
            assert!(step(now.wind_speed, previous.wind_speed) < 0.1);
            assert!(step(now.temperature, previous.temperature) < 0.1);
            assert!(
                step(now.humidity, previous.humidity) < 0.01,
                "{previous:?} {now:?}"
            );
            // Heavy rain wets the ground within minutes.
            assert!(
                step(now.wetness, previous.wetness) < 0.15,
                "{} {}",
                previous.wetness,
                now.wetness
            );
            // Showers may set in over minutes.
            assert!(step(now.precipitation, previous.precipitation) < 1.0);
            let turn = (now.wind_from - previous.wind_from + 540.0).rem_euclid(360.0) - 180.0;
            assert!(turn.abs() < 1.0);
            previous = now;
        }
    }

    #[test]
    fn warm_afternoons_cold_dawns_calm_evenings() {
        let control = WeatherControl::new(3);
        let mut sim = simulation(3);
        let (mut dawn_t, mut afternoon_t) = (0.0, 0.0);
        let (mut evening_wind, mut afternoon_wind) = (0.0, 0.0);
        for day in 270..300 {
            dawn_t += weather_at(&mut sim, &clock_at(2026, day, 7.0), &control).temperature;
            let afternoon = weather_at(&mut sim, &clock_at(2026, day, 15.0), &control);
            afternoon_t += afternoon.temperature;
            afternoon_wind += afternoon.wind_speed;
            evening_wind += weather_at(&mut sim, &clock_at(2026, day, 22.0), &control).wind_speed;
        }
        assert!(afternoon_t > dawn_t + 30.0 * 3.0, "{dawn_t} {afternoon_t}");
        assert!(
            afternoon_wind > 1.4 * evening_wind,
            "{evening_wind} {afternoon_wind}"
        );
        let mean = 0.5 * (dawn_t + afternoon_t) / 30.0;
        assert!((4.0..13.0).contains(&mean), "{mean}");
    }

    #[test]
    fn forced_regime_blends_in_and_out() {
        let mut sim = simulation(1);
        let clock = clock_at(2026, 288, 12.0);
        let mut control = WeatherControl::new(1);
        let mut last = weather_at(&mut sim, &clock, &control);
        let check =
            |sim: &mut WeatherSimulation, control: &mut WeatherControl, last: &mut WeatherState| {
                for _ in 0..1500 {
                    control.advance(1.0 / 60.0);
                    let w = weather_at(sim, &clock, control);
                    assert!((w.cloud_cover - last.cloud_cover).abs() < 0.01);
                    assert!(
                        (w.temperature - last.temperature).abs() < 0.05,
                        "{last:?} {w:?}"
                    );
                    assert!(
                        (w.wetness - last.wetness).abs() < 0.01,
                        "{} {} {:?}",
                        last.wetness,
                        w.wetness,
                        control.forced()
                    );
                    *last = w;
                }
            };
        control.force(
            sim.regime_values(),
            WeatherPreset::Thunderstorm,
            FORCE_BLEND_SECONDS,
        );
        check(&mut sim, &mut control, &mut last);
        assert!(last.storm_energy > 0.9, "{}", last.storm_energy);
        let from = *sim.regime_values();
        control.release(&from, FORCE_BLEND_SECONDS);
        check(&mut sim, &mut control, &mut last);
        assert!(control.forced().is_none());
    }
}
