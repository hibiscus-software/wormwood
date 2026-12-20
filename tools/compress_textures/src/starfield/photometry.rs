/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Aperture photometry on the baked map, used as a self-check: the sum of
//! `Y·Ω` in an aperture minus the median annulus radiance times the
//! aperture's solid angle.

use super::sky::{for_texels_within, texel_solid_angle};
use crate::filter::LinearImage;

pub fn luminance(image: &LinearImage, x: usize, y: usize) -> f64 {
    let p = image.pixel_clamped(x, y);
    0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
}

pub fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        0.5 * (values[n / 2 - 1] + values[n / 2])
    }
}

/// Background-subtracted aperture flux (map units × sr) of one star, or
/// `None` if the aperture or annulus is empty.
pub fn measure_star(
    image: &LinearImage,
    ra_deg: f64,
    dec_deg: f64,
    aperture_arcmin: f64,
    annulus_arcmin: (f64, f64),
) -> Option<f64> {
    let (w, h) = (image.width, image.height);
    let arcmin = (1.0f64 / 60.0).to_radians();
    let aperture = aperture_arcmin * arcmin;
    let (inner, outer) = (annulus_arcmin.0 * arcmin, annulus_arcmin.1 * arcmin);

    let mut sum = 0.0;
    let mut solid_angle = 0.0;
    let mut texels = 0;
    for_texels_within(w, h, ra_deg, dec_deg, aperture, |x, y, _| {
        let omega = texel_solid_angle(y, w, h);
        sum += luminance(image, x, y) * omega;
        solid_angle += omega;
        texels += 1;
    });
    let mut ring = Vec::new();
    for_texels_within(w, h, ra_deg, dec_deg, outer, |x, y, sep| {
        if sep >= inner {
            ring.push(luminance(image, x, y));
        }
    });
    if texels == 0 || ring.is_empty() {
        return None;
    }
    let background = median(&mut ring);
    Some(sum - background * solid_angle)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    fn blank(w: usize, h: usize, background: f32) -> LinearImage {
        LinearImage {
            width: w,
            height: h,
            channels: 3,
            data: vec![background; w * h * 3],
        }
    }

    #[test]
    fn uniform_disc_at_dec_60_measures_its_solid_angle() {
        // A disc of uniform radiance: the measured flux must be L × the
        // disc's solid angle 2π(1 − cos r), stretched columns or not.
        let (w, h) = (4096, 2048);
        let mut image = blank(w, h, 0.0);
        let radius = 1.0f64.to_radians();
        let (ra, dec) = (123.0, 60.0);
        for_texels_within(w, h, ra, dec, radius, |x, y, _| {
            let i = (y * w + x) * 3;
            image.data[i..i + 3].copy_from_slice(&[2.0, 2.0, 2.0]);
        });
        let flux = measure_star(&image, ra, dec, 90.0, (120.0, 150.0)).unwrap();
        let expected = 2.0 * 2.0 * PI * (1.0 - radius.cos());
        assert!(
            (flux - expected).abs() / expected < 0.02,
            "{flux} vs {expected}"
        );
    }
}
