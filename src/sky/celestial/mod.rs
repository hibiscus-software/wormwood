/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Celestial mechanics shared by the sun, moon and stars: coordinate frames,
//! the per-frame [`SkyState`] (a pure function of the world clock), and the
//! background material that draws the sky objects.

pub mod background;
pub mod frames;
pub mod lights;
pub mod textures;

use bevy::{light::light_consts::lux, math::DVec3, prelude::*};

use crate::core::time::{TimeSystems, WorldClock};

use super::{
    moon::{lunar, photometry},
    sun::solar,
};

/// The sun's angular radius at 1 AU, radians (959.63 arcseconds).
const SUN_ANGULAR_RADIUS_1AU: f64 = 959.63 / 3600.0 * std::f64::consts::PI / 180.0;

/// Everything about the sky that follows from the clock.
#[derive(Resource, Clone, Debug, Default)]
pub struct SkyState {
    /// Rotation from equatorial (RA/Dec) to world coordinates.
    pub world_from_equatorial: Mat3,
    /// Unit vector towards the sun.
    pub sun_direction: Vec3,
    /// Sun altitude above the horizon, radians.
    pub sun_altitude: f32,
    /// Angular radius of the sun disc, radians.
    pub sun_angular_radius: f32,
    /// Solar illuminance above the atmosphere, lux (varies with distance).
    pub sun_illuminance: f32,
    /// Unit vector towards the Moon, as seen from the observer.
    pub moon_direction: Vec3,
    pub moon_altitude: f32,
    /// Angular radius of the lunar disc, radians.
    pub moon_angular_radius: f32,
    /// Lunar north on the sky, perpendicular to `moon_direction`.
    pub moon_north: Vec3,
    /// Fraction of the disc that is lit.
    pub moon_illuminated_fraction: f32,
    /// Lunar illuminance above the atmosphere, lux.
    pub moon_illuminance: f32,
    /// Shader calibration for the lunar disc.
    pub moon_disc: photometry::DiscRadiance,
}

impl SkyState {
    pub fn at(clock: &WorldClock) -> Self {
        let jd = clock.julian_day();
        let world_from_equatorial = frames::world_from_equatorial(
            jd,
            clock.latitude_deg.to_radians(),
            clock.longitude_deg.to_radians(),
        );
        let sun = solar::solar_position(jd);
        let sun_direction = (world_from_equatorial
            * frames::equatorial_direction(sun.right_ascension, sun.declination))
        .normalize();
        let sun_illuminance = lux::RAW_SUNLIGHT as f64 / (sun.distance_au * sun.distance_au);

        // Topocentric Moon: the observer stands one Earth radius from the
        // centre, along world +Y, which shifts the Moon by up to 1°.
        let moon = lunar::lunar_position(jd);
        let moon_offset = world_from_equatorial * moon.equatorial - DVec3::Y;
        let moon_direction = moon_offset.normalize();
        let moon_distance_km = moon_offset.length() * lunar::EARTH_RADIUS_KM;
        let moon_angular_radius = (lunar::MOON_RADIUS_KM / moon_distance_km).asin();
        let pole = world_from_equatorial * lunar::ecliptic_pole(moon.obliquity);
        let moon_north = (pole - moon_direction * pole.dot(moon_direction)).normalize();
        let phase_angle = sun_direction.angle_between(-moon_direction);
        let moon_illuminance = photometry::illuminance(phase_angle.to_degrees(), moon_distance_km);

        Self {
            world_from_equatorial: world_from_equatorial.as_mat3(),
            sun_direction: sun_direction.as_vec3(),
            sun_altitude: frames::altitude(sun_direction) as f32,
            sun_angular_radius: (SUN_ANGULAR_RADIUS_1AU / sun.distance_au) as f32,
            sun_illuminance: sun_illuminance as f32,
            moon_direction: moon_direction.as_vec3(),
            moon_altitude: frames::altitude(moon_direction) as f32,
            moon_angular_radius: moon_angular_radius as f32,
            moon_north: moon_north.as_vec3(),
            moon_illuminated_fraction: ((1.0 + phase_angle.cos()) * 0.5) as f32,
            moon_illuminance: moon_illuminance as f32,
            moon_disc: photometry::disc_radiance(
                phase_angle,
                moon_illuminance,
                moon_angular_radius,
                sun_illuminance,
            ),
        }
    }
}

