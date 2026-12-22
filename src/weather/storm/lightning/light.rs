/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Flash lighting: what the flashes of this frame light.
//!
//! [`FlashLighting`] is worked out once a frame from [`Lightning`] and
//! read by everything a flash lights:
//!
//! - the flash that gives the most light at the player is a light where
//!   it is, with shadows: at the channel of a ground flash, up in the
//!   cloud for one that stays there (a spot light aimed at the player's
//!   surroundings: [`FlashLight`]);
//! - any others at the same moment add diffuse light (the global ambient
//!   light);
//! - every flash is a glow inside the clouds (`shaders/clouds/march.wesl`)
//!   and lights the rain (`shaders/weather/rain_light.wesl`).
//!
//! **Exposure.** The exposure is scripted from the sun, the moon and the
//! cloud cover (`sky::exposure`); it does not meter the image, so a flash
//! cannot move it. What a flash can do is exceed it by a great deal: a
//! strike a kilometre away gives 180 lx, a thousand times what a night's
//! exposure is set for. Shown as it is, every night flash would be a white
//! frame. A camera clips there; an eye sees a lit landscape, because its
//! response is compressive. [`compress`] does the same: light up to a
//! quarter of what the exposure is set for passes as it is, and above that
//! each further stop counts for less, up to [`Comfort::stops`] in all.
//! The glow in the clouds is held the same way: where it would be over
//! [`Comfort::cloud_limit`] at its middle, the whole glow is scaled down
//! to that, so it keeps its shape (bright at the flash, fading over
//! kilometres) instead of filling the sky.
//!
//! **Photosensitivity.** The graphics setting `lightning_flashes` lowers
//! that ceiling and the light itself, and spreads each flash's light over
//! a longer window ([`Comfort::window`]), which takes out the flicker of
//! the return strokes: a flash becomes one soft swell.

use bevy::{camera::Exposure, prelude::*};

use super::{Flash, FlashKind, Lightning};
use crate::{
    core::{FlashLevel, Settings},
    render::MainCamera,
    sky::{FogState, NIGHT_FLOOR_LUX, metered_illuminance},
    weather::WeatherSystems,
};

/// A ground flash lights from this far up its channel (the nearer, lower
/// part counts for most on the ground).
const CHANNEL_POINT: f32 = 0.4;
/// Share of an in-cloud flash's light that leaves the cloud downwards.
const CLOUD_PASS: f32 = 0.25;
/// The spot light covers this radius round the player, metres, and its
/// shadow map starts this far in front of the nearest of that.
const LIT_RADIUS: f32 = 320.0;
const SHADOW_MARGIN: f32 = 150.0;
/// The glow of a ground flash's channel in the cloud base has this
/// radius, metres; an in-cloud flash's is this share of its length.
const CHANNEL_GLOW: f32 = 250.0;
const CLOUD_GLOW: f32 = 0.2;
/// Most flashes the clouds glow with at once (`MAX_FLASHES` in
/// `shaders/clouds/types.wesl`).
pub const MAX_GLOWS: usize = 4;
/// The frame a held flash (a capture) is shown for, seconds.
const HELD_FRAME: f32 = 1.0 / 60.0;
/// Colour of lightning on what it lights: white with a little blue.
pub const FLASH_COLOR: Color = Color::linear_rgb(0.92, 0.96, 1.12);
/// Frames the spot light is kept on at startup, so its shadow pipeline is
/// built before the first flash.
const WARM_UP_FRAMES: u32 = 4;

/// How flashes are shown, from the photosensitivity setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comfort {
    /// Factor on every flash's light.
    pub scale: f32,
    /// Most stops a flash lifts the scene above a quarter of what the
    /// exposure is set for.
    pub stops: f32,
    /// A flash's light is averaged over at least this long, seconds.
    pub window: f32,
    /// Brightest a flash makes the clouds, in exposed units (1 is white).
    pub cloud_limit: f32,
}

impl Comfort {
    pub fn of(level: FlashLevel) -> Self {
        match level {
            FlashLevel::Full => Self {
                scale: 1.0,
                stops: 3.5,
                window: 0.0,
                cloud_limit: 3.0,
            },
            FlashLevel::Reduced => Self {
                scale: 0.5,
                stops: 2.2,
                window: 0.25,
                cloud_limit: 1.2,
            },
            FlashLevel::Minimal => Self {
                scale: 0.2,
                stops: 0.8,
                window: 0.6,
                cloud_limit: 0.5,
            },
        }
    }
}

