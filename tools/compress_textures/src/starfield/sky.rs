/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Sky geometry of the equirectangular star map: ICRF/J2000, centred on
//! RA 0h, RA increasing to the left, Dec +90° at row 0.

use std::f64::consts::PI;

/// Map coordinates of a sky position: `u = 0.5 − RA/360°` (wrapped to
/// [0, 1)), `v = 0.5 − Dec/180°`.
pub fn sky_to_uv(ra_deg: f64, dec_deg: f64) -> (f64, f64) {
    (
        (0.5 - ra_deg / 360.0).rem_euclid(1.0),
        0.5 - dec_deg / 180.0,
    )
}

/// RA/Dec (degrees) of the centre of texel `(x, y)`.
pub fn texel_sky(x: usize, y: usize, width: usize, height: usize) -> (f64, f64) {
    let u = (x as f64 + 0.5) / width as f64;
    let v = (y as f64 + 0.5) / height as f64;
    ((360.0 * (0.5 - u)).rem_euclid(360.0), 180.0 * (0.5 - v))
}

/// Solid angle of a texel in row `y`, steradians.
pub fn texel_solid_angle(y: usize, width: usize, height: usize) -> f64 {
    let dec = PI * (0.5 - (y as f64 + 0.5) / height as f64);
    (2.0 * PI / width as f64) * (PI / height as f64) * dec.cos()
}

pub fn unit_vector(ra_deg: f64, dec_deg: f64) -> [f64; 3] {
    let (ra, dec) = (ra_deg.to_radians(), dec_deg.to_radians());
    [dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin()]
}

/// Calls `f(x, y, separation_rad)` for every texel whose centre lies within
/// `radius_rad` of the direction, wrapping RA and handling the poles.
pub fn for_texels_within(
    width: usize,
    height: usize,
    ra_deg: f64,
    dec_deg: f64,
    radius_rad: f64,
    mut f: impl FnMut(usize, usize, f64),
) {
    let centre = unit_vector(ra_deg, dec_deg);
    let dec = dec_deg.to_radians();
    let row_of = |d: f64| (0.5 - d / PI) * height as f64;
    let y_min = row_of((dec + radius_rad).min(0.5 * PI)).floor().max(0.0) as usize;
    let y_max = (row_of((dec - radius_rad).max(-0.5 * PI)).ceil() as usize).min(height - 1);
    let cos_r = radius_rad.cos();
    // Columns: the half-width in RA at the most poleward row of the box.
    let pole_near = (dec.abs() + radius_rad) >= 0.5 * PI - PI / height as f64;
    let (u_centre, _) = sky_to_uv(ra_deg, dec_deg);
    let x_centre = (u_centre * width as f64) as isize;
    let half_columns = if pole_near {
        width as isize
    } else {
        let max_lat = dec.abs() + radius_rad;
        let half_ra = (radius_rad.sin() / max_lat.cos()).min(1.0).asin();
        ((half_ra / (2.0 * PI)) * width as f64).ceil() as isize + 1
    };
    let full_row = 2 * half_columns + 1 >= width as isize;
    for y in y_min..=y_max {
        let columns: Box<dyn Iterator<Item = usize>> = if full_row {
            Box::new(0..width)
        } else {
            Box::new(
                (x_centre - half_columns..=x_centre + half_columns)
                    .map(|x| x.rem_euclid(width as isize) as usize),
            )
        };
        for x in columns {
            let (ra, dc) = texel_sky(x, y, width, height);
            let p = unit_vector(ra, dc);
            let dot = p[0] * centre[0] + p[1] * centre[1] + p[2] * centre[2];
            if dot >= cos_r {
                f(x, y, dot.clamp(-1.0, 1.0).acos());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ra_increases_to_the_left() {
        assert_eq!(sky_to_uv(0.0, 0.0), (0.5, 0.5));
        let (u6, _) = sky_to_uv(90.0, 0.0);
        let (u18, _) = sky_to_uv(270.0, 0.0);
        assert!((u6 - 0.25).abs() < 1e-12, "6h is left of centre");
        assert!((u18 - 0.75).abs() < 1e-12, "18h is right of centre");
        // Wrap: RA 350° is just right of centre (u = 0.5 − 350/360 + 1).
        let (u350, _) = sky_to_uv(350.0, 0.0);
        assert!((u350 - (0.5 - 350.0 / 360.0 + 1.0)).abs() < 1e-12);
        assert_eq!(sky_to_uv(10.0, 90.0).1, 0.0);
        assert_eq!(sky_to_uv(10.0, -90.0).1, 1.0);
        // Texel centres invert the mapping.
        let (w, h) = (360, 180);
        let (ra, dec) = texel_sky(100, 30, w, h);
        let (u, v) = sky_to_uv(ra, dec);
        assert!((u * w as f64 - 100.5).abs() < 1e-9 && (v * h as f64 - 30.5).abs() < 1e-9);
    }

    #[test]
    fn texel_solid_angles_sum_to_sphere_and_halve_at_60() {
        let (w, h) = (512, 256);
        let total: f64 = (0..h).map(|y| texel_solid_angle(y, w, h) * w as f64).sum();
        assert!((total - 4.0 * PI).abs() / (4.0 * PI) < 1e-4);
        // Row whose centre is at dec +60°.
        let y60 = (0..h)
            .min_by(|&a, &b| {
                let da = (texel_sky(0, a, w, h).1 - 60.0).abs();
                let db = (texel_sky(0, b, w, h).1 - 60.0).abs();
                da.total_cmp(&db)
            })
            .unwrap();
        let dec = texel_sky(0, y60, w, h).1.to_radians();
        let ratio = texel_solid_angle(y60, w, h) / texel_solid_angle(h / 2, w, h);
        assert!((ratio - dec.cos() / texel_sky(0, h / 2, w, h).1.to_radians().cos()).abs() < 1e-12);
        assert!((ratio - 0.5).abs() < 0.01);
    }
}
