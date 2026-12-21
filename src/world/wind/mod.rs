/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The wind: the single source of truth for everything that moves with it
//! (grass now, clouds in stage 04).
//!
//! [`Wind`] holds the mean wind (direction, speed, gustiness) and the gust
//! offset: how far the gust pattern has travelled, integrated every frame
//! from the wind velocity, so changing the speed never makes the pattern
//! jump. Gusts are a tileable noise texture ([`WindGusts`]) scrolled by that
//! offset; shaders sample it through `shaders/wind/field.wesl` with the
//! values from [`Wind::gpu`].

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, ShaderType, TextureDimension, TextureFormat},
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use crate::core::{Settings, WindSettings};

/// World metres covered by one repeat of the gust texture.
pub const GUST_TILE_METRES: f32 = 120.0;
/// Gust texture edge, texels (about 0.5 m each).
const GUST_TEXTURE_SIZE: u32 = 256;
/// Gust fronts travel with the mean wind.
const GUST_TRAVEL: f32 = 1.0;

/// The wind now. Systems that change the weather write the mean values; the
/// offset and time are advanced here.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Wind {
    /// Unit XZ vector the wind blows towards (x east, y south).
    pub direction: Vec2,
    /// Mean speed at 2 m above the ground, m/s.
    pub speed: f32,
    /// 0 is steady; 1 doubles the speed in the strongest gusts.
    pub gustiness: f32,
    /// How far the gust pattern has moved, metres (wrapped to one tile).
    pub gust_offset: Vec2,
    pub previous_gust_offset: Vec2,
    /// Wind time in seconds (stops while paused), for flutter phases.
    pub time: f32,
    pub previous_time: f32,
}

impl Wind {
    pub fn from_settings(settings: &WindSettings) -> Self {
        Self {
            direction: direction_from(settings.from_degrees),
            speed: settings.speed.max(0.0),
            gustiness: settings.gustiness.clamp(0.0, 1.0),
            gust_offset: Vec2::ZERO,
            previous_gust_offset: Vec2::ZERO,
            time: 0.0,
            previous_time: 0.0,
        }
    }

    /// Mean wind velocity, m/s, in world XZ.
    pub fn velocity(&self) -> Vec2 {
        self.direction * self.speed
    }

    /// Moves the gust pattern on by `dt` seconds.
    pub fn advance(&mut self, dt: f32) {
        self.previous_gust_offset = self.gust_offset;
        self.previous_time = self.time;
        self.gust_offset += self.velocity() * GUST_TRAVEL * dt;
        self.time += dt;
        // The texture repeats every tile: wrap both offsets by the same whole
        // tiles so the frame-to-frame difference (motion vectors) survives.
        let wrap = (self.gust_offset / GUST_TILE_METRES).floor() * GUST_TILE_METRES;
        self.gust_offset -= wrap;
        self.previous_gust_offset -= wrap;
    }

    /// The values shaders need.
    pub fn gpu(&self) -> WindUniform {
        WindUniform {
            direction: self.direction,
            speed: self.speed,
            gustiness: self.gustiness,
            gust_offset: self.gust_offset,
            previous_gust_offset: self.previous_gust_offset,
            time: self.time,
            previous_time: self.previous_time,
            tile_metres: GUST_TILE_METRES,
            _padding: 0.0,
        }
    }
}

/// Wind values as laid out in `shaders/wind/field.wesl` (`WindField`).
/// Field order matters.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct WindUniform {
    pub direction: Vec2,
    pub speed: f32,
    pub gustiness: f32,
    pub gust_offset: Vec2,
    pub previous_gust_offset: Vec2,
    pub time: f32,
    pub previous_time: f32,
    pub tile_metres: f32,
    pub _padding: f32,
}

impl WindUniform {
    /// The uniform as 12 floats, for packing into storage buffers.
    pub fn to_array(self) -> [f32; 12] {
        [
            self.direction.x,
            self.direction.y,
            self.speed,
            self.gustiness,
            self.gust_offset.x,
            self.gust_offset.y,
            self.previous_gust_offset.x,
            self.previous_gust_offset.y,
            self.time,
            self.previous_time,
            self.tile_metres,
            self._padding,
        ]
    }
}

/// The gust noise: R is the gust field (broad fronts), G a finer flutter
/// layer. Tileable, linear, repeat addressing.
#[derive(Resource, Clone, Debug)]
pub struct WindGusts(pub Handle<Image>);

pub struct WindPlugin;

impl Plugin for WindPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, advance.in_set(WindSystems));
    }
}

/// Advances the wind each frame; read the wind after this set.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindSystems;

fn setup(mut commands: Commands, settings: Res<Settings>, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(Wind::from_settings(&settings.wind));
    commands.insert_resource(WindGusts(
        images.add(gust_texture(GUST_TEXTURE_SIZE, 0x917d)),
    ));
}

