/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Rain as it is seen: streaks in a volume around the camera, and the
//! splashes where it lands.
//!
//! The streaks are built in the vertex shader from the instance index
//! (`shaders/weather/rain.wesl`), so there is no particle state to simulate
//! or upload: a streak's place is a hash moved by [`RainTravel`], how far the
//! rain has fallen and drifted with the wind since the start. The travel is
//! integrated every frame from the fall speed and the wind, so a change of
//! intensity or wind never makes the rain jump.
//!
//! Splashes are built the same way (`shaders/weather/splash.wesl`): each
//! instance lives over and over at a new place on the terrain
//! ([`RainGround`]) or on what covers it.
//!
//! [`RainFrame`] is everything the shaders read, rebuilt each frame from the
//! [`Rain`] model, the wind field, the camera and the cover depth
//! ([`super::occlusion`]). The pass itself is in [`render`]. Why it is a
//! pass of its own, and not particles or a material, is in
//! docs/decisions/0015-rain.md.

mod render;

use bevy::{
    camera::CameraUpdateSystems,
    math::DVec3,
    prelude::*,
    render::{
        extract_component::ExtractComponent, extract_resource::ExtractResource,
        render_resource::ShaderType,
    },
    transform::TransformSystems,
};

use super::{Rain, intensity::STREAK_SECONDS, occlusion::CoverRegion};
use crate::{
    core::{Settings, WeatherQuality},
    render::MainCamera,
    sky::{FogState, GROUND_ALBEDO, NIGHT_FLOOR_LUX, SkyState},
    weather::storm::lightning::light::FlashLighting,
    world::{
        grass::generation::GrassField,
        terrain::Heightmap,
        water::Submerged,
        wind::{Wind, WindSystems, WindUniform},
    },
};

/// The box of streaks that pass close by: its size (metres) and how far
/// below the eye it starts.
const NEAR_BOX: Vec4 = Vec4::new(12.0, 12.0, 12.0, 3.0);
/// The box behind it, sparser: the rain seen at a distance.
const FAR_BOX: Vec4 = Vec4::new(48.0, 24.0, 48.0, 5.0);
/// The travel wraps at these distances (metres): a whole number of both
/// boxes at every fall-speed step, and of 16 boxes vertically, so the wrap
/// moves nothing (see the shader).
const TRAVEL_WRAP_XZ: f64 = 768.0;
const TRAVEL_WRAP_Y: f64 = 6_144.0;
/// Opacity of a streak wider than a pixel, before the settings' factor. A
/// drawn streak stands for the many real drops around it (a downpour has
/// thousands per cubic metre), so it is far denser than one drop's trace.
const STREAK_OPACITY: f32 = 0.3;
/// Camera speeds above this (m/s) are a teleport, not motion.
const MAX_CAMERA_SPEED: f32 = 60.0;

/// How far the rain has drifted with the wind (x, z) and fallen (y),
/// metres.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct RainTravel(pub DVec3);

/// What the rain shaders read (`shaders/weather/rain_frame.wesl`). Field
/// order matters.
#[derive(Resource, Clone, Copy, Debug, Default, ShaderType, ExtractResource)]
#[extract_app(bevy::render::RenderApp)]
pub struct RainFrame {
    pub wind: WindUniform,
    /// xyz: the camera's velocity, m/s. w: the angle one pixel spans.
    pub camera_motion: Vec4,
    /// xyz: the travel, wrapped. w: fall speed of the median drop, m/s.
    pub travel: Vec4,
    /// x: drop diameter, metres. y: the eye's integration time, seconds.
    /// z: streak opacity. w: fog extinction at the eye, 1/m.
    pub drop: Vec4,
    pub near_box: Vec4,
    pub far_box: Vec4,
    /// The cover depth: xy its corner's world XZ, z its edge in metres, w
    /// the world height of its camera.
    pub cover: Vec4,
    /// x: depth range of the cover camera, metres (0: no cover map).
    /// y: albedo of the ground. z: radiance of the night floor, cd/m².
    pub light: Vec4,
    /// xyz: direction to the sun.
    pub sun: Vec4,
    /// The terrain heights: xy the world XZ of the first sample, z the
    /// metres between samples, w the samples per side.
    pub ground: Vec4,
    /// Lightning: xyz the direction to the strongest ground flash, w what
    /// it gives at the eye, lux.
    pub flash: Vec4,
    /// Streaks drawn in each box.
    pub count: u32,
    /// Splashes drawn.
    pub splash_count: u32,
}

