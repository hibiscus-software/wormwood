/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Sky: atmosphere, sun, moon, stars, clouds, fog and exposure, all driven by the
//! world clock.

mod ambient;
mod atmosphere;
mod celestial;
mod clouds;
mod exposure;
mod fog;
mod moon;
mod stars;
mod sun;

pub use ambient::SkyConstants;
pub use atmosphere::GROUND_ALBEDO;
pub use atmosphere::calibration::correction as sky_calibration;
pub use celestial::{SkyState, SkySystems};
pub use clouds::CloudDebugView;
pub use exposure::{
    ExposureBias, LampLight, NIGHT_FLOOR_LUX, clear_sky_fraction, cloudy_global_fraction,
    ground_illuminance, mesopic, metered_illuminance,
};
pub use fog::{FogState, FogSystems};

use bevy::prelude::*;

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        // Space behind the atmosphere is black; ambient light comes from the
        // atmosphere's environment map. The only global ambient is the night
        // floor the atmosphere does not model (airglow and starlight): a
        // uniform sky of radiance L gives a horizontal illuminance of pi L.
        app.insert_resource(ClearColor(Color::BLACK))
            .insert_resource(GlobalAmbientLight {
                brightness: exposure::NIGHT_FLOOR_LUX / std::f32::consts::PI,
                ..GlobalAmbientLight::NONE
            });
        atmosphere::build(app);
        celestial::build(app);
        sun::build(app);
        moon::build(app);
        stars::build(app);
        exposure::build(app);
        ambient::build(app);
        fog::build(app);
        clouds::build(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Settings, time::WorldClock};

    /// No pops at any time scale: over whole days at several dates and
    /// latitudes, nothing the clock drives may jump within one game minute
    /// (one real second at 60x, so a jump would span ~60 frames or less).
    #[test]
    fn transitions_are_smooth_over_a_day() {
        // (latitude, year, day of year): Kyiv at both solstices and a full
        // moon, and a subarctic summer with its endless twilight.
        let cases = [
            (50.45, 2026, 172),
            (50.45, 2026, 355),
            (50.45, 2026, 3),
            (65.0, 2026, 172),
        ];
        let mut worst = [0f32; 4];
        for (latitude, year, day) in cases {
            let mut settings = Settings::default();
            settings.time.latitude_deg = latitude;
            let mut clock = WorldClock::from_settings(&settings.time);
            clock.set_local_date(year, day, 0.0);
            // EV100, sun light (stops), moonlight on the ground relative to
            // the metered scene illuminance (what decides whether a change is
            // visible), and the mesopic blend.
            let sample = |clock: &WorldClock| {
                let state = SkyState::at(clock);
                let ground = exposure::ground_illuminance(&state);
                [
                    exposure::ev100(ground),
                    sun::illuminance(&state).max(1e-4).log2(),
                    moon::illuminance(&state, 1.0)
                        * exposure::clear_sky_fraction(state.moon_altitude)
                        / ground,
                    exposure::mesopic(ground),
                ]
            };
            let mut previous = sample(&clock);
            for _ in 0..24 * 60 {
                clock.advance_game_seconds(60.0);
                let next = sample(&clock);
                for (worst, (next, previous)) in worst.iter_mut().zip(next.iter().zip(previous)) {
                    *worst = worst.max((next - previous).abs());
                }
                previous = next;
            }
        }
        let [ev, sun, moon, mesopic] = worst;
        assert!(ev < 0.25, "exposure jumps {ev} EV in a game minute");
        assert!(sun < 0.25, "sunlight jumps {sun} stops in a game minute");
        assert!(
            moon < 0.1,
            "moonlight jumps {moon} of the scene in a game minute"
        );
        assert!(
            mesopic < 0.05,
            "mesopic blend jumps {mesopic} in a game minute"
        );
    }
}
