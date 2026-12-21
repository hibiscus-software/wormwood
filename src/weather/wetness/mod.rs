/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How wet the surfaces are: the water the rain leaves and the air takes
//! back.
//!
//! [`SurfaceWetness`] keeps three stores, in millimetres of water:
//!
//! - the **film** on top of things (blades, soil crumbs, stones), which
//!   fills within minutes of rain and is what shines;
//! - the **soak** in the top of the ground, which the film drains into and
//!   which is what darkens it;
//! - the **puddles**: the depth of water in the deepest basins of the
//!   puddle map (`world::terrain::ground::PuddleMap`). They are fed by
//!   what the ground does not take, rain faster than it can soak in and
//!   all of it once the ground is full, gathered from the ground around
//!   each basin.
//!
//! Rain fills them; evaporation empties them, the film first and the soak
//! slowly after it, and the puddles also seep away into the ground. Evaporation follows the air ([`evaporation`]): a
//! Dalton-type mass transfer from the vapour pressure deficit and the wind,
//! plus the share of the sun's energy that goes into it. So a wet meadow
//! dries in an hour or two of sun and breeze, and stays wet all of a still,
//! damp, overcast day. In saturated air at night dew forms instead.
//!
//! The stores run in game time. At the start, after a jump of the clock
//! and while the debug panel forces the wetness, they are set from
//! `WeatherState::wetness`, the simulation's own memory of the last days'
//! rain; otherwise the soak leans slowly towards it, so the two never
//! drift apart.
//!
//! The result is handed to the surfaces as `world::terrain::ground::SurfaceWater`
//! (shares, 0 to 1), which the ground and the grass shade with.

use bevy::prelude::*;

use super::{
    WeatherState, WeatherSystems,
    precipitation::{Rain, intensity::TRACE_RATE},
    simulation::{Field, WeatherControl},
};
use crate::{
    core::time::WorldClock,
    sky::{SkyState, cloudy_global_fraction, ground_illuminance},
    world::terrain::ground::SurfaceWater,
};

/// Water the surfaces hold as a film, mm.
pub const FILM_MM: f32 = 0.25;
/// Water the top of the ground holds where it shows, mm.
pub const SOAK_MM: f32 = 2.0;
/// Hours the running part of a film takes to drain into dry ground, and
/// the share of the film that clings and only the air takes.
const DRAIN_HOURS: f32 = 0.5;
const CLINGING_SHARE: f32 = 0.5;
/// Evaporation from the ground once the film is gone, against that from
/// open water: the water has to come up through the soil.
const SOAK_DRYING: f32 = 0.35;
/// Depth of the deepest puddles when full, mm.
pub const PUDDLE_MM: f32 = 20.0;
/// Rain the ground takes in at most, mm/h (a loam under grass, already
/// damp); faster rain runs off the top.
const INFILTRATION: f32 = 4.0;
/// Area that drains into a basin, against the basin's own.
const CATCHMENT: f32 = 6.0;
/// Puddles seep into the ground under them at this rate, mm/h.
const SEEPAGE: f32 = 1.5;
/// Rain rate at which rings cover the water, mm/h.
const RINGS_FULL_RATE: f32 = 2.0;
/// Dew: forms above this humidity when the sun is off the ground, at this
/// rate (mm/h), up to this share of the film.
const DEW_HUMIDITY: f32 = 0.93;
const DEW_RATE: f32 = 0.03;
const DEW_SHARE: f32 = 0.45;
/// Hours over which the soak leans towards the simulation's wetness.
const FOLLOW_HOURS: f32 = 4.0;
/// A clock step longer than this (game seconds) is a jump, not a frame.
const JUMP_SECONDS: f64 = 600.0;
/// The longest step the stores take when a drying is worked out at once,
/// hours.
const DRYING_STEP_HOURS: f32 = 1.0 / 12.0;
/// Luminous efficacy of daylight, lm/W.
const DAYLIGHT_EFFICACY: f32 = 110.0;
/// Evaporation per W/m² of sunlight on the ground, mm/h: 1 W/m² evaporates
/// 1.47e-3 mm/h; about half of what a wet surface absorbs goes into it.
const SUN_EVAPORATION: f32 = 7.0e-4;

