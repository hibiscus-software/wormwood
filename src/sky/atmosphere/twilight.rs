/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Low-sun and twilight correction for the engine atmosphere.
//!
//! Bevy's sky (Hillaire 2020) matches reality with the sun high (measured
//! ground illuminance 0.96–1.03 × the clear-sky table from 30° up) but is too
//! bright with the sun low and far too bright once it has set: its
//! multiple-scattering term spreads light from the still-sunlit upper
//! atmosphere as if it were unshadowed. Measured: 1.5× at 10°, 2.5× at the
//! horizon, 7× at −2°, 17× at −6° and up to 50× at −12°.
//!
//! The fix scales a sun or moon light's illuminance by the measured
//! `table / rendered` ratio, so sky and ground come out at real levels
//! together (below the horizon the light only feeds the atmosphere; above it,
//! direct and sky light scale alike). Measured with `WORMWOOD_CAPTURE` on a
//! grey ground (albedo 0.18, E = π L / ρ), tone mapping off, moon and stars
//! off; above the horizon as the geometric mean of morning and evening, which
//! cancels the slope of the patch. See docs/decisions/0005-sky.md.

/// (altitude in degrees, illuminance factor), measured.
const CORRECTION: [(f32, f32); 15] = [
    (-15.8, 0.045),
    (-14.0, 0.048),
    (-12.0, 0.020),
    (-10.0, 0.026),
    (-8.0, 0.027),
    (-6.0, 0.060),
    (-4.0, 0.076),
    (-2.0, 0.140),
    (0.0, 0.402),
    (2.0, 0.460),
    (5.0, 0.562),
    (10.0, 0.684),
    (15.0, 0.814),
    (20.0, 0.874),
    (30.0, 1.0),
];

/// Factor on a sun or moon light's illuminance at `altitude` (radians):
/// interpolated in log space, 1 from 30° up.
pub fn correction(altitude: f32) -> f32 {
    let degrees = altitude.to_degrees();
    let (first, last) = (CORRECTION[0], CORRECTION[CORRECTION.len() - 1]);
    if degrees >= last.0 {
        return last.1;
    }
    if degrees <= first.0 {
        return first.1;
    }
    let i = CORRECTION.partition_point(|&(a, _)| a <= degrees);
    let ((a0, k0), (a1, k1)) = (CORRECTION[i - 1], CORRECTION[i]);
    let t = (degrees - a0) / (a1 - a0);
    (k0.ln() + (k1.ln() - k0.ln()) * t).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_by_day_and_continuous_below() {
        assert_eq!(correction(30f32.to_radians()), 1.0);
        assert_eq!(correction(90f32.to_radians()), 1.0);
        let mut previous = correction(30f32.to_radians());
        let mut degrees = 30.0f32;
        while degrees > -30.0 {
            degrees -= 0.01;
            let k = correction(degrees.to_radians());
            assert!(k > 0.0 && k <= 1.0);
            assert!((k.ln() - previous.ln()).abs() < 0.02, "step at {degrees}°");
            previous = k;
        }
    }
}
