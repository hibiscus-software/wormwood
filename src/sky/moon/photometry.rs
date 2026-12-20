/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How bright the Moon is: total illuminance from the empirical phase law,
//! and the disc radiance scale that makes the shaded disc add up to it.

/// Lux per unit of 10^(-0.4 m) for a source above the atmosphere (the
/// photometric zero point, magnitude 0 ≈ 2.54 µlux).
pub const LUX_AT_MAGNITUDE_ZERO: f64 = 2.54e-6;

/// Mean Earth–Moon distance the phase law refers to, kilometres.
const MEAN_DISTANCE_KM: f64 = 384_400.0;

/// Mean linear albedo assumed for the albedo map, used to calibrate radiance.
/// The procedural fallback is built to the same mean.
pub const MEAN_ALBEDO: f64 = 0.12;

/// Brightness of the full Earth seen from the Moon relative to sunlight
/// (magnitude −17.7 against the Sun's −26.74).
const FULL_EARTHSHINE_RATIO: f64 = 2.3e-4;

/// Apparent visual magnitude of the Moon at mean distance for a phase angle
/// in degrees (Allen, Astrophysical Quantities).
pub fn magnitude(phase_angle_deg: f64) -> f64 {
    let a = phase_angle_deg.abs();
    -12.73 + 0.026 * a + 4.0e-9 * a.powi(4)
}

/// Lunar illuminance above the atmosphere, lux.
pub fn illuminance(phase_angle_deg: f64, distance_km: f64) -> f64 {
    let distance = MEAN_DISTANCE_KM / distance_km;
    LUX_AT_MAGNITUDE_ZERO * 10f64.powf(-0.4 * magnitude(phase_angle_deg)) * distance * distance
}

/// Average Lommel–Seeliger factor `mu0 / (mu0 + mu)` over the projected
/// disc (zero on the night side) for a phase angle in radians.
pub fn mean_lommel_seeliger(phase_angle: f64) -> f64 {
    const N: usize = 48;
    let (sin_a, cos_a) = phase_angle.sin_cos();
    let mut sum = 0.0;
    let mut count = 0usize;
    for j in 0..N {
        for i in 0..N {
            let x = (i as f64 + 0.5) / N as f64 * 2.0 - 1.0;
            let y = (j as f64 + 0.5) / N as f64 * 2.0 - 1.0;
            let r2 = x * x + y * y;
            if r2 >= 1.0 {
                continue;
            }
            count += 1;
            // Viewer along +z, Sun rotated by the phase angle about y.
            let mu = (1.0 - r2).sqrt();
            let mu0 = x * sin_a + mu * cos_a;
            if mu0 > 0.0 {
                sum += mu0 / (mu0 + mu);
            }
        }
    }
    sum / count as f64
}

/// Shader inputs for the lunar disc.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiscRadiance {
    /// Radiance = scale × albedo × mu0 / (mu0 + mu) on the sunlit side.
    pub sunlit_scale: f32,
    /// Radiance = earthshine × albedo on the night side.
    pub earthshine: f32,
}

/// Calibrates the disc so its pixels integrate to `illuminance` over the
/// true solid angle of the Moon (`angular_radius` in radians).
pub fn disc_radiance(
    phase_angle: f64,
    illuminance: f64,
    angular_radius: f64,
    sun_illuminance: f64,
) -> DiscRadiance {
    let solid_angle = std::f64::consts::PI * angular_radius * angular_radius;
    let shading = mean_lommel_seeliger(phase_angle).max(1e-4);
    let earth_phase = (1.0 - phase_angle.cos()) * 0.5;
    let earth_illuminance = sun_illuminance * FULL_EARTHSHINE_RATIO * earth_phase;
    DiscRadiance {
        sunlit_scale: (illuminance / (solid_angle * MEAN_ALBEDO * shading)) as f32,
        earthshine: (earth_illuminance / std::f64::consts::PI) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_and_quarter_moon() {
        let full = illuminance(0.0, MEAN_DISTANCE_KM);
        assert!((0.25..0.35).contains(&full), "full moon {full} lux");
        // A quarter moon is about a tenth of the full moon, not half.
        let quarter = illuminance(90.0, MEAN_DISTANCE_KM) / full;
        assert!((0.07..0.11).contains(&quarter), "quarter ratio {quarter}");
    }

    #[test]
    fn lommel_seeliger_limits() {
        // Full disc: mu0 == mu everywhere, factor 0.5.
        assert!((mean_lommel_seeliger(0.0) - 0.5).abs() < 1e-9);
        let half = mean_lommel_seeliger(std::f64::consts::FRAC_PI_2);
        assert!(half > 0.05 && half < 0.25, "quarter shading {half}");
        assert!(mean_lommel_seeliger(std::f64::consts::PI * 0.999) < 1e-3);
    }

    #[test]
    fn full_moon_surface_brightness() {
        // Mean luminance of the full Moon is about 4000-5000 cd/m².
        let radius = (1737.4f64 / 384_400.0).asin();
        let disc = disc_radiance(0.0, illuminance(0.0, 384_400.0), radius, 128_000.0);
        let mean = disc.sunlit_scale as f64 * MEAN_ALBEDO * 0.5;
        assert!((3500.0..5500.0).contains(&mean), "full moon {mean} cd/m²");
        assert!(disc.earthshine.abs() < 1e-6);
    }
}
