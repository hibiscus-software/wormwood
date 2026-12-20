/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! sRGB transfer functions (IEC 61966-2-1). All filtering happens on the
//! linear side of these.

use serde::Deserialize;

/// How a source file's sample values are encoded.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    /// sRGB-encoded (most 8/16-bit colour images).
    Srgb,
    /// Already linear (EXR, data maps).
    Linear,
}

/// sRGB-encoded value in [0, 1] to linear light.
pub fn srgb_to_linear(encoded: f32) -> f32 {
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light to sRGB-encoded, clamped to [0, 1].
pub fn linear_to_srgb(linear: f32) -> f32 {
    let linear = if linear.is_nan() {
        0.0
    } else {
        linear.clamp(0.0, 1.0)
    };
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// Linear light to an 8-bit sRGB code value (round to nearest).
pub fn linear_to_srgb_u8(linear: f32) -> u8 {
    (linear_to_srgb(linear) * 255.0 + 0.5) as u8
}

/// Decode table for 16-bit code values: `table[code]` is linear light.
pub fn decode_table_u16(transfer: Transfer) -> Vec<f32> {
    (0..=u16::MAX)
        .map(|code| {
            let value = f32::from(code) / 65535.0;
            match transfer {
                Transfer::Srgb => srgb_to_linear(value),
                Transfer::Linear => value,
            }
        })
        .collect()
}

/// Decode table for 8-bit code values: `table[code]` is linear light.
pub fn decode_table_u8(transfer: Transfer) -> Vec<f32> {
    (0..=u8::MAX)
        .map(|code| {
            let value = f32::from(code) / 255.0;
            match transfer {
                Transfer::Srgb => srgb_to_linear(value),
                Transfer::Linear => value,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_8_bit_code_round_trips() {
        let table = decode_table_u8(Transfer::Srgb);
        for code in 0..=255u8 {
            assert_eq!(linear_to_srgb_u8(table[usize::from(code)]), code);
        }
    }

    #[test]
    fn known_points() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        // Mid-grey in linear light encodes to ~0.7354.
        assert!((linear_to_srgb(0.5) - 0.735_356).abs() < 1e-4);
        // 18% grey encodes to ~0.4613.
        assert!((linear_to_srgb(0.18) - 0.461_356).abs() < 1e-4);
        // Out-of-range input clamps.
        assert_eq!(linear_to_srgb(-1.0), 0.0);
        assert!((linear_to_srgb(4.0) - 1.0).abs() < 1e-6);
        assert_eq!(linear_to_srgb(f32::NAN), 0.0);
    }

    #[test]
    fn continuous_round_trip_and_monotonic() {
        let table = decode_table_u16(Transfer::Srgb);
        let mut previous = -1.0;
        for (code, &linear) in table.iter().enumerate() {
            assert!(linear > previous, "not monotonic at {code}");
            previous = linear;
            let encoded = code as f32 / 65535.0;
            assert!((linear_to_srgb(linear) - encoded).abs() < 2e-6);
        }
    }

    #[test]
    fn linear_tables_are_identity() {
        let table = decode_table_u16(Transfer::Linear);
        assert_eq!(table[0], 0.0);
        assert_eq!(table[65535], 1.0);
        assert!((table[32768] - 32768.0 / 65535.0).abs() < 1e-7);
    }
}