fn advance(time: Res<Time>, mut wind: ResMut<Wind>) {
    wind.advance(time.delta_secs());
}

/// Unit XZ direction the wind blows towards, from the meteorological
/// direction it comes from (degrees clockwise from north; north is -Z, east
/// is +X).
pub fn direction_from(from_degrees: f32) -> Vec2 {
    let towards = (from_degrees + 180.0).to_radians();
    Vec2::new(towards.sin(), -towards.cos())
}

/// Tileable two-layer noise: 4D Perlin sampled on a torus, so both axes wrap
/// without seams. Values are spread to use the full [0, 1] range.
fn gust_texture(size: u32, seed: u32) -> Image {
    let fronts = Fbm::<Perlin>::new(seed).set_octaves(4).set_persistence(0.5);
    let flutter = Fbm::<Perlin>::new(seed + 1)
        .set_octaves(3)
        .set_persistence(0.55);
    let torus = |u: f64, v: f64, radius: f64| {
        let (a, b) = (u * std::f64::consts::TAU, v * std::f64::consts::TAU);
        [
            a.cos() * radius,
            a.sin() * radius,
            b.cos() * radius,
            b.sin() * radius,
        ]
    };
    let count = (size * size) as usize;
    let mut layers = [Vec::with_capacity(count), Vec::with_capacity(count)];
    for y in 0..size {
        for x in 0..size {
            let (u, v) = (
                f64::from(x) / f64::from(size),
                f64::from(y) / f64::from(size),
            );
            // Radius sets the feature count per tile: gust fronts about 12 m
            // across, flutter about 6 m.
            layers[0].push(fronts.get(torus(u, v, 1.6)) as f32);
            layers[1].push(flutter.get(torus(u, v, 3.0)) as f32);
        }
    }
    // fBm bunches around its mean; stretch each layer so its 5th and 95th
    // percentiles land on 0.1 and 0.9, so the shaping thresholds in
    // `field.wesl` select a predictable share of the area.
    for layer in &mut layers {
        let mut sorted = layer.clone();
        sorted.sort_by(f32::total_cmp);
        let lo = sorted[count / 20];
        let hi = sorted[count - 1 - count / 20];
        for value in layer.iter_mut() {
            *value = 0.1 + 0.8 * (*value - lo) / (hi - lo).max(1e-6);
        }
    }
    let mut data = Vec::with_capacity(count * 2);
    for i in 0..count {
        data.push(unorm8(layers[0][i]));
        data.push(unorm8(layers[1][i]));
    }
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

fn unorm8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn westerly_blows_east() {
        let d = direction_from(270.0);
        assert!((d - Vec2::X).length() < 1e-6, "{d}");
        let d = direction_from(0.0);
        // A northerly blows south (+Z).
        assert!((d - Vec2::Y).length() < 1e-6, "{d}");
    }

    #[test]
    fn offset_integrates_velocity_and_wraps() {
        let mut wind = Wind::from_settings(&WindSettings {
            from_degrees: 270.0,
            speed: 5.0,
            gustiness: 0.5,
        });
        let mut travelled = 0.0;
        for _ in 0..10_000 {
            wind.advance(0.05);
            travelled += 5.0 * 0.05;
            let step = wind.gust_offset - wind.previous_gust_offset;
            assert!((step - Vec2::new(0.25, 0.0)).length() < 1e-3, "{step}");
            assert!(wind.gust_offset.x >= 0.0 && wind.gust_offset.x < GUST_TILE_METRES);
        }
        let expected = travelled % GUST_TILE_METRES;
        assert!((wind.gust_offset.x - expected).abs() < 0.05);
    }

    #[test]
    fn gust_texture_tiles_and_spans_range() {
        let image = gust_texture(64, 3);
        let data = image.data.as_ref().unwrap();
        let at = |x: usize, y: usize, c: usize| f32::from(data[(y * 64 + x) * 2 + c]);
        // Neighbours across the wrap differ no more than neighbours inside.
        let mut seam = 0.0f32;
        let mut inside = 0.0f32;
        for i in 0..64 {
            for c in 0..2 {
                seam = seam.max((at(63, i, c) - at(0, i, c)).abs());
                seam = seam.max((at(i, 63, c) - at(i, 0, c)).abs());
                inside = inside.max((at(31, i, c) - at(32, i, c)).abs());
            }
        }
        assert!(seam <= inside * 1.5 + 2.0, "seam {seam} vs inside {inside}");
        let (lo, hi) = data
            .iter()
            .step_by(2)
            .fold((255u8, 0u8), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        assert!(lo < 60 && hi > 195, "range {lo}..{hi}");
    }
}
