/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Draws a plant from the side, without perspective, into the buffers an
//! impostor is made of: what colour is there, which way it faces, how much
//! sky it sees, whether it is leaf, and how much of the pixel it covers.
//!
//! The frame is drawn at `SUPERSAMPLE` times its size and averaged. Leaf
//! cards are cut by their opacity one sample at a time, against a random
//! threshold, so a card that is 40 % leaf covers 40 % of its samples
//! whatever the size of its leaves against a sample.

use glam::{Vec2, Vec3};

use crate::{model::Primitive, texture::Texture};

/// Samples per pixel along each axis.
pub const SUPERSAMPLE: usize = 3;
/// How far a leaf card's normal is turned towards the direction out of the
/// crown: seen from far off a crown is lit as a rounded mass, not as cards.
const CROWN_NORMAL: f32 = 0.55;

/// What a primitive is drawn with.
pub struct Surface<'a> {
    pub albedo: &'a Texture,
    /// Opacity in its blue channel (leaf packs); none for bark.
    pub opacity: Option<&'a Texture>,
}

/// The part of space a frame shows.
#[derive(Clone, Copy)]
pub struct Frame {
    /// Half its width, and its lower and upper edge, metres.
    pub half_width: f32,
    pub bottom: f32,
    pub top: f32,
    /// Direction from the plant to the viewer, as a turn about the trunk
    /// from +Z towards +X, radians.
    pub azimuth: f32,
}

/// One frame's pixels, `size` x `size`.
pub struct Pixels {
    pub size: usize,
    /// Linear albedo.
    pub albedo: Vec<[f32; 3]>,
    /// Unit normal in the frame's axes: right, up, towards the viewer.
    pub normal: Vec<[f32; 3]>,
    pub sky: Vec<f32>,
    pub leaf: Vec<f32>,
    pub cover: Vec<f32>,
}

#[derive(Clone, Copy, Default)]
struct Sample {
    depth: f32,
    albedo: [f32; 3],
    normal: [f32; 3],
    sky: f32,
    leaf: f32,
    hit: bool,
}

