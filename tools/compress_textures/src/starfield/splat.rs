/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Energy-conserving point-source splatting into the radiance map.
//!
//! A star of illuminance `E` is spread over the four texels around its
//! position with bilinear weights `w_i` (Σ w_i = 1) and added as radiance
//! `E·w_i / Ω_i`, so Σ L_i Ω_i = E exactly. Longitude wraps; rows beyond the
//! poles fold back into the first / last row, keeping Σ w_i = 1.

use super::sky::{sky_to_uv, texel_solid_angle};
use crate::filter::LinearImage;

/// Adds a star of illuminance `lux` and unit-luminance colour `rgb`,
/// multiplied by `scale` (the stored-value scale), to an RGB radiance image.
pub fn splat_star(
    image: &mut LinearImage,
    ra_deg: f64,
    dec_deg: f64,
    lux: f64,
    rgb: [f32; 3],
    scale: f64,
) {
    debug_assert_eq!(image.channels, 3);
    let (w, h) = (image.width, image.height);
    let (u, v) = sky_to_uv(ra_deg, dec_deg);
    // Continuous texel coordinates with texel centres at integers.
    let px = u * w as f64 - 0.5;
    let py = v * h as f64 - 0.5;
    let x0 = px.floor();
    let y0 = py.floor();
    let fx = px - x0;
    let fy = py - y0;
    let x0 = x0 as isize;
    let y0 = y0 as isize;
    for (dy, wy) in [(0, 1.0 - fy), (1, fy)] {
        let y = (y0 + dy).clamp(0, h as isize - 1) as usize;
        let omega = texel_solid_angle(y, w, h);
        for (dx, wx) in [(0, 1.0 - fx), (1, fx)] {
            let weight = wx * wy;
            if weight <= 0.0 {
                continue;
            }
            let x = (x0 + dx).rem_euclid(w as isize) as usize;
            let radiance = lux * weight / omega * scale;
            let i = (y * w + x) * 3;
            for c in 0..3 {
                image.data[i + c] += (radiance * f64::from(rgb[c])) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flux(image: &LinearImage) -> f64 {
        let mut sum = 0.0;
        for y in 0..image.height {
            let omega = texel_solid_angle(y, image.width, image.height);
            for x in 0..image.width {
                let p = image.pixel_clamped(x, y);
                let lum =
                    0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]);
                sum += lum * omega;
            }
        }
        sum
    }

    fn blank(w: usize, h: usize) -> LinearImage {
        LinearImage {
            width: w,
            height: h,
            channels: 3,
            data: vec![0.0; w * h * 3],
        }
    }

    #[test]
    fn flux_is_conserved_everywhere() {
        let white = [1.0f32, 1.0, 1.0];
        let orange = super::super::blackbody::star_rgb(1.5);
        // Equator, RA wrap (u = 0 seam is RA 180°), high dec, near the poles.
        for (ra, dec) in [
            (10.0, 0.0),
            (180.0, 5.0),
            (180.01, -20.0),
            (179.99, 45.0),
            (250.0, 80.0),
            (33.0, 89.95),
            (300.0, -89.99),
        ] {
            for rgb in [white, orange] {
                let mut image = blank(512, 256);
                splat_star(&mut image, ra, dec, 2.5e-6, rgb, 100.0);
                let got = flux(&image);
                let expected = 2.5e-6 * 100.0;
                assert!(
                    (got - expected).abs() / expected < 1e-5,
                    "({ra}, {dec}): {got} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn seam_star_lands_on_both_edges() {
        let mut image = blank(64, 32);
        splat_star(&mut image, 180.0, 0.0, 1.0, [1.0; 3], 1.0);
        let row = 16;
        assert!(image.pixel_clamped(0, row)[0] > 0.0);
        assert!(image.pixel_clamped(63, row)[0] > 0.0);
    }
}
