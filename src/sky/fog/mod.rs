/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Ground mist and haze: exponential height fog lit by the sun, moon and
//! sky, with shadowed light shafts near the camera.
//!
//! [`FogState`] holds the medium. Each frame the time of day writes it
//! (`FogSystems::Drive`) and the weather state scales it ([`weather`])
//! before `FogSystems::Apply` hands it to the renderer. The pass itself is in
//! [`render`]; why it is a custom pass and not Bevy's distance or
//! volumetric fog is in docs/decisions/0002b-fog.md.

pub mod drive;
mod render;
mod weather;

use bevy::{pbr::AtmosphereSettings, prelude::*};

use super::{
    SkyState,
    atmosphere::GROUND_ALBEDO,
    celestial::SkySystems,
    exposure::{NIGHT_FLOOR_LUX, clear_diffuse_share, clear_sky_fraction, cloudy_global_fraction},
};
use crate::{
    core::{FogQuality, Settings, ShadowQuality, time::WorldClock},
    render::MainCamera,
    weather::{WeatherState, WeatherSystems},
};
pub(in crate::sky) use render::FogPass;
pub use render::HeightFog;

/// One exponential layer: extinction `extinction × exp(−(y − base) / scale_height)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FogLayer {
    /// Extinction coefficient at the base height, 1/m.
    pub extinction: f32,
    /// Altitude over which the density falls by e, metres.
    pub scale_height: f32,
}

/// The fog medium. Written by the time of day and the weather in
/// [`FogSystems::Drive`]; cloud light may adjust it before
/// [`FogSystems::Apply`].
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct FogState {
    pub enabled: bool,
    /// Radiation mist: dense, shallow, strongest around dawn.
    pub mist: FogLayer,
    /// Haze: thin, deep, present all day.
    pub haze: FogLayer,
    /// World height (metres) both layers are measured from.
    pub base_height: f32,
    /// Single-scattering albedo: fraction of extinction that is scattering
    /// (water droplets and wet aerosol scatter nearly everything).
    pub albedo: f32,
    /// Henyey–Greenstein asymmetry of the droplets' phase function.
    pub anisotropy: f32,
}

impl Default for FogState {
    fn default() -> Self {
        Self {
            enabled: true,
            mist: FogLayer::default(),
            haze: FogLayer::default(),
            base_height: 0.0,
            albedo: 0.95,
            anisotropy: 0.75,
        }
    }
}

impl FogState {
    /// Total extinction (1/m) at a world height.
    pub fn extinction_at(&self, height: f32) -> f32 {
        let above = height - self.base_height;
        [self.mist, self.haze]
            .iter()
            .map(|layer| layer.extinction * (-above / layer.scale_height.max(1e-3)).exp())
            .sum()
    }

    /// Meteorological visibility (metres) at a world height: the distance
    /// at which a dark object's contrast falls to 5%, if the medium were
    /// uniform at that height.
    pub fn visibility_at(&self, height: f32) -> f32 {
        drive::CONTRAST_LN / self.extinction_at(height).max(1e-7)
    }
}

/// Fog ordering: the time of day and the weather drive, then the state is
/// applied to the camera.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FogSystems {
    Drive,
    Apply,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<FogState>()
        .configure_sets(
            Update,
            (FogSystems::Drive, FogSystems::Apply)
                .chain()
                .after(SkySystems::State),
        )
        .add_systems(
            Update,
            (drive_from_time_of_day, weather::apply_weather)
                .chain()
                .in_set(FogSystems::Drive)
                .after(WeatherSystems::Simulate),
        )
        .add_systems(Update, apply_to_camera.in_set(FogSystems::Apply));
    render::build(app);
}

fn drive_from_time_of_day(
    sky: Res<super::SkyState>,
    clock: Res<WorldClock>,
    settings: Res<Settings>,
    mut fog: ResMut<FogState>,
) {
    let next = drive::fog_for(&sky, clock.latitude_deg, &settings.fog);
    let next = FogState {
        base_height: fog.base_height,
        albedo: fog.albedo,
        anisotropy: fog.anisotropy,
        ..next
    };
    fog.set_if_neq(next);
}

/// The main camera's fog, and its atmosphere for the aerial-view table.
type FogCamera = (
    Entity,
    Option<&'static HeightFog>,
    Option<&'static AtmosphereSettings>,
);

