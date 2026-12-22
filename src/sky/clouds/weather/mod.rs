/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The clouds' weather map and their drift with the wind aloft. The state
//! of the sky itself is `crate::weather::WeatherState`.

pub mod map;

use bevy::prelude::*;

use crate::{
    render::MainCamera,
    weather::{
        WeatherState, WeatherSystems,
        precipitation::{ShowerOverhead, showers},
        wind::{wind_aloft, wind_high},
    },
    world::wind::WindSystems,
};

/// World metres per repeat of the shape and detail noise volumes.
pub const SHAPE_TILE_METRES: f32 = 3_200.0;
pub const DETAIL_TILE_METRES: f32 = 400.0;
/// The shape noise drifts this much faster than the weather map, and the
/// detail noise faster still, so clouds change shape as they move.
const SHAPE_SPEEDUP: f32 = 1.12;
const DETAIL_SPEEDUP: f32 = 1.3;
/// The detail noise rises through the layer, m/s (convective boil).
const DETAIL_RISE: f32 = 0.6;
/// The high layer's travel wraps here: a whole number of every period its
/// pattern is read at along the wind (`shaders/clouds/high.wesl`).
pub const HIGH_WRAP_METRES: f32 = 600_000.0;

/// How far the cloud mass and its noise have drifted, metres, now and last
/// frame. Each offset wraps by its own texture's tile, so nothing jumps.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct CloudDrift {
    /// The cloud mass (weather map), XZ.
    pub weather: Vec2,
    pub previous_weather: Vec2,
    /// Shape noise, XZ.
    pub shape: Vec2,
    /// Detail noise, XYZ (it also rises).
    pub detail: Vec3,
    /// Wind velocity at the layer, m/s, XZ.
    pub velocity: Vec2,
    /// The high cloud layer: the direction it moves in (unit, XZ) and how
    /// far it has moved along it, metres (wrapped by [`HIGH_WRAP_METRES`]).
    pub high_axis: Vec2,
    pub high_travel: f32,
}

/// The weather map texture.
#[derive(Resource, Clone, Debug)]
pub struct WeatherMap(pub Handle<Image>);

/// The weather map's texels, kept to find the showers' cores over the
/// player (`weather::precipitation::showers`).
#[derive(Resource, Clone, Debug)]
struct MapFields {
    side: usize,
    /// RGBA8, row by row.
    texels: Vec<u8>,
}

impl MapFields {
    /// The map at `uv` (in tiles, wrapping), filtered as the shaders
    /// filter it: coverage, type, cells and thickness, 0 to 1.
    fn sample(&self, uv: Vec2) -> Vec4 {
        let side = self.side as f32;
        let at = (uv - uv.floor()) * side - 0.5;
        let (base, f) = (at.floor(), at - at.floor());
        let texel = |dx: i32, dy: i32| {
            let x = (base.x as i32 + dx).rem_euclid(self.side as i32) as usize;
            let y = (base.y as i32 + dy).rem_euclid(self.side as i32) as usize;
            let i = (y * self.side + x) * 4;
            Vec4::new(
                f32::from(self.texels[i]),
                f32::from(self.texels[i + 1]),
                f32::from(self.texels[i + 2]),
                f32::from(self.texels[i + 3]),
            ) / 255.0
        };
        let top = texel(0, 0).lerp(texel(1, 0), f.x);
        let bottom = texel(0, 1).lerp(texel(1, 1), f.x);
        top.lerp(bottom, f.y)
    }
}

/// Cloud drift: after the weather and the wind.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CloudDriftSystems;

pub(in crate::sky::clouds) fn build(app: &mut App) {
    app.init_resource::<CloudDrift>()
        .add_systems(Startup, make_map)
        .configure_sets(
            Update,
            CloudDriftSystems
                .after(WindSystems)
                .after(WeatherSystems::Wind),
        )
        .add_systems(
            Update,
            (drift, find_shower).chain().in_set(CloudDriftSystems),
        );
}

fn make_map(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let _span = crate::core::profile::span("sky::clouds::weather::make_map");
    let started = std::time::Instant::now();
    let image = map::weather_map(map::MAP_SIZE, 0x5c1d);
    let side = map::MAP_SIZE as usize;
    if let Some(data) = &image.data {
        commands.insert_resource(MapFields {
            side,
            texels: data[..side * side * 4].to_vec(),
        });
    }
    commands.insert_resource(WeatherMap(images.add(image)));
    info!(
        "weather map {0}x{0} made in {1:.0} ms",
        map::MAP_SIZE,
        started.elapsed().as_secs_f64() * 1000.0
    );
}

fn wrap(value: Vec2, tile: f32) -> Vec2 {
    value - (value / tile).floor() * tile
}

fn drift(time: Res<Time>, weather: Res<WeatherState>, mut drift: ResMut<CloudDrift>) {
    let dt = time.delta_secs();
    let velocity = wind_aloft(&weather, weather.cloud_mid_height());
    drift.velocity = velocity;
    let next = drift.weather + velocity * dt;
    let wrapped = wrap(next, map::MAP_TILE_METRES);
    // The previous offset wraps by the same whole tiles, so the frame's
    // motion survives the wrap.
    drift.previous_weather = drift.weather + (wrapped - next);
    drift.weather = wrapped;
    drift.shape = wrap(
        drift.shape + velocity * SHAPE_SPEEDUP * dt,
        SHAPE_TILE_METRES,
    );
    let detail = drift.detail.xz() + velocity * DETAIL_SPEEDUP * dt;
    let rise = (drift.detail.y + DETAIL_RISE * dt).rem_euclid(DETAIL_TILE_METRES);
    let detail = wrap(detail, DETAIL_TILE_METRES);
    drift.detail = Vec3::new(detail.x, rise, detail.y);
    let high = wind_high(&weather);
    drift.high_axis = high.try_normalize().unwrap_or(Vec2::X);
    drift.high_travel = (drift.high_travel + high.length() * dt).rem_euclid(HIGH_WRAP_METRES);
}

/// How much of a shower's core stands over the player: the weather map
/// where the rain landing at the player left its cloud (the same place
/// the shafts in `shaders/clouds/medium.wesl` are read from, on the
/// ground).
fn find_shower(
    weather: Res<WeatherState>,
    drift: Res<CloudDrift>,
    fields: Option<Res<MapFields>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut overhead: ResMut<ShowerOverhead>,
) {
    let (Some(fields), Ok(camera)) = (fields, camera.single()) else {
        return;
    };
    let source = camera.translation().xz() + showers::trail(&weather);
    let w = fields.sample((source - drift.weather) / map::MAP_TILE_METRES);
    let share = showers::core_share(w.x, w.z, w.w, weather.cloud_cover);
    overhead.set_if_neq(ShowerOverhead(share));
}