/// The terrain's heights for the splashes: the `R32Float` heightfield and
/// where its samples are.
#[derive(Resource, Clone, Debug, ExtractResource)]
#[extract_app(bevy::render::RenderApp)]
pub struct RainGround {
    pub heightfield: Handle<Image>,
    /// World XZ of the first sample.
    pub origin: Vec2,
    /// Metres between samples, and samples per side.
    pub spacing: f32,
    pub side: u32,
}

/// Marks the views the rain is drawn in.
#[derive(Component, Clone, Copy, Debug, Default, ExtractComponent)]
#[extract_app(bevy::render::RenderApp)]
pub struct RainView;

pub(super) fn build(app: &mut App) {
    app.init_resource::<RainTravel>()
        .init_resource::<RainFrame>()
        .add_observer(add_view)
        .add_systems(
            Update,
            (
                advance_travel.after(WindSystems),
                find_ground.run_if(not(resource_exists::<RainGround>)),
                leave_the_water.run_if(resource_changed::<Submerged>),
            ),
        )
        .add_systems(
            PostUpdate,
            update_frame
                .after(CameraUpdateSystems)
                .after(TransformSystems::Propagate)
                .after(super::occlusion::CoverSystems),
        );
    render::build(app);
}

fn add_view(add: On<Add<MainCamera>>, mut commands: Commands) {
    commands.entity(add.entity).insert(RainView);
}

/// No rain falls past a camera that is under water.
fn leave_the_water(
    submerged: Res<Submerged>,
    mut commands: Commands,
    cameras: Query<(Entity, Has<RainView>), With<MainCamera>>,
) {
    for (camera, drawn) in &cameras {
        match (submerged.under(), drawn) {
            (true, true) => {
                commands.entity(camera).remove::<RainView>();
            }
            (false, false) => {
                commands.entity(camera).insert(RainView);
            }
            _ => {}
        }
    }
}

/// Takes the terrain's heights from the grass, which keeps them on the GPU.
fn find_ground(
    mut commands: Commands,
    field: Option<Res<GrassField>>,
    heightmap: Option<Res<Heightmap>>,
) {
    let (Some(field), Some(heightmap)) = (field, heightmap) else {
        return;
    };
    commands.insert_resource(RainGround {
        heightfield: field.heightfield.clone(),
        origin: heightmap.origin(),
        spacing: field.heightfield_spacing,
        side: field.heightfield_side,
    });
}

/// Moves the rain on: down at the median drop's speed, sideways with the
/// mean wind.
fn advance_travel(
    time: Res<Time>,
    rain: Res<Rain>,
    wind: Res<Wind>,
    mut travel: ResMut<RainTravel>,
) {
    let dt = f64::from(time.delta_secs());
    let drift = wind.velocity().as_dvec2() * dt;
    let mut next = travel.0 + DVec3::new(drift.x, f64::from(rain.fall_speed) * dt, drift.y);
    next.x = next.x.rem_euclid(TRAVEL_WRAP_XZ);
    next.z = next.z.rem_euclid(TRAVEL_WRAP_XZ);
    next.y = next.y.rem_euclid(TRAVEL_WRAP_Y);
    travel.0 = next;
}

/// The share of a tier's streaks a rain draws.
fn streak_count(rain: &Rain, budget: u32) -> u32 {
    // Half the budget in each box.
    (rain.density_fraction() * (budget / 2) as f32).round() as u32
}

/// The share of a tier's splashes a rain draws: as many as drops land.
fn splash_count(rain: &Rain, budget: u32) -> u32 {
    (rain.density_fraction() * budget as f32).round() as u32
}

