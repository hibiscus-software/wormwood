/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tangent-space normals from an equirectangular height map on a sphere.
//!
//! Convention (what the shader must match):
//! - Map: equirectangular, row 0 at the north pole (+90°), longitude
//!   increasing eastward with x and wrapping at the seam.
//! - Frame: local (east, north, up) at the texel's latitude/longitude.
//! - Stored: R = 0.5 + 0.5·n_east, G = 0.5 + 0.5·n_north (BC5 UNORM). The up
//!   component is reconstructed as `sqrt(1 - x² - y²)` and is always ≥ 0.
//!
//! Slopes use central differences with true spherical texel spacing: at
//! latitude φ one texel spans `2π/W · r·cosφ` east-west and `π/H · r`
//! north-south, `r = radius + h`. Heights and radius share one unit (km).

use std::f64::consts::PI;

use rayon::prelude::*;
use serde::Deserialize;

use crate::filter::LinearImage;

/// Job parameters for a normal map built from a height map.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct NormalMap {
    /// Reference sphere radius, in the height map's unit (Moon: 1737.4 km).
    pub radius: f64,
    /// Height exaggeration; 1.0 is true relief.
    pub height_scale: f64,
}

/// Two-channel normals from an RGB tangent-space normal map (OpenGL
/// convention, stored as 0.5 + 0.5·n), at one chain level.
///
/// The chain averages the stored colours, which averages the vectors; the
/// average is shorter than unit length where the normals disagree, so every
/// level is renormalised before X and Y are kept. A degenerate texel (zero
/// vector) points straight up.
///
/// `flip_green` reads a DirectX-convention map (green pointing down).
pub fn from_rgb(image: &LinearImage, flip_green: bool) -> LinearImage {
    assert_eq!(image.channels, 3);
    let mut data = vec![0.0f32; image.width * image.height * 2];
    data.par_chunks_mut(2)
        .zip(image.data.par_chunks(3))
        .for_each(|(out, rgb)| {
            let n = [
                2.0 * rgb[0] - 1.0,
                if flip_green {
                    1.0 - 2.0 * rgb[1]
                } else {
                    2.0 * rgb[1] - 1.0
                },
                (2.0 * rgb[2] - 1.0).max(0.0),
            ];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let (x, y) = if length > 1e-6 {
                (n[0] / length, n[1] / length)
            } else {
                (0.0, 0.0)
            };
            out[0] = 0.5 + 0.5 * x;
            out[1] = 0.5 + 0.5 * y;
        });
    LinearImage {
        width: image.width,
        height: image.height,
        channels: 2,
        data,
    }
}

