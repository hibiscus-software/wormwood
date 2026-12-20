/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Twilight correction for the engine atmosphere.
//!
//! Bevy's sky (Hillaire 2020) matches reality by day (measured ground
//! illuminance at 60° sun: 0.99 × the clear-sky table) but is far too bright
//! once the sun has set: its multiple-scattering term spreads light from the
//! still-sunlit upper atmosphere as if it were unshadowed, so the ground and
//! sky come out 7× too bright at −2°, 17× at −6° and up to 50× at −12°.
//!
//! Below the horizon a light no longer reaches the ground directly, so its
//! illuminance only feeds the atmosphere. Scaling it by the measured
//! `table / rendered` ratio brings twilight back to real levels without
//! touching anything the sun lights directly. Measured with
//! `WORMWOOD_CAPTURE` on a grey ground (albedo 0.18, E = π L / ρ), tone
//! mapping off, moon and stars off; see docs/decisions/0005-sky.md.

/// (altitude in degrees, illuminance factor), measured.
const CORRECTION: [(f32, f32); 10] = [
    (-15.8, 0.045),
    (-14.0, 0.048),
    (-12.0, 0.020),
    (-10.0, 0.026),
    (-8.0, 0.027),
    (-6.0, 0.060),
    (-4.0, 0.076),
    (-2.0, 0.140),
    (-1.0, 0.374),
    (0.0, 1.0),
];

/// Factor on a sun or moon light's illuminance at `altitude` (radians).
/// 1 above the horizon; interpolated in log space below it.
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
    fn identity_above_horizon_and_continuous_below() {
        assert_eq!(correction(0.5), 1.0);
        assert_eq!(correction(0.0), 1.0);
        let mut previous = correction(0.0);
        let mut degrees = 0.0f32;
        while degrees > -30.0 {
            degrees -= 0.01;
            let k = correction(degrees.to_radians());
            assert!(k > 0.0 && k <= 1.0);
            assert!((k.ln() - previous.ln()).abs() < 0.02, "step at {degrees}°");
            previous = k;
        }
    }
}