/// Hands the fog to the main camera's render settings (removing them when
/// fog is off, which skips the pass).
fn apply_to_camera(
    mut commands: Commands,
    fog: Res<FogState>,
    (sky, weather): (Res<SkyState>, Res<WeatherState>),
    (quality, shadows): (Res<FogQuality>, Res<ShadowQuality>),
    cameras: Query<FogCamera, With<MainCamera>>,
) {
    let budget = quality.budget();
    for (camera, current, atmosphere) in &cameras {
        if !fog.enabled {
            if current.is_some() {
                commands.entity(camera).remove::<HeightFog>();
            }
            continue;
        }
        let next = HeightFog {
            mist: Vec4::new(fog.mist.extinction, fog.mist.scale_height, 0.0, 0.0),
            haze: Vec4::new(fog.haze.extinction, fog.haze.scale_height, 0.0, 0.0),
            base_height: fog.base_height,
            albedo: fog.albedo,
            anisotropy: fog.anisotropy,
            ground_albedo: GROUND_ALBEDO.x,
            // Airglow and starlight: a uniform sky of radiance L gives π L.
            ambient_floor: NIGHT_FLOOR_LUX / std::f32::consts::PI,
            shadow_distance: shadows.budget().shadow_distance,
            near_steps: budget.fog_near_steps,
            far_steps: budget.fog_far_steps,
            ambient_steps: budget.fog_ambient_steps,
            direct_weight: direct_weight(&sky, weather.cloud_cover),
            aerial_max_distance: atmosphere.map_or(1.0, |a| a.aerial_view_lut_max_distance),
            aerial_slices: atmosphere.map_or(0.0, |a| a.aerial_view_lut_size.z as f32),
        };
        if current != Some(&next) {
            commands.entity(camera).insert(next);
        }
    }
}

/// Beam-to-diffuse ratios over which light shafts fade in: below the first
/// the shadow-casting light is too weak against the sky to show shafts.
const SHAFT_FADE: (f32, f32) = (0.1, 0.25);

/// How much of the fog's direct light to draw, 0 to 1, from the ratio of
/// the beam of the shadow-casting light (the sun above −1°, else the moon)
/// to the diffuse light on the ground. Both come from the clear-sky table
/// under Kasten & Czeplak's cover model: the beam passes the gaps, `1 − C`.
/// Under a closed deck, or with the moon low against the twilight, it is 0
/// and the half-resolution passes are skipped.
pub fn direct_weight(sky: &SkyState, cover: f32) -> f32 {
    let (illuminance, altitude) =
        if sky.sun_altitude > super::celestial::lights::SHADOW_HANDOVER_ALTITUDE {
            (sky.sun_illuminance, sky.sun_altitude)
        } else {
            (sky.moon_illuminance, sky.moon_altitude)
        };
    if altitude <= 0.0 || illuminance <= 0.0 {
        return 0.0;
    }
    let cover = cover.clamp(0.0, 1.0);
    let beam = illuminance
        * clear_sky_fraction(altitude)
        * (1.0 - clear_diffuse_share(altitude))
        * (1.0 - cover);
    let global = super::exposure::ground_illuminance(sky) * cloudy_global_fraction(cover);
    let diffuse = (global - beam).max(1e-6);
    let (low, high) = SHAFT_FADE;
    let t = ((beam / diffuse - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shafts_follow_the_beam() {
        let sky = |degrees: f32| SkyState {
            sun_altitude: degrees.to_radians(),
            sun_illuminance: 128_000.0,
            moon_altitude: -0.5,
            ..default()
        };
        // Broken cloud at a 30° sun: shafts. A closed deck: none.
        assert_eq!(direct_weight(&sky(30.0), 0.75), 1.0);
        assert_eq!(direct_weight(&sky(30.0), 0.98), 0.0);
        assert_eq!(direct_weight(&sky(30.0), 1.0), 0.0);
        // The sun down and no moon: nothing casts.
        assert_eq!(direct_weight(&sky(-10.0), 0.0), 0.0);
        // It never jumps as the cover changes.
        let mut previous = direct_weight(&sky(20.0), 0.0);
        for step in 1..=1000 {
            let next = direct_weight(&sky(20.0), step as f32 / 1000.0);
            assert!((next - previous).abs() < 0.02, "jump at cover {step}");
            previous = next;
        }
    }

    #[test]
    fn density_falls_with_height() {
        let fog = FogState {
            mist: FogLayer {
                extinction: 0.01,
                scale_height: 30.0,
            },
            haze: FogLayer {
                extinction: 0.001,
                scale_height: 250.0,
            },
            ..default()
        };
        assert!((fog.extinction_at(0.0) - 0.011).abs() < 1e-6);
        assert!(fog.extinction_at(30.0) < fog.extinction_at(0.0));
        assert!(fog.extinction_at(1000.0) < 2e-5);
    }
}
