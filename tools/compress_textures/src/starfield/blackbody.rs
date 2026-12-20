/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Star colour from B−V: Ballesteros (2012) temperature, Planck spectrum,
//! CIE 1931 2° colour matching (the multi-lobe Gaussian fit of Wyman, Sloan &
//! Shirley 2013, within ~1% of the tabulated functions), then XYZ → linear
//! Rec. 709 (D65, no chromatic adaptation), normalised to unit luminance.

/// Effective temperature (K) from B−V (Ballesteros 2012).
pub fn temperature_from_bv(bv: f64) -> f64 {
    4600.0 * (1.0 / (0.92 * bv + 1.7) + 1.0 / (0.92 * bv + 0.62))
}

/// Piecewise Gaussian `exp(−½((λ−μ)/σ)²)`, σ = `low` below μ, `high` above.
fn lobe(lambda: f64, mu: f64, low: f64, high: f64) -> f64 {
    let sigma = if lambda < mu { low } else { high };
    let t = (lambda - mu) / sigma;
    (-0.5 * t * t).exp()
}

/// CIE 1931 2° colour matching functions at `lambda` nm (Wyman et al. 2013).
fn cmf(lambda: f64) -> [f64; 3] {
    let x = 1.056 * lobe(lambda, 599.8, 37.9, 31.0) + 0.362 * lobe(lambda, 442.0, 16.0, 26.7)
        - 0.065 * lobe(lambda, 501.1, 20.4, 26.2);
    let y = 0.821 * lobe(lambda, 568.8, 46.9, 40.5) + 0.286 * lobe(lambda, 530.9, 16.3, 31.1);
    let z = 1.217 * lobe(lambda, 437.0, 11.8, 36.0) + 0.681 * lobe(lambda, 459.0, 26.0, 13.8);
    [x, y, z]
}

/// Planck spectral radiance shape at `lambda` nm (constant factors dropped).
fn planck(lambda_nm: f64, kelvin: f64) -> f64 {
    const C2: f64 = 1.438_776_877e-2; // m·K
    let lambda = lambda_nm * 1e-9;
    1.0 / (lambda.powi(5) * ((C2 / (lambda * kelvin)).exp() - 1.0))
}

/// Linear Rec. 709 colour of a blackbody, Rec. 709 luminance 1.
pub fn blackbody_rgb(kelvin: f64) -> [f32; 3] {
    let mut xyz = [0.0f64; 3];
    let mut lambda = 380.0;
    while lambda <= 780.0 {
        let p = planck(lambda, kelvin);
        let c = cmf(lambda);
        for i in 0..3 {
            xyz[i] += p * c[i];
        }
        lambda += 1.0;
    }
    let [x, y, z] = xyz;
    let rgb = [
        (3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z).max(0.0),
        (-0.969_266_0 * x + 1.876_010_8 * y + 0.041_556_0 * z).max(0.0),
        (0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z).max(0.0),
    ];
    let luminance = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    rgb.map(|c| (c / luminance) as f32)
}

/// Unit-luminance linear Rec. 709 colour for a star of colour index `bv`.
pub fn star_rgb(bv: f64) -> [f32; 3] {
    blackbody_rgb(temperature_from_bv(bv))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: [f32; 3]) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    #[test]
    fn ballesteros_temperatures() {
        // The Sun (B−V 0.65) comes out near 5800 K; Vega-like (0.0) ~10000 K.
        assert!((temperature_from_bv(0.65) - 5800.0).abs() < 150.0);
        assert!((temperature_from_bv(0.0) - 10125.0).abs() < 50.0);
        assert!(temperature_from_bv(1.5) < 4100.0);
    }

    #[test]
    fn colours_have_unit_luminance() {
        for bv in [-0.3, 0.0, 0.65, 1.5, 2.0] {
            assert!((luminance(star_rgb(bv)) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn solar_colour_is_near_white() {
        let [r, g, b] = star_rgb(0.65);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        assert!(min / max > 0.75, "{r} {g} {b}");
        assert!(r >= b, "slightly warm against D65");
    }

    #[test]
    fn red_giant_is_orange() {
        let [r, g, b] = star_rgb(1.5);
        assert!(r > g && g > b, "{r} {g} {b}");
        assert!(b / r < 0.5, "{r} {g} {b}");
    }

    #[test]
    fn hot_star_is_blue_white() {
        let [r, g, b] = star_rgb(-0.2);
        assert!(b > g && g > r * 0.9, "{r} {g} {b}");
        // ~13.6 kK: linear b/r ≈ 2 (sRGB-encoded that is a pale blue-white).
        assert!(r / b > 0.4, "still whitish: {r} {g} {b}");
    }

    #[test]
    fn d65_ish_blackbody_is_close_to_white() {
        // A 6500 K blackbody is near (not exactly) the D65 white point.
        let [r, g, b] = blackbody_rgb(6504.0);
        for c in [r, g, b] {
            assert!((c - 1.0).abs() < 0.12, "{r} {g} {b}");
        }
    }
}