fn update_frame(
    time: Res<Time>,
    (rain, travel, wind): (Res<Rain>, Res<RainTravel>, Res<Wind>),
    (sky, fog, cover, lightning): (
        Res<SkyState>,
        Res<FogState>,
        Res<CoverRegion>,
        Res<FlashLighting>,
    ),
    (settings, quality, ground): (Res<Settings>, Res<WeatherQuality>, Option<Res<RainGround>>),
    camera: Query<(&GlobalTransform, &Camera, &Projection), With<MainCamera>>,
    mut last_position: Local<Option<Vec3>>,
    mut frame: ResMut<RainFrame>,
) {
    let Ok((transform, camera, projection)) = camera.single() else {
        return;
    };
    let position = transform.translation();
    let dt = time.delta_secs();
    let velocity = match *last_position {
        Some(last) if dt > 0.0 => (position - last) / dt,
        _ => Vec3::ZERO,
    };
    let velocity = if velocity.length() < MAX_CAMERA_SPEED {
        velocity
    } else {
        Vec3::ZERO
    };
    *last_position = Some(position);
    let pixel_angle = match (projection, camera.physical_viewport_size()) {
        (Projection::Perspective(perspective), Some(size)) if size.y > 0 => {
            perspective.fov / size.y as f32
        }
        _ => 1.0e-3,
    };
    let fog_extinction = if fog.enabled {
        fog.extinction_at(position.y)
    } else {
        0.0
    };
    *frame = RainFrame {
        wind: wind.gpu(),
        camera_motion: velocity.extend(pixel_angle),
        travel: travel.0.as_vec3().extend(rain.fall_speed),
        drop: Vec4::new(
            rain.drop_diameter * 1.0e-3,
            STREAK_SECONDS,
            STREAK_OPACITY * settings.weather.rain_opacity.max(0.0),
            fog_extinction,
        ),
        near_box: NEAR_BOX,
        far_box: FAR_BOX,
        cover: Vec4::new(cover.origin.x, cover.origin.y, cover.size, cover.top),
        light: Vec4::new(
            cover.range,
            GROUND_ALBEDO.x,
            NIGHT_FLOOR_LUX / std::f32::consts::PI,
            lightning.diffuse / std::f32::consts::PI,
        ),
        sun: sky.sun_direction.extend(0.0),
        ground: ground.as_ref().map_or(Vec4::ZERO, |ground| {
            ground
                .origin
                .extend(ground.spacing)
                .extend(ground.side as f32)
        }),
        flash: lightning.ground.map_or(Vec4::ZERO, |light| {
            (light.position - position)
                .normalize_or(Vec3::Y)
                .extend(light.lux)
        }),
        count: streak_count(&rain, quality.budget().rain_streaks),
        splash_count: ground.map_or(0, |_| splash_count(&rain, quality.budget().rain_splashes)),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{core::GraphicsQuality, weather::precipitation::RainModel};

    /// The travel's wraps are whole boxes at every fall-speed step (k/16,
    /// k = 14 to 18), and vertically a multiple of 16 boxes, which is what
    /// keeps them invisible.
    #[test]
    fn travel_wraps_on_whole_boxes() {
        for k in 14..=18 {
            let k = f64::from(k) / 16.0;
            for size in [NEAR_BOX, FAR_BOX] {
                let boxes = TRAVEL_WRAP_Y * k / f64::from(size.y);
                assert_eq!(boxes.fract(), 0.0);
                assert_eq!(boxes.rem_euclid(16.0), 0.0);
                assert_eq!((TRAVEL_WRAP_XZ / f64::from(size.x)).fract(), 0.0);
                assert_eq!((TRAVEL_WRAP_XZ / f64::from(size.z)).fract(), 0.0);
            }
        }
    }

    #[test]
    fn count_follows_intensity() {
        let budget = GraphicsQuality::High.budget().rain_streaks;
        let count = |rate: f32| streak_count(&Rain(RainModel::for_rate(rate)), budget);
        assert_eq!(count(0.0), 0);
        assert!(count(0.5) > 0 && count(0.5) < count(5.0));
        assert!(count(5.0) < count(30.0));
        assert_eq!(count(60.0), budget / 2);
        let budget = GraphicsQuality::High.budget().rain_splashes;
        let splashes = |rate: f32| splash_count(&Rain(RainModel::for_rate(rate)), budget);
        assert_eq!(splashes(0.0), 0);
        assert!(splashes(1.0) > 0 && splashes(1.0) < splashes(20.0));
        assert_eq!(splashes(60.0), budget);
    }
}