/// The illuminance shown for a flash that gives `lux`, when the exposure
/// is set for `metered` lux: as it is up to a quarter of that, then each
/// stop counting for less, `stops` at most.
pub fn compress(lux: f32, metered: f32, stops: f32) -> f32 {
    let knee = 0.25 * metered.max(1e-9);
    if lux <= knee {
        return lux.max(0.0);
    }
    let over = (lux / knee).log2();
    knee * (stops * (1.0 - (-over / stops).exp())).exp2()
}

/// Diffusion coefficient of a flash's light in cloud, metres. Droplets
/// scatter without absorbing, so the light is not lost with distance as
/// in clear air: its fluence falls as 1 / (4 pi D r), with D = 1 / (3
/// sigma (1 - g)), 20 m in the densest cloud here; taken three times
/// that for the gaps and the light that leaves through the surface.
const CLOUD_DIFFUSION: f32 = 60.0;
/// Exposed value per cd/m² when the exposure is set for 1 lx: Bevy's
/// exposure is 1 / (1.2 × 2^EV100), and 2^EV100 is the metered lux over
/// 2.5 (`sky::exposure`).
const EXPOSED_PER_LUX: f32 = 2.5 / 1.2;

/// A glow in the clouds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glow {
    pub position: Vec3,
    /// Its size, metres.
    pub radius: f32,
    /// Luminance it gives the cloud at its middle, cd/m².
    pub cloud: f32,
    /// Luminance it gives the rain in clear air at its middle, cd/m².
    pub rain: f32,
}

/// The flash that lights the ground most, as a light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundLight {
    /// Where its light comes from.
    pub position: Vec3,
    /// Luminous intensity as shown, cd.
    pub candela: f32,
    /// What it gives at the player, lux.
    pub lux: f32,
}

/// What the flashes light this frame.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct FlashLighting {
    pub ground: Option<GroundLight>,
    /// Diffuse light on the ground at the player from the other flashes
    /// of the moment, lux, as shown.
    pub diffuse: f32,
    /// The glows in the clouds, strongest first.
    pub glows: Vec<Glow>,
    /// The flashes' light at the player relative to what the exposure is
    /// set for (0: none).
    pub strength: f32,
}

impl FlashLighting {
    /// The lighting of `flashes` for a frame of `seconds`, seen from `eye`
    /// through air of extinction `air` (1/m), with the exposure set for
    /// `metered` lux.
    pub fn of(
        flashes: &[Flash],
        seconds: f32,
        eye: Vec3,
        air: f32,
        metered: f32,
        comfort: Comfort,
    ) -> Self {
        let mut lighting = Self::default();
        let seconds = seconds.max(comfort.window);
        // The luminance the clouds are held to.
        let limit = comfort.cloud_limit * metered.max(1e-9) / EXPOSED_PER_LUX;
        for flash in flashes {
            let candela = flash.candela_at(flash.age, seconds) * comfort.scale;
            if candela <= 0.0 {
                continue;
            }
            let (position, pass, radius) = match flash.kind {
                FlashKind::Ground => (
                    flash.ground.lerp(flash.source, CHANNEL_POINT),
                    1.0,
                    CHANNEL_GLOW,
                ),
                FlashKind::InCloud => (flash.source, CLOUD_PASS, CLOUD_GLOW * flash.reach),
            };
            let four_pi = 4.0 * std::f32::consts::PI;
            lighting.glows.push(Glow {
                position: flash.source,
                radius,
                cloud: (candela / (four_pi * CLOUD_DIFFUSION * radius)).min(limit),
                rain: (pass * candela / (four_pi * radius * radius)).min(limit),
            });
            let distance = position.distance(eye).max(1.0);
            let through = (-air.max(0.0) * distance).exp();
            let lux = pass * through * candela / (distance * distance);
            if lux <= 0.0 {
                continue;
            }
            let shown = compress(lux, metered, comfort.stops);
            lighting.strength += shown / metered.max(1e-9);
            let light = GroundLight {
                position,
                // What gives `shown` at the player.
                candela: shown * distance * distance,
                lux: shown,
            };
            match lighting.ground {
                None => lighting.ground = Some(light),
                Some(other) if light.lux > other.lux => {
                    lighting.diffuse += other.lux;
                    lighting.ground = Some(light);
                }
                Some(_) => lighting.diffuse += shown,
            }
        }
        lighting.glows.sort_by(|a, b| b.cloud.total_cmp(&a.cloud));
        lighting.glows.truncate(MAX_GLOWS);
        lighting
    }
}

/// The light of the strongest ground flash.
#[derive(Component, Debug)]
pub struct FlashLight;

pub(super) fn build(app: &mut App) {
    app.init_resource::<FlashLighting>()
        .add_systems(Startup, spawn_light)
        .add_systems(
            Update,
            (update_lighting, (aim_light, lift_ambient))
                .chain()
                .after(super::schedule)
                .in_set(WeatherSystems::Storm),
        );
}

