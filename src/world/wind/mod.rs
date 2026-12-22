/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The wind near the ground: the single source of truth for everything
//! that moves with it (grass, sound).
//!
//! [`Wind`] holds the mean wind (direction, speed, gustiness, written by
//! the weather) and the gust offset: how far the gust pattern has
//! travelled, integrated every frame from the wind velocity, so changing
//! the speed never makes the pattern jump. Gusts are a tileable noise
//! texture ([`WindGusts`]) scrolled by that offset; shaders sample it
//! through `shaders/wind/field.wesl` with the values from [`Wind::gpu`].
//!
//! The field has three layers, read from the same texture:
//!
//! - gust fronts, about 12 m across, travelling with the wind;
//! - gust groups, about 100 m across (the texture read at 8x the scale):
//!   bursts of strong fronts with deeper lulls between them;
//! - flutter, about 6 m across, for the grass.
//!
//! [`GustField`] keeps the texture's bytes on the CPU and [`Wind::speed_at`]
//! repeats the shader's shaping, so sound hears a gust exactly where the
//! grass shows it. The direction also wanders by a few degrees over tens of
//! seconds, more in gusty wind.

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
/// Gust groups: the texture read at this many tiles per repeat, shifted so
/// they do not line up with the fronts. Mirrored in `field.wesl`.
pub const GROUP_TILES: f32 = 8.0;
const GROUP_SHIFT: Vec2 = Vec2::new(0.37, 0.61);
/// Short-term wander of the direction, degrees at gustiness 1.
const WOBBLE_DEGREES: f32 = 12.0;

/// The wind now. Systems that change the weather write the mean values; the
/// offset and time are advanced here.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Wind {
    /// Unit XZ vector the mean wind blows towards (x east, y south).
    pub mean_direction: Vec2,
    /// Unit XZ vector the wind blows towards now: the mean direction and
    /// its short-term wander.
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
    /// Mean of the gust shaping over the field ([`GustField::bias`]),
    /// removed so gusts and lulls average out to the mean speed.
    pub gust_bias: f32,
}

impl Wind {
    pub fn from_settings(settings: &WindSettings) -> Self {
        let direction = direction_from(settings.from_degrees);
        Self {
            mean_direction: direction,
            direction,
            speed: settings.speed.max(0.0),
            gustiness: settings.gustiness.clamp(0.0, 1.0),
            gust_offset: Vec2::ZERO,
            previous_gust_offset: Vec2::ZERO,
            time: 0.0,
            previous_time: 0.0,
            gust_bias: 0.0,
        }
    }

    /// Sets the mean wind (from the weather).
    pub fn set_mean(&mut self, from_degrees: f32, speed: f32, gustiness: f32) {
        self.mean_direction = direction_from(from_degrees);
        self.speed = speed.max(0.0);
        self.gustiness = gustiness.clamp(0.0, 1.0);
    }

    /// Local wind speed (m/s) at world XZ, as the grass shows it.
    pub fn speed_at(&self, field: &GustField, xz: Vec2) -> f32 {
        let sample = field.sample(xz, self.gust_offset);
        gust_speed(self.speed, self.gustiness, self.gust_bias, sample)
    }

    /// Wind velocity now, m/s, in world XZ.
    pub fn velocity(&self) -> Vec2 {
        self.direction * self.speed
    }

