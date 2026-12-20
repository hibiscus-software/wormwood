/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Photometric calibration of the engine atmosphere against the clear-sky
//! illuminance table the exposure meters with.
//!
//! Bevy's sky (Hillaire 2020) does not shadow its multiple-scattering term
//! by the planet, so twilight comes out too bright for the sun's altitude,
//! and with the hazy medium (optical depth 0.2) it puts too little light on
//! the ground at low sun: about 0.2 of the table from 0° to 5°, 0.8 at 30°,
//! 0.92 at 60°. A real haze of that depth costs only a few per cent at noon
//! (most aerosol scattering is forward and still reaches the ground), so the
//! difference is the engine's, and the camera, which meters the table, would
//! underexpose by up to two stops at sunrise.
//!
//! The fix scales a sun or moon light's illuminance by the measured
//! `table / rendered` ratio, so sky and ground come out at the table's level
//! together (below the horizon the light only feeds the atmosphere; above
//! it, direct and sky light scale alike). Measured with `WORMWOOD_CALIBRATE`
//! (`debug::calibrate`): a horizontal grey card (albedo 0.18, Lambertian to
//! within 4% from above, no shadows), tone mapping off, moon, airglow floor
//! and fog off, morning and evening averaged (they agree within 1%).
//!
//! Below −16° the engine sky collapses about tenfold per degree as Earth's
//! shadow covers the whole 100 km shell; the factor is held at its −16°
//! value there, where the airglow floor (1 mlx) dominates anyway. The table
//! belongs to Bevy 0.20's atmosphere and this medium: re-measure if either
//! changes. See docs/decisions/0002b-fog.md.

/// (altitude in degrees, illuminance factor), measured. Between −13° and
/// −12° the engine sky bends sharply (+24% at −12.5°); a point there would
/// make the light jump 0.3 stops per game minute, so that 0.3-stop error at
/// about 0.01 lux is accepted.
#[expect(clippy::approx_constant, reason = "measured factors, not constants")]
const CORRECTION: [(f32, f32); 32] = [
    (-16.0, 0.580),
    (-15.0, 0.451),
    (-14.0, 0.435),
    (-13.0, 0.341),
    (-12.0, 0.128),
    (-11.0, 0.168),
    (-10.0, 0.267),
    (-9.0, 0.215),
    (-8.0, 0.206),
    (-7.0, 0.318),
    (-6.0, 0.536),
    (-5.0, 0.381),
    (-4.5, 0.371),
    (-4.0, 0.423),
    (-3.0, 0.629),
    (-2.0, 1.054),
    (-1.0, 1.009),
    (0.0, 1.668),
    (1.0, 1.968),
    (2.0, 2.425),
    (3.5, 2.242),
    (5.0, 2.152),
    (7.5, 1.645),
    (10.0, 1.545),
    (12.5, 1.409),
    (15.0, 1.402),
    (20.0, 1.294),
    (25.0, 1.209),
    (30.0, 1.220),
    (40.0, 1.146),
    (50.0, 1.125),
    (60.0, 1.082),
];

/// Factor on a sun or moon light's illuminance at `altitude` (radians),
/// interpolated in log space and held constant outside the table.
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
    fn bounded_and_continuous() {
        let mut previous = correction(90f32.to_radians());
        let mut degrees = 90.0f32;
        while degrees > -30.0 {
            degrees -= 0.01;
            let k = correction(degrees.to_radians());
            assert!(k > 0.1 && k < 3.0, "factor {k} at {degrees}°");
            assert!((k.ln() - previous.ln()).abs() < 0.02, "step at {degrees}°");
            previous = k;
        }
    }
}