/// The water on and in the surfaces, millimetres.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceWetness {
    pub film: f32,
    pub soak: f32,
    pub puddles: f32,
    /// Rain rate falling on the surfaces now, mm/h.
    rain: f32,
    /// The clock when the stores were last stepped (Julian day).
    last_day: Option<f64>,
}

/// Saturation vapour pressure of water at a temperature (°C), kPa (Tetens).
fn saturation_pressure(temperature: f32) -> f32 {
    0.6108 * (17.27 * temperature / (temperature + 237.3)).exp()
}

/// Evaporation from a wet surface, mm/h, for the air of `weather` and
/// `sunlight` W/m² on the ground. The mass-transfer term is Dalton's law
/// with Penman's wind function: 0.26 (1 + 0.54 u) mm/day per hPa of
/// vapour pressure deficit, u the wind at 2 m.
pub fn evaporation(weather: &WeatherState, sunlight: f32) -> f32 {
    let deficit =
        saturation_pressure(weather.temperature) * (1.0 - weather.humidity.clamp(0.0, 1.0));
    let transfer = 0.26 * (1.0 + 0.54 * weather.wind_speed.max(0.0)) * (deficit * 10.0) / 24.0;
    transfer + SUN_EVAPORATION * sunlight.max(0.0)
}