    /// Moves the gust pattern on by `dt` seconds.
    pub fn advance(&mut self, dt: f32) {
        self.previous_gust_offset = self.gust_offset;
        self.previous_time = self.time;
        self.time += dt;
        let wobble = WOBBLE_DEGREES.to_radians() * self.gustiness * wander(self.time);
        self.direction = Vec2::from_angle(wobble).rotate(self.mean_direction);
        self.gust_offset += self.velocity() * GUST_TRAVEL * dt;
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
            gust_bias: self.gust_bias,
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
    pub gust_bias: f32,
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
            self.gust_bias,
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
    let _span = crate::core::profile::span("world::wind::setup");
    let field = GustField::generate(GUST_TEXTURE_SIZE, 0x917d);
    let mut wind = Wind::from_settings(&settings.wind);
    wind.gust_bias = field.bias();
    commands.insert_resource(wind);
    commands.insert_resource(WindGusts(images.add(field.image())));
    commands.insert_resource(field);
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

/// The meteorological direction (degrees clockwise from north) of a wind
/// that blows towards `towards` (XZ): the inverse of [`direction_from`].
pub fn from_of(towards: Vec2) -> f32 {
    (towards.x.atan2(-towards.y).to_degrees() + 180.0).rem_euclid(360.0)
}

/// Slow, smooth wander in [-1, 1] over tens of seconds (two incommensurate
/// sines).
fn wander(time: f32) -> f32 {
    0.6 * (std::f32::consts::TAU * time / 47.0 + 1.3).sin()
        + 0.4 * (std::f32::consts::TAU * time / 19.0 + 0.4).sin()
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One reading of the gust texture at a place: front strength, flutter
/// and gust group, each in [0, 1].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GustSample {
    pub front: f32,
    pub flutter: f32,
    pub group: f32,
}

/// The gust shaping before gustiness, mirrored in `field.wesl`
/// (`gust_shape`): narrow fronts, strong in active groups and weak in
/// quiet ones, with lulls between fronts and quiet groups lowering the
/// wind further.
pub fn gust_shape(front: f32, group: f32) -> f32 {
    let peak = smoothstep(0.45, 0.85, front);
    let lull = 1.0 - smoothstep(0.1, 0.45, front);
    let active = smoothstep(0.25, 0.75, group);
    1.2 * peak * (0.3 + 1.0 * active) - 0.4 * lull - 0.35 * (1.0 - active)
}

/// Local wind speed from the mean wind and a gust reading, mirrored in
/// `field.wesl` (`gust_speed`).
pub fn gust_speed(speed: f32, gustiness: f32, bias: f32, sample: GustSample) -> f32 {
    let factor = 1.0 + gustiness * (gust_shape(sample.front, sample.group) - bias);
    (speed * factor).max(0.0)
}

/// The gust texture's texels on the CPU (R fronts, G flutter), as the GPU
/// reads them.
#[derive(Resource, Clone, Debug)]
pub struct GustField {
    size: u32,
    texels: Vec<[u8; 2]>,
}

impl GustField {
    /// Tileable two-layer noise: 4D Perlin sampled on a torus, so both axes
    /// wrap without seams. Values are spread to use the full [0, 1] range.
    pub fn generate(size: u32, seed: u32) -> Self {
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
                // Radius sets the feature count per tile: gust fronts about
                // 12 m across, flutter about 6 m.
                layers[0].push(fronts.get(torus(u, v, 1.6)) as f32);
                layers[1].push(flutter.get(torus(u, v, 3.0)) as f32);
            }
        }
        // fBm bunches around its mean; stretch each layer so its 5th and
        // 95th percentiles land on 0.1 and 0.9, so the shaping thresholds
        // select a predictable share of the area.
        for layer in &mut layers {
            let mut sorted = layer.clone();
            sorted.sort_by(f32::total_cmp);
            let lo = sorted[count / 20];
            let hi = sorted[count - 1 - count / 20];
            for value in layer.iter_mut() {
                *value = 0.1 + 0.8 * (*value - lo) / (hi - lo).max(1e-6);
            }
        }
        let texels = (0..count)
            .map(|i| [unorm8(layers[0][i]), unorm8(layers[1][i])])
            .collect();
        Self { size, texels }
    }

    /// Bilinear read with repeat, texel centres at half-texels (as the
    /// GPU's linear sampler).
    fn bilinear(&self, uv: Vec2) -> Vec2 {
        let size = self.size as i64;
        let p = uv * self.size as f32 - 0.5;
        let base = p.floor();
        let f = p - base;
        let at = |dx: i64, dy: i64| {
            let x = (base.x as i64 + dx).rem_euclid(size);
            let y = (base.y as i64 + dy).rem_euclid(size);
            let t = self.texels[(y * size + x) as usize];
            Vec2::new(f32::from(t[0]), f32::from(t[1])) / 255.0
        };
        let top = at(0, 0).lerp(at(1, 0), f.x);
        let bottom = at(0, 1).lerp(at(1, 1), f.x);
        top.lerp(bottom, f.y)
    }