/// Normals for one level from the height at that level's resolution.
/// Returns a two-channel image already encoded to [0, 1].
pub fn from_height(height: &LinearImage, params: NormalMap) -> LinearImage {
    assert_eq!(height.channels, 1);
    let (w, h) = (height.width, height.height);
    let sample = |x: isize, y: isize| -> f64 {
        // Across a pole: same row, opposite meridian.
        let (x, y) = if y < 0 {
            (x + w as isize / 2, -1 - y)
        } else if y >= h as isize {
            (x + w as isize / 2, 2 * h as isize - 1 - y)
        } else {
            (x, y)
        };
        let x = x.rem_euclid(w as isize) as usize;
        f64::from(height.data[y as usize * w + x])
    };
    // The texel rows nearest the poles sit half a texel away from them; never
    // let cos φ drop below that (guards rounding at tiny sizes).
    let cos_min = (0.5 * PI / h as f64).sin().max(1e-9);
    let step_east = 2.0 * PI / w as f64;
    let step_north = PI / h as f64;
    let scale = params.height_scale;

    let mut data = vec![0.0f32; w * h * 2];
    data.par_chunks_mut(w * 2).enumerate().for_each(|(y, row)| {
        let latitude = 0.5 * PI - PI * (y as f64 + 0.5) / h as f64;
        let cos_lat = latitude.cos().max(cos_min);
        let y = y as isize;
        for (x, out) in row.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let x = x as isize;
            let r = params.radius + sample(x, y);
            let east =
                scale * (sample(x + 1, y) - sample(x - 1, y)) / (2.0 * step_east * r * cos_lat);
            let north = scale * (sample(x, y - 1) - sample(x, y + 1)) / (2.0 * step_north * r);
            // n ∝ (-∂h/∂e, -∂h/∂n, 1)
            let inv = 1.0 / (1.0 + east * east + north * north).sqrt();
            out[0] = (0.5 - 0.5 * east * inv) as f32;
            out[1] = (0.5 - 0.5 * north * inv) as f32;
        }
    });
    LinearImage {
        width: w,
        height: h,
        channels: 2,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOON: NormalMap = NormalMap {
        radius: 1737.4,
        height_scale: 1.0,
    };

    fn height_map(w: usize, h: usize, f: impl Fn(f64, f64) -> f64) -> LinearImage {
        let mut data = Vec::with_capacity(w * h);
        for y in 0..h {
            let lat = 0.5 * PI - PI * (y as f64 + 0.5) / h as f64;
            for x in 0..w {
                let lon = -PI + 2.0 * PI * (x as f64 + 0.5) / w as f64;
                data.push(f(lat, lon) as f32);
            }
        }
        LinearImage {
            width: w,
            height: h,
            channels: 1,
            data,
        }
    }

    /// Decoded (east, north, up) at a texel.
    fn normal(map: &LinearImage, x: usize, y: usize) -> [f64; 3] {
        let i = (y * map.width + x) * 2;
        let e = 2.0 * f64::from(map.data[i]) - 1.0;
        let n = 2.0 * f64::from(map.data[i + 1]) - 1.0;
        [e, n, (1.0 - e * e - n * n).max(0.0).sqrt()]
    }

    #[test]
    fn rgb_normals_are_renormalised() {
        // Two opposite tilts averaged by the chain: (±0.6, 0, 0.8) gives
        // (0, 0, 0.8), which must come back as straight up.
        let image = LinearImage {
            width: 2,
            height: 1,
            channels: 3,
            data: vec![0.5, 0.5, 0.9, 0.5 + 0.5 * 0.6, 0.5, 0.9],
        };
        let out = from_rgb(&image, false);
        assert!((out.data[0] - 0.5).abs() < 1e-6 && (out.data[1] - 0.5).abs() < 1e-6);
        // (0.6, 0, 0.8) is unit length and keeps its X.
        assert!((out.data[2] - 0.8).abs() < 1e-5, "{}", out.data[2]);
        assert!((out.data[3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn flat_terrain_points_up() {
        let map = from_height(&height_map(64, 32, |_, _| 3.0), MOON);
        for p in map.data.as_chunks::<2>().0 {
            assert!((p[0] - 0.5).abs() < 1e-6 && (p[1] - 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn northward_rise_tilts_normal_south() {
        // h = g·R·φ: slope g along north near the equator.
        let g = 0.05;
        let map = from_height(&height_map(256, 128, |lat, _| g * MOON.radius * lat), MOON);
        let expected = -g / (1.0 + g * g).sqrt();
        for y in 60..68 {
            for x in [0, 37, 128, 255] {
                let [e, n, _] = normal(&map, x, y);
                assert!(e.abs() < 0.01, "east {e}");
                assert!(
                    (n - expected).abs() < 0.01,
                    "({x},{y}) north {n} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn eastward_rise_uses_cos_latitude_spacing() {
        // h = g·R·cosφ·λ: slope g along east at every latitude (away from
        // the seam, where λ jumps).
        let g = 0.05;
        let f = |lat: f64, lon: f64| g * MOON.radius * lat.cos() * lon;
        let map = from_height(&height_map(512, 256, f), MOON);
        let expected = -g / (1.0 + g * g).sqrt();
        for y in [120, 128, 135] {
            for x in [250, 256, 262] {
                let [e, _, _] = normal(&map, x, y);
                assert!(
                    (e - expected).abs() < 0.01,
                    "({x},{y}) east {e} vs {expected}"
                );
            }
        }
        // At 60° latitude the same relief per texel is twice as steep per km,
        // which the formula already absorbs: still slope g.
        let y60 = ((0.5 * PI - PI / 3.0) / PI * 256.0) as usize;
        let [e, _, _] = normal(&map, 256, y60);
        assert!((e - expected).abs() < 0.02, "60°: {e} vs {expected}");
    }

    #[test]
    fn bump_normals_point_away_from_the_peak() {
        let sigma = 0.05; // radians
        let f = |lat: f64, lon: f64| 5.0 * (-(lat * lat + lon * lon) / (2.0 * sigma * sigma)).exp();
        let map = from_height(&height_map(512, 256, f), MOON);
        let (cx, cy) = (256, 128);
        let [e_east, n_east, _] = normal(&map, cx + 6, cy);
        let [e_west, _, _] = normal(&map, cx - 7, cy);
        let [e_north, n_north, _] = normal(&map, cx, cy - 7);
        let [_, n_south, _] = normal(&map, cx, cy + 6);
        assert!(e_east > 0.0 && e_west < 0.0, "{e_east} {e_west}");
        assert!(n_north > 0.0 && n_south < 0.0, "{n_north} {n_south}");
        assert!(n_east.abs() < 0.02 && e_north.abs() < 0.02);
        // Exaggeration steepens.
        let steep = from_height(
            &height_map(512, 256, f),
            NormalMap {
                height_scale: 4.0,
                ..MOON
            },
        );
        assert!(normal(&steep, cx + 6, cy)[0] > e_east);
    }

    #[test]
    fn poles_and_tiny_levels_stay_finite() {
        // A smooth field in 3D (h ∝ X), well defined across the poles.
        let f = |lat: f64, lon: f64| lat.cos() * lon.cos();
        for (w, h) in [(64, 32), (2, 1), (1, 1)] {
            let map = from_height(&height_map(w, h, f), MOON);
            for p in map.data.as_chunks::<2>().0 {
                assert!(p[0].is_finite() && p[1].is_finite());
                assert!((0.0..=1.0).contains(&p[0]) && (0.0..=1.0).contains(&p[1]));
            }
        }
        // 1 km of relief over the whole Moon is nearly flat everywhere,
        // including the polar rows.
        let map = from_height(&height_map(64, 32, f), MOON);
        for y in [0, 31] {
            for x in 0..64 {
                let [e, n, _] = normal(&map, x, y);
                assert!(e.abs() < 0.01 && n.abs() < 0.01, "({x},{y}) {e} {n}");
            }
        }
    }
}