fn spawn_light(mut commands: Commands) {
    let _span = crate::core::profile::span("weather::storm::lightning::light::spawn_light");
    commands.spawn((
        Name::new("Lightning flash light"),
        FlashLight,
        SpotLight {
            color: FLASH_COLOR,
            // Lit faintly for the first frames: see `WARM_UP_FRAMES`.
            intensity: 1e-3,
            range: 1_000.0,
            radius: 0.0,
            shadow_maps_enabled: true,
            ..default()
        },
        crate::render::light_layers(),
        Transform::from_xyz(0.0, 600.0, 0.0).looking_at(Vec3::ZERO, Vec3::X),
        Visibility::Visible,
    ));
}

fn update_lighting(
    time: Res<Time>,
    lightning: Res<Lightning>,
    settings: Res<Settings>,
    fog: Option<Res<FogState>>,
    camera: Query<(&GlobalTransform, &Exposure), With<MainCamera>>,
    mut lighting: ResMut<FlashLighting>,
) {
    if lightning.flashes.is_empty() {
        if *lighting != FlashLighting::default() {
            *lighting = FlashLighting::default();
        }
        return;
    }
    let Ok((transform, exposure)) = camera.single() else {
        return;
    };
    let eye = transform.translation();
    let seconds = if lightning.held.is_some() {
        HELD_FRAME
    } else {
        time.delta_secs().max(1e-3)
    };
    *lighting = FlashLighting::of(
        &lightning.flashes,
        seconds,
        eye,
        fog.map_or(0.0, |fog| fog.extinction_at(eye.y)),
        metered_illuminance(exposure.ev100),
        Comfort::of(settings.graphics.lightning_flashes),
    );
}

/// Puts the spot light at the flash that lights the ground most, aimed
/// at the player's surroundings, and hides it when there is none.
fn aim_light(
    lighting: Res<FlashLighting>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut frames: Local<u32>,
    mut light: Single<(&mut SpotLight, &mut Transform, &mut Visibility), With<FlashLight>>,
) {
    let (spot, transform, visibility) = &mut *light;
    let Some(ground) = lighting.ground else {
        if *frames < WARM_UP_FRAMES {
            *frames += 1;
        } else if **visibility != Visibility::Hidden {
            **visibility = Visibility::Hidden;
        }
        return;
    };
    let Ok(camera) = camera.single() else {
        return;
    };
    let eye = camera.translation();
    let distance = ground.position.distance(eye).max(1.0);
    // Bevy's spot light: lumens over the whole sphere, with a window that
    // closes at `range`.
    spot.intensity = ground.candela * 4.0 * std::f32::consts::PI;
    spot.range = 2.0 * (distance + LIT_RADIUS);
    spot.outer_angle = (LIT_RADIUS / distance).atan().clamp(0.05, 1.2);
    spot.inner_angle = 0.9 * spot.outer_angle;
    spot.shadow_map_near_z = (distance - LIT_RADIUS - SHADOW_MARGIN).max(1.0);
    let up = if (eye - ground.position).normalize_or(Vec3::NEG_Y).y.abs() > 0.99 {
        Vec3::X
    } else {
        Vec3::Y
    };
    **transform = Transform::from_translation(ground.position).looking_at(eye, up);
    if **visibility != Visibility::Visible {
        **visibility = Visibility::Visible;
    }
}