    /// The gust reading at world XZ for a gust offset.
    pub fn sample(&self, xz: Vec2, offset: Vec2) -> GustSample {
        let uv = (xz - offset) / GUST_TILE_METRES;
        let near = self.bilinear(uv);
        let group = self.bilinear(uv / GROUP_TILES + GROUP_SHIFT).x;
        GustSample {
            front: near.x,
            flutter: near.y,
            group,
        }
    }

    /// Mean of [`gust_shape`] over one repeat of the whole pattern.
    pub fn bias(&self) -> f32 {
        let steps = 512;
        let span = GUST_TILE_METRES * GROUP_TILES;
        let mut sum = 0.0;
        for y in 0..steps {
            for x in 0..steps {
                let xz = (Vec2::new(x as f32, y as f32) + 0.5) / steps as f32 * span;
                let s = self.sample(xz, Vec2::ZERO);
                sum += f64::from(gust_shape(s.front, s.group));
            }
        }
        (sum / f64::from(steps * steps)) as f32
    }

    /// The texture for the GPU.
    pub fn image(&self) -> Image {
        let data = self.texels.iter().flatten().copied().collect();
        let mut image = Image::new(
            Extent3d {
                width: self.size,
                height: self.size,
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
        for from in [0.0, 45.0, 135.0, 270.0, 359.0] {
            let back = from_of(direction_from(from) * 3.0);
            assert!((back - from).abs() < 1e-3, "{from}: {back}");
        }
    }

    #[test]
    fn offset_integrates_velocity_and_wraps() {
        let mut wind = Wind::from_settings(&WindSettings {
            from_degrees: 270.0,
            speed: 5.0,
            // Steady, so the direction does not wander.
            gustiness: 0.0,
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
        let image = GustField::generate(64, 3).image();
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

    /// Gusts and lulls average out: the mean local speed over the pattern
    /// is the mean wind, at any gustiness.
    #[test]
    fn gusts_average_to_the_mean() {
        let field = GustField::generate(128, 0x917d);
        let bias = field.bias();
        for gustiness in [0.3, 0.7, 1.0] {
            let mut wind = Wind::from_settings(&WindSettings {
                from_degrees: 270.0,
                speed: 5.0,
                gustiness,
            });
            wind.gust_bias = bias;
            let (mut sum, mut peak, mut low) = (0.0, 0.0f32, f32::MAX);
            let steps = 400;
            let span = GUST_TILE_METRES * GROUP_TILES;
            for y in 0..steps {
                for x in 0..steps {
                    let xz = Vec2::new(x as f32 + 0.25, y as f32 + 0.75) / steps as f32 * span;
                    let v = wind.speed_at(&field, xz);
                    sum += v;
                    peak = peak.max(v);
                    low = low.min(v);
                }
            }
            let mean = sum / (steps * steps) as f32;
            assert!((mean - 5.0).abs() < 0.15, "{gustiness}: {mean}");
            // Strong gusts well above the mean, real lulls below it.
            assert!(peak > 5.0 * (1.0 + 0.6 * gustiness), "{gustiness}: {peak}");
            assert!(low < 5.0 * (1.0 - 0.4 * gustiness), "{gustiness}: {low}");
        }
    }

    #[test]
    fn direction_wanders_a_little() {
        let mut wind = Wind::from_settings(&WindSettings {
            from_degrees: 270.0,
            speed: 5.0,
            gustiness: 1.0,
        });
        let mut widest = 0.0f32;
        for _ in 0..6000 {
            wind.advance(0.05);
            widest = widest.max(wind.direction.angle_to(wind.mean_direction).abs());
        }
        assert!(widest.to_degrees() > 5.0 && widest.to_degrees() <= WOBBLE_DEGREES + 0.01);
    }
}