/// Sunlight on the ground under the clouds, W/m².
fn sunlight(sky: &SkyState, weather: &WeatherState) -> f32 {
    if sky.sun_altitude <= 0.0 {
        return 0.0;
    }
    ground_illuminance(sky) * cloudy_global_fraction(weather.cloud_cover) / DAYLIGHT_EFFICACY
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl SurfaceWetness {
    /// The stores as they stand after the weather that led to `weather`:
    /// soaked to its wetness, with a film if it rains or has just rained.
    pub fn settled(weather: &WeatherState, rain: f32) -> Self {
        let wetness = weather.wetness.clamp(0.0, 1.0);
        let film = if rain > TRACE_RATE {
            1.0
        } else {
            smoothstep(0.6, 0.95, wetness)
        };
        Self {
            film: film * FILM_MM,
            soak: wetness * SOAK_MM,
            // Only ground soaked through has water standing on it.
            puddles: 0.8 * smoothstep(0.7, 1.0, wetness) * PUDDLE_MM,
            rain,
            last_day: None,
        }
    }

    /// The stores as they stand `hours` after rain that soaked everything
    /// has stopped, dried in the air of `weather` with `sunlight` W/m² on
    /// the ground the whole time.
    pub fn after_rain(weather: &WeatherState, sunlight: f32, hours: f32) -> Self {
        let soaked = WeatherState {
            wetness: 1.0,
            ..*weather
        };
        let mut stores = Self::settled(&soaked, 1.0);
        let steps = (hours.max(0.0) / DRYING_STEP_HOURS).ceil() as u32;
        for _ in 0..steps {
            stores.step(weather, 0.0, sunlight, hours / steps as f32);
        }
        stores.rain = 0.0;
        stores
    }

    /// Moves the stores on by `hours` of `rain` mm/h in the air of
    /// `weather`, with `sunlight` W/m² on the ground.
    pub fn step(&mut self, weather: &WeatherState, rain: f32, sunlight: f32, hours: f32) {
        // The air takes the film first, then draws on the ground.
        let evaporation = evaporation(weather, sunlight) * hours;
        let taken = evaporation.min(self.film);
        self.film -= taken;
        self.soak -= ((evaporation - taken) * SOAK_DRYING * self.soak / SOAK_MM).min(self.soak);

        // Rain lands on the film. What runs off it (all but the share that
        // clings) drains into the ground while the ground can take it, and
        // what the film cannot hold goes straight in.
        self.film += rain.max(0.0) * hours;
        let room = (1.0 - self.soak / SOAK_MM).clamp(0.0, 1.0);
        let running = (self.film - CLINGING_SHARE * FILM_MM).max(0.0);
        let drained = running * (hours / DRAIN_HOURS).min(1.0) * room;
        let over = (self.film - drained - FILM_MM).max(0.0);
        self.film = (self.film - drained).min(FILM_MM);
        self.soak += drained;
        let taken_in = over.min(INFILTRATION * hours).min(SOAK_MM - self.soak);
        self.soak = (self.soak + taken_in).min(SOAK_MM);

        // What the ground did not take runs to the basins, which seep and
        // evaporate.
        self.puddles += (over - taken_in) * CATCHMENT;
        self.puddles -= ((SEEPAGE * hours).min(self.puddles) + evaporation - taken).max(0.0);
        self.puddles = self.puddles.clamp(0.0, PUDDLE_MM);
        self.rain = rain.max(0.0);

        // Dew in saturated air with no sun on the ground.
        if weather.humidity > DEW_HUMIDITY && sunlight <= 1.0 {
            let dew = DEW_SHARE * FILM_MM;
            if self.film < dew {
                self.film = (self.film + DEW_RATE * hours).min(dew);
            }
        }

        // Lean towards the simulation's memory of the last days' rain.
        if rain <= TRACE_RATE {
            let target = weather.wetness.clamp(0.0, 1.0) * SOAK_MM;
            self.soak += (target - self.soak) * (1.0 - (-hours / FOLLOW_HOURS).exp());
        }
    }

    /// What the surfaces shade with.
    pub fn surface(&self) -> SurfaceWater {
        SurfaceWater {
            soak: (self.soak / SOAK_MM).clamp(0.0, 1.0),
            film: (self.film / FILM_MM).clamp(0.0, 1.0),
            puddles: (self.puddles / PUDDLE_MM).clamp(0.0, 1.0),
            rain: (self.rain / RINGS_FULL_RATE).clamp(0.0, 1.0).powf(0.7),
        }
    }
}

/// Starts the surfaces as they stand so many hours after soaking rain
/// has stopped, instead of settled to the weather (for captures of the
/// ground drying: `WORMWOOD_CAPTURE_DRYING`).
#[derive(Resource, Clone, Copy, Debug)]
pub struct DriedFor(pub f32);

pub(super) fn build(app: &mut App) {
    app.init_resource::<SurfaceWetness>()
        .add_systems(Update, update.after(WeatherSystems::Precipitation));
}

fn update(
    time: Res<Time>,
    clock: Res<WorldClock>,
    (weather, rain, control): (Res<WeatherState>, Res<Rain>, Res<WeatherControl>),
    sky: Res<SkyState>,
    dried: Option<Res<DriedFor>>,
    mut wetness: ResMut<SurfaceWetness>,
    mut surface: ResMut<SurfaceWater>,
) {
    // Game time passes at the clock's rate even while the clock is held
    // (a held clock holds the sun, not the rain).
    let seconds = f64::from(time.delta_secs()) * clock.time_scale;
    let day = clock.julian_day();
    let expected = if clock.paused { 0.0 } else { seconds };
    let jumped = wetness
        .last_day
        .is_none_or(|last| ((day - last) * 86_400.0 - expected).abs() > JUMP_SECONDS);
    let forced = control.overrides.get(Field::Wetness).is_some();
    if let (Some(dried), true, false) = (&dried, jumped, forced) {
        *wetness = SurfaceWetness::after_rain(&weather, sunlight(&sky, &weather), dried.0);
    } else if jumped || forced {
        *wetness = SurfaceWetness::settled(&weather, rain.rate);
    } else {
        let hours = (seconds / 3_600.0) as f32;
        wetness.step(&weather, rain.rate, sunlight(&sky, &weather), hours);
    }
    wetness.last_day = Some(day);
    let next = wetness.surface();
    if next.differs(&surface) {
        *surface = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::WeatherPreset;

    fn air(temperature: f32, humidity: f32, wind_speed: f32) -> WeatherState {
        WeatherState {
            temperature,
            humidity,
            wind_speed,
            wetness: 0.0,
            ..WeatherPreset::Overcast.state()
        }
    }

    /// Hours until a full film is gone.
    fn film_dries_in(weather: &WeatherState, sunlight: f32) -> f32 {
        FILM_MM / evaporation(weather, sunlight)
    }

    #[test]
    fn evaporation_follows_the_air() {
        // A mild breezy October afternoon: a film is gone in an hour or
        // two; with sun on it, well within the hour.
        let mild = air(10.0, 0.7, 3.0);
        let overcast = film_dries_in(&mild, 60.0);
        assert!((0.8..3.0).contains(&overcast), "{overcast}");
        let sunny = film_dries_in(&mild, 350.0);
        assert!(sunny < 0.75 && sunny < overcast, "{sunny}");
        // Cold, damp and still: most of a day.
        let dank = film_dries_in(&air(4.0, 0.95, 0.5), 20.0);
        assert!(dank > 6.0, "{dank}");
        // Warmer, drier and windier air each dry faster.
        let base = evaporation(&mild, 0.0);
        assert!(evaporation(&air(18.0, 0.7, 3.0), 0.0) > base);
        assert!(evaporation(&air(10.0, 0.5, 3.0), 0.0) > base);
        assert!(evaporation(&air(10.0, 0.7, 8.0), 0.0) > base);
        assert_eq!(evaporation(&air(10.0, 1.0, 3.0), 0.0), 0.0);
    }

    #[test]
    fn rain_wets_and_air_dries() {
        let mut weather = air(9.0, 0.75, 3.0);
        let mut wetness = SurfaceWetness::default();
        let mut last = wetness.surface();
        // Ten minutes of moderate rain: a full film, the ground well on
        // its way; within the hour it is soaked.
        for minute in 1..=60 {
            wetness.step(&weather, 5.0, 0.0, 1.0 / 60.0);
            let now = wetness.surface();
            assert!(now.film >= last.film && now.soak >= last.soak);
            assert!(now.soak - last.soak < 0.1, "jump at minute {minute}");
            if minute == 10 {
                assert_eq!(now.film, 1.0);
                assert!(now.soak > 0.25, "{now:?}");
            }
            last = now;
        }
        assert!(last.soak > 0.95, "{last:?}");

        // After the rain the film goes within hours, the ground darkness
        // stays for a day or more.
        let mut film_gone = None;
        let mut half_dry = None;
        for minute in 1..=(72 * 60) {
            // The simulation's memory of the rain agrees.
            weather.wetness = last.soak;
            wetness.step(&weather, 0.0, 40.0, 1.0 / 60.0);
            let now = wetness.surface();
            assert!(now.film <= last.film && now.soak <= last.soak);
            if film_gone.is_none() && now.film == 0.0 {
                film_gone = Some(minute as f32 / 60.0);
            }
            if half_dry.is_none() && now.soak < 0.5 {
                half_dry = Some(minute as f32 / 60.0);
            }
            last = now;
        }
        let film_gone = film_gone.expect("the film dries");
        assert!((0.5..5.0).contains(&film_gone), "{film_gone}");
        let half_dry = half_dry.expect("the ground dries");
        assert!(half_dry > 2.0 * film_gone && half_dry < 48.0, "{half_dry}");
    }

    #[test]
    fn dew_in_saturated_air() {
        let mut wetness = SurfaceWetness::default();
        let night = air(3.0, 0.98, 0.5);
        for _ in 0..(6 * 60) {
            wetness.step(&night, 0.0, 0.0, 1.0 / 60.0);
        }
        let dew = wetness.surface().film;
        assert!(dew > 0.3 && dew < 0.5, "{dew}");
    }

    #[test]
    fn settles_to_the_weather() {
        let rain = WeatherState {
            wetness: 0.86,
            ..WeatherPreset::Rain.state()
        };
        let wet = SurfaceWetness::settled(&rain, 2.0).surface();
        assert_eq!(wet.film, 1.0);
        assert!((wet.soak - rain.wetness).abs() < 1e-6);
        assert!(wet.puddles > 0.1 && wet.puddles < 0.5, "{wet:?}");
        assert!(wet.rain > 0.9);
        let dry = SurfaceWetness::settled(&air(15.0, 0.5, 2.0), 0.0).surface();
        assert_eq!(
            (dry.film, dry.soak, dry.puddles, dry.rain),
            (0.0, 0.0, 0.0, 0.0)
        );
    }

    #[test]
    fn a_soaked_field_dries_in_order() {
        // A mild breezy afternoon under cloud.
        let weather = air(10.0, 0.7, 3.0);
        let at = |hours: f32| SurfaceWetness::after_rain(&weather, 60.0, hours).surface();
        let wet = at(0.0);
        assert_eq!((wet.film, wet.soak, wet.rain), (1.0, 1.0, 0.0));
        assert!(wet.puddles > 0.7);
        // The film goes first, within a few hours; the puddles outlast
        // it; the ground is the last to lose its darkness.
        let afternoon = at(3.0);
        assert_eq!(afternoon.film, 0.0);
        assert!(afternoon.puddles > 0.3 && afternoon.puddles < wet.puddles);
        assert!(afternoon.soak > 0.4);
        let next_day = at(24.0);
        assert_eq!(next_day.puddles, 0.0);
        assert!(next_day.soak < 0.1);
        // Nothing gets wetter on the way.
        let mut previous = wet;
        for hour in 1..=24 {
            let now = at(hour as f32);
            assert!(now.film <= previous.film && now.soak <= previous.soak);
            assert!(now.puddles <= previous.puddles);
            previous = now;
        }
    }

    #[test]
    fn puddles_form_and_recede() {
        let mut weather = air(9.0, 0.8, 3.0);
        // An hour of drizzle wets the ground and leaves no puddles.
        let mut wetness = SurfaceWetness::default();
        for _ in 0..60 {
            wetness.step(&weather, 0.3, 0.0, 1.0 / 60.0);
        }
        assert_eq!(wetness.surface().puddles, 0.0);

        // Heavy rain on dry ground: water stands within minutes (it falls
        // faster than the ground takes it) and the basins are full within
        // the half hour.
        let mut wetness = SurfaceWetness::default();
        let mut last = 0.0;
        let mut first = None;
        for minute in 1..=30 {
            wetness.step(&weather, 20.0, 0.0, 1.0 / 60.0);
            let now = wetness.surface().puddles;
            assert!(now >= last && now - last < 0.12, "jump at minute {minute}");
            if first.is_none() && now > 0.05 {
                first = Some(minute);
            }
            last = now;
        }
        assert!(first.is_some_and(|minute| minute <= 6), "{first:?}");
        assert_eq!(last, 1.0);

        // They go over the following hours, long after the film.
        let mut gone = None;
        for minute in 1..=(36 * 60) {
            weather.wetness = wetness.surface().soak;
            wetness.step(&weather, 0.0, 30.0, 1.0 / 60.0);
            let now = wetness.surface().puddles;
            assert!(now <= last);
            last = now;
            if gone.is_none() && now == 0.0 {
                gone = Some(minute as f32 / 60.0);
            }
        }
        let gone = gone.expect("the puddles go");
        assert!((6.0..20.0).contains(&gone), "{gone}");
    }
}