fn hash(x: u32, y: u32, z: u32) -> f32 {
    let mut h =
        x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ z.wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

pub fn draw(primitives: &[(&Primitive, Surface)], frame: Frame, size: usize) -> Pixels {
    let side = size * SUPERSAMPLE;
    let (sin, cos) = frame.azimuth.sin_cos();
    let towards = Vec3::new(sin, 0.0, cos);
    let right = Vec3::new(cos, 0.0, -sin);
    let scale = Vec2::new(
        side as f32 / (2.0 * frame.half_width),
        side as f32 / (frame.top - frame.bottom),
    );
    // Sample coordinates: x to the right, y down from the top edge.
    let project = |p: Vec3| {
        (
            Vec2::new(
                (p.dot(right) + frame.half_width) * scale.x,
                (frame.top - p.y) * scale.y,
            ),
            p.dot(towards),
        )
    };
    let mut samples = vec![
        Sample {
            depth: f32::MIN,
            ..Sample::default()
        };
        side * side
    ];

    for (index, (primitive, surface)) in primitives.iter().enumerate() {
        let texels = surface.albedo.size();
        for (triangle, corner) in primitive.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = [corner[0] as usize, corner[1] as usize, corner[2] as usize];
            let (pa, da) = project(primitive.positions[a]);
            let (pb, db) = project(primitive.positions[b]);
            let (pc, dc) = project(primitive.positions[c]);
            let area = (pb - pa).perp_dot(pc - pa);
            if area.abs() < 1e-9 {
                continue;
            }
            let min = pa.min(pb).min(pc).floor().max(Vec2::ZERO);
            let max = pa.max(pb).max(pc).ceil().min(Vec2::splat(side as f32));
            if min.x >= max.x || min.y >= max.y {
                continue;
            }
            let (ua, ub, uc) = (primitive.uvs[a], primitive.uvs[b], primitive.uvs[c]);
            // Texels per sample, for the mip to read.
            let uv_area = ((ub - ua) * texels).perp_dot((uc - ua) * texels).abs();
            let lod = 0.5 * (uv_area / area.abs()).max(1.0).log2();
            let seed = (index as u32) << 24 ^ triangle as u32;
            for y in min.y as usize..max.y as usize {
                for x in min.x as usize..max.x as usize {
                    let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let wa = (pb - p).perp_dot(pc - p) / area;
                    let wb = (pc - p).perp_dot(pa - p) / area;
                    let wc = 1.0 - wa - wb;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let depth = wa * da + wb * db + wc * dc;
                    let sample = &mut samples[y * side + x];
                    if depth <= sample.depth {
                        continue;
                    }
                    let uv = ua * wa + ub * wb + uc * wc;
                    if let Some(opacity) = surface.opacity
                        && opacity.sample(uv, lod)[2] <= hash(x as u32, y as u32, seed)
                    {
                        continue;
                    }
                    let position = primitive.positions[a] * wa
                        + primitive.positions[b] * wb
                        + primitive.positions[c] * wc;
                    let mut normal = (primitive.normals[a] * wa
                        + primitive.normals[b] * wb
                        + primitive.normals[c] * wc)
                        .normalize_or(towards);
                    if primitive.leaf {
                        // The side that faces the viewer, rounded off.
                        if normal.dot(towards) < 0.0 {
                            normal = -normal;
                        }
                        let outward = Vec3::new(position.x, 0.0, position.z).normalize_or(towards)
                            + Vec3::Y * 0.4;
                        normal = normal
                            .lerp(outward.normalize(), CROWN_NORMAL)
                            .normalize_or(towards);
                    }
                    *sample = Sample {
                        depth,
                        albedo: surface.albedo.sample(uv, lod),
                        normal: [normal.dot(right), normal.y, normal.dot(towards)],
                        sky: primitive.sky[a] * wa + primitive.sky[b] * wb + primitive.sky[c] * wc,
                        leaf: if primitive.leaf { 1.0 } else { 0.0 },
                        hit: true,
                    };
                }
            }
        }
    }

    // Average the samples of each pixel that hit something.
    let mut pixels = Pixels {
        size,
        albedo: vec![[0.0; 3]; size * size],
        normal: vec![[0.0, 0.0, 1.0]; size * size],
        sky: vec![1.0; size * size],
        leaf: vec![0.0; size * size],
        cover: vec![0.0; size * size],
    };
    for y in 0..size {
        for x in 0..size {
            let mut hits = 0.0f32;
            let mut albedo = [0.0f32; 3];
            let mut normal = Vec3::ZERO;
            let (mut sky, mut leaf) = (0.0f32, 0.0f32);
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let s = &samples[(y * SUPERSAMPLE + sy) * side + x * SUPERSAMPLE + sx];
                    if !s.hit {
                        continue;
                    }
                    hits += 1.0;
                    for (total, value) in albedo.iter_mut().zip(s.albedo) {
                        *total += value;
                    }
                    normal += Vec3::from(s.normal);
                    sky += s.sky;
                    leaf += s.leaf;
                }
            }
            if hits == 0.0 {
                continue;
            }
            let i = y * size + x;
            pixels.albedo[i] = albedo.map(|c| c / hits);
            pixels.normal[i] = normal.normalize_or(Vec3::Z).to_array();
            pixels.sky[i] = sky / hits;
            pixels.leaf[i] = leaf / hits;
            pixels.cover[i] = hits / (SUPERSAMPLE * SUPERSAMPLE) as f32;
        }
    }
    pixels
}

impl Pixels {
    /// Spreads colour, normal, sky and leaf share from the covered pixels
    /// into the empty ones around them, so that filtering and mips never
    /// mix in a background.
    pub fn dilate(&mut self, rounds: usize) {
        let size = self.size;
        let mut known: Vec<bool> = self.cover.iter().map(|&c| c > 0.0).collect();
        for _ in 0..rounds {
            let before = known.clone();
            for y in 0..size {
                for x in 0..size {
                    let i = y * size + x;
                    if before[i] {
                        continue;
                    }
                    let mut n = 0.0f32;
                    let mut albedo = [0.0f32; 3];
                    let mut normal = Vec3::ZERO;
                    let (mut sky, mut leaf) = (0.0f32, 0.0f32);
                    for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        if nx < 0 || ny < 0 || nx >= size as i64 || ny >= size as i64 {
                            continue;
                        }
                        let j = ny as usize * size + nx as usize;
                        if !before[j] {
                            continue;
                        }
                        n += 1.0;
                        for (total, value) in albedo.iter_mut().zip(self.albedo[j]) {
                            *total += value;
                        }
                        normal += Vec3::from(self.normal[j]);
                        sky += self.sky[j];
                        leaf += self.leaf[j];
                    }
                    if n == 0.0 {
                        continue;
                    }
                    self.albedo[i] = albedo.map(|c| c / n);
                    self.normal[i] = normal.normalize_or(Vec3::Z).to_array();
                    self.sky[i] = sky / n;
                    self.leaf[i] = leaf / n;
                    known[i] = true;
                }
            }
        }
    }
}
