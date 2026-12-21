/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Textures for the bake: the plain PNG copies `compress_textures` writes of
//! the bark scans and leaf atlases, as mip pyramids in linear light.

use std::path::Path;

use glam::Vec2;

struct Level {
    width: usize,
    height: usize,
    data: Vec<[f32; 3]>,
}

pub struct Texture {
    levels: Vec<Level>,
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

impl Texture {
    /// One value everywhere.
    pub fn flat(value: [f32; 3]) -> Texture {
        Texture {
            levels: vec![Level {
                width: 1,
                height: 1,
                data: vec![value],
            }],
        }
    }

    /// Loads an 8-bit PNG; `srgb` says its samples are sRGB-encoded.
    pub fn load(path: &Path, srgb: bool) -> Result<Texture, String> {
        let image = image::open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .into_rgb8();
        let decode = |v: u8| {
            let v = v as f32 / 255.0;
            if srgb { srgb_to_linear(v) } else { v }
        };
        let mut levels = vec![Level {
            width: image.width() as usize,
            height: image.height() as usize,
            data: image
                .pixels()
                .map(|p| [decode(p[0]), decode(p[1]), decode(p[2])])
                .collect(),
        }];
        // Box-filtered halves down to one texel.
        while levels.last().is_some_and(|l| l.width > 1 || l.height > 1) {
            let last = levels.last().expect("at least the base");
            let (w, h) = ((last.width / 2).max(1), (last.height / 2).max(1));
            let mut data = Vec::with_capacity(w * h);
            for y in 0..h {
                for x in 0..w {
                    let mut sum = [0.0f32; 3];
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let sx = (2 * x + dx).min(last.width - 1);
                        let sy = (2 * y + dy).min(last.height - 1);
                        let texel = last.data[sy * last.width + sx];
                        for (total, value) in sum.iter_mut().zip(texel) {
                            *total += 0.25 * value;
                        }
                    }
                    data.push(sum);
                }
            }
            levels.push(Level {
                width: w,
                height: h,
                data,
            });
        }
        Ok(Texture { levels })
    }

    /// Size of the base level, texels.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.levels[0].width as f32, self.levels[0].height as f32)
    }

    /// Bilinear sample of mip `lod` (rounded), repeating.
    pub fn sample(&self, uv: Vec2, lod: f32) -> [f32; 3] {
        let level = &self.levels[(lod.round().max(0.0) as usize).min(self.levels.len() - 1)];
        let (w, h) = (level.width, level.height);
        let x = uv.x.rem_euclid(1.0) * w as f32 - 0.5;
        let y = uv.y.rem_euclid(1.0) * h as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (kx, ky) = (x - x0, y - y0);
        let at = |dx: i64, dy: i64| {
            let sx = (x0 as i64 + dx).rem_euclid(w as i64) as usize;
            let sy = (y0 as i64 + dy).rem_euclid(h as i64) as usize;
            level.data[sy * w + sx]
        };
        let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
        let mut out = [0.0f32; 3];
        for i in 0..3 {
            let top = a[i] + (b[i] - a[i]) * kx;
            let bottom = c[i] + (d[i] - c[i]) * kx;
            out[i] = top + (bottom - top) * ky;
        }
        out
    }
}