/// Ordering within the sky: state first, then everything that reads it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkySystems {
    State,
    Apply,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<SkyState>()
        .configure_sets(
            Update,
            (SkySystems::State, SkySystems::Apply)
                .chain()
                .after(TimeSystems::Advance),
        )
        .add_systems(Update, update_sky_state.in_set(SkySystems::State))
        .add_systems(Update, background::update_params.in_set(SkySystems::Apply));
    background::build(app);
    lights::build(app);
}

fn update_sky_state(clock: Res<WorldClock>, mut state: ResMut<SkyState>) {
    *state = SkyState::at(&clock);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Settings;

    /// Day length from sun altitude crossings (centre of the disc at the
    /// horizon, no refraction).
    fn day_length_hours(latitude: f64, year: i32, day_of_year: u32) -> f64 {
        let mut time = Settings::default().time;
        time.latitude_deg = latitude;
        time.start_year = year;
        time.start_day_of_year = day_of_year;
        time.start_hour = 0.0;
        let mut clock = WorldClock::from_settings(&time);
        let step = 60.0;
        let mut above = 0.0;
        for _ in 0..(86_400.0 / step) as usize {
            if SkyState::at(&clock).sun_altitude > 0.0 {
                above += step;
            }
            clock.advance_game_seconds(step);
        }
        above / 3600.0
    }

    /// Closed-form geometric day length: cos H = -tan(latitude) tan(declination).
    fn expected_day_length(latitude_deg: f64, declination_deg: f64) -> f64 {
        let cos_h = -latitude_deg.to_radians().tan() * declination_deg.to_radians().tan();
        2.0 * cos_h.clamp(-1.0, 1.0).acos().to_degrees() / 15.0
    }

    #[test]
    fn day_length_follows_latitude_and_season() {
        // Kyiv: 16.2 h at the June solstice, 7.8 h at the December solstice
        // (geometric; almanacs add about 15 minutes for refraction and the
        // solar disc, giving the familiar 16 h 30 m and 8 h 02 m).
        let june = day_length_hours(50.45, 2026, 172);
        let december = day_length_hours(50.45, 2026, 355);
        assert!(
            (june - expected_day_length(50.45, 23.44)).abs() < 0.05,
            "June {june} h"
        );
        assert!(
            (december - expected_day_length(50.45, -23.44)).abs() < 0.05,
            "December {december} h"
        );
        assert!(june > 16.0 && december < 8.0);
        // Equator: 12 h all year. Equinox: about 12 h at any latitude.
        assert!((day_length_hours(0.0, 2026, 172) - 12.0).abs() < 0.05);
        assert!((day_length_hours(60.0, 2026, 79) - 12.0).abs() < 0.15);
        // Midnight sun above the Arctic circle in June, polar night in December.
        assert!(day_length_hours(70.0, 2026, 172) > 23.9);
        assert!(day_length_hours(70.0, 2026, 355) < 0.1);
    }

    #[test]
    fn noon_altitude_matches_geometry() {
        // Solar noon altitude = 90° - latitude + declination, at Kyiv on
        // the June solstice.
        let mut time = Settings::default().time;
        time.latitude_deg = 50.45;
        time.start_day_of_year = 172;
        let clock = WorldClock::from_settings(&time);
        let mut best: f32 = -1.0;
        let mut probe = clock.clone();
        for _ in 0..(24 * 60) {
            best = best.max(SkyState::at(&probe).sun_altitude);
            probe.advance_game_seconds(60.0);
        }
        let expected = 90.0 - 50.45 + 23.44;
        assert!(
            (best.to_degrees() - expected).abs() < 0.1,
            "{}",
            best.to_degrees()
        );
    }
}