/// The other flashes of the moment light the ground from the whole sky:
/// on top of the night floor (`sky`), a uniform sky of radiance L gives
/// π L.
fn lift_ambient(lighting: Res<FlashLighting>, mut ambient: ResMut<GlobalAmbientLight>) {
    let brightness = (NIGHT_FLOOR_LUX + lighting.diffuse) / std::f32::consts::PI;
    if (ambient.brightness - brightness).abs() > 1e-6 * brightness {
        ambient.brightness = brightness;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    /// What a night's exposure is set for, and an overcast day's, lux.
    const NIGHT: f32 = 0.1;
    const DAY: f32 = 8_000.0;

    fn strike(distance: f32) -> Flash {
        let mut flash = Flash::ground(
            Vec3::new(0.0, 900.0, -distance),
            Vec3::new(0.0, 0.0, -distance),
            3000.0,
            1.0,
            3,
        );
        flash.age = DT;
        flash
    }

    fn lit(flash: &Flash, metered: f32, level: FlashLevel) -> FlashLighting {
        FlashLighting::of(
            std::slice::from_ref(flash),
            DT,
            Vec3::ZERO,
            0.0,
            metered,
            Comfort::of(level),
        )
    }

    #[test]
    fn faint_light_passes_and_strong_light_is_held() {
        assert_eq!(compress(1.0, 100.0, 3.5), 1.0);
        assert_eq!(compress(25.0, 100.0, 3.5), 25.0);
        // No step at the knee, and never over the ceiling.
        assert!((compress(25.1, 100.0, 3.5) - 25.1).abs() < 0.01);
        let mut previous = 0.0;
        for i in 0..200 {
            let lux = 10.0_f32.powf(-1.0 + 0.05 * i as f32);
            let shown = compress(lux, 100.0, 3.5);
            assert!(shown >= previous && shown <= 25.0 * 3.5_f32.exp2() + 1e-3);
            previous = shown;
        }
        assert!(compress(1e9, 100.0, 3.5) > 0.95 * 25.0 * 3.5_f32.exp2());
    }

    #[test]
    fn by_day_a_strike_adds_its_light_and_at_night_it_makes_the_day() {
        let near = strike(1000.0);
        // By day a strike a kilometre off is a few percent of the light.
        let day = lit(&near, DAY, FlashLevel::Full);
        let ground = day.ground.expect("a ground flash");
        assert!((0.005..0.25).contains(&day.strength), "{}", day.strength);
        assert!(ground.lux > 30.0 && ground.lux < 2000.0, "{}", ground.lux);
        // At night the same strike lights the land to over what the
        // exposure is set for, but not to a white frame.
        let night = lit(&near, NIGHT, FlashLevel::Full);
        assert!((1.0..3.0).contains(&night.strength), "{}", night.strength);
        // And one far away still lights it.
        let far = lit(&strike(12_000.0), NIGHT, FlashLevel::Full);
        assert!(
            (0.3..night.strength).contains(&far.strength),
            "{}",
            far.strength
        );
        // The light comes from up the channel.
        assert!(ground.position.y > 200.0 && ground.position.z == -1000.0);
    }

    #[test]
    fn the_setting_softens_the_flash() {
        let flash = strike(1000.0);
        let full = lit(&flash, NIGHT, FlashLevel::Full).strength;
        let reduced = lit(&flash, NIGHT, FlashLevel::Reduced).strength;
        let minimal = lit(&flash, NIGHT, FlashLevel::Minimal).strength;
        assert!(reduced < 0.5 * full && minimal < 0.5 * reduced);
        // Reduced takes out the flicker: the light changes little from
        // frame to frame while the strokes come.
        let mut flash = (0..)
            .map(|seed| Flash::ground(Vec3::Y * 900.0, Vec3::ZERO, 3000.0, 1.0, seed))
            .find(|flash| flash.strokes.len() > 3)
            .expect("some flash has several strokes");
        let swing = |flash: &mut Flash, level: FlashLevel| {
            let mut values = Vec::new();
            flash.age = 0.0;
            while flash.age < flash.duration() {
                flash.age += DT;
                let lighting = FlashLighting::of(
                    std::slice::from_ref(flash),
                    DT,
                    Vec3::new(0.0, 0.0, 2000.0),
                    0.0,
                    DAY * 100.0,
                    Comfort::of(level),
                );
                values.push(lighting.strength);
            }
            let peak = values.iter().copied().fold(0.0_f32, f32::max);
            let jump = values
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0_f32, f32::max);
            jump / peak
        };
        let full = swing(&mut flash, FlashLevel::Full);
        let reduced = swing(&mut flash, FlashLevel::Reduced);
        assert!(reduced < 0.5 * full, "{reduced} against {full}");
    }

    #[test]
    fn a_cloud_flash_lights_without_a_light() {
        let mut flash = Flash::in_cloud(Vec3::new(0.0, 5000.0, 0.0), Vec3::ZERO, 5000.0, 1.0, 5);
        flash.age = DT;
        let lighting = lit(&flash, NIGHT, FlashLevel::Full);
        // Its light comes down from where it is in the cloud.
        let light = lighting.ground.expect("the only flash");
        assert_eq!(light.position, flash.source);
        assert!(light.lux > 0.0 && lighting.diffuse == 0.0);
        assert_eq!(lighting.glows.len(), 1);
        assert_eq!(lighting.glows[0].radius, 1000.0);
        // At night the glow is held to the limit; by day it is what it
        // is, far under it.
        let limit = 3.0 * NIGHT / EXPOSED_PER_LUX;
        assert!((lighting.glows[0].cloud - limit).abs() < 1e-6);
        let day = lit(&flash, DAY, FlashLevel::Full);
        assert!(day.glows[0].cloud < 0.1 * 3.0 * DAY / EXPOSED_PER_LUX);
        assert!(day.glows[0].cloud > lighting.glows[0].cloud);
    }
}
