/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Output block formats and their KTX2 / Khronos Data Format identifiers.

use serde::Deserialize;

/// GPU block-compressed output format.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// BC7, sRGB-encoded colour (`VK_FORMAT_BC7_SRGB_BLOCK`). Opaque unless
    /// the job keeps `alpha`.
    Bc7Srgb,
    /// BC7, linear data in R, G, B (`VK_FORMAT_BC7_UNORM_BLOCK`). Used for
    /// packed material maps (roughness, occlusion, height). Opaque.
    Bc7Unorm,
    /// BC6H, unsigned half-float HDR (`VK_FORMAT_BC6H_UFLOAT_BLOCK`).
    Bc6hUfloat,
    /// BC5, two linear UNORM channels (`VK_FORMAT_BC5_UNORM_BLOCK`). Used for
    /// tangent-space normal maps (X in R, Y in G).
    Bc5Unorm,
}

/// `KHR_DF_*` values from the Khronos Data Format Specification 1.3.
pub mod khr_df {
    pub const MODEL_BC5: u8 = 132;
    pub const MODEL_BC6H: u8 = 133;
    pub const MODEL_BC7: u8 = 134;
    pub const PRIMARIES_BT709: u8 = 1;
    pub const TRANSFER_LINEAR: u8 = 1;
    pub const TRANSFER_SRGB: u8 = 2;
    pub const FLAG_ALPHA_STRAIGHT: u8 = 0;
    /// Channel 0 of BC6H and BC7 is "COLOR".
    pub const CHANNEL_BC_COLOR: u8 = 0;
    pub const CHANNEL_BC5_RED: u8 = 0;
    pub const CHANNEL_BC5_GREEN: u8 = 1;
    /// Upper nibble of the channel-type byte.
    pub const SAMPLE_DATATYPE_FLOAT: u8 = 0x80;
}

impl Format {
    /// `VkFormat` value written to the KTX2 header.
    pub fn vk_format(self) -> u32 {
        match self {
            Format::Bc5Unorm => 141,
            Format::Bc6hUfloat => 143,
            Format::Bc7Unorm => 145,
            Format::Bc7Srgb => 146,
        }
    }

    /// Bytes per 4×4 block.
    pub fn block_bytes(self) -> usize {
        16
    }

    /// Byte size of one `width × height` level.
    pub fn level_bytes(self, width: usize, height: usize) -> usize {
        width.div_ceil(4) * height.div_ceil(4) * self.block_bytes()
    }

    pub fn color_model(self) -> u8 {
        match self {
            Format::Bc5Unorm => khr_df::MODEL_BC5,
            Format::Bc6hUfloat => khr_df::MODEL_BC6H,
            Format::Bc7Srgb | Format::Bc7Unorm => khr_df::MODEL_BC7,
        }
    }

    pub fn transfer(self) -> u8 {
        match self {
            Format::Bc5Unorm | Format::Bc6hUfloat | Format::Bc7Unorm => khr_df::TRANSFER_LINEAR,
            Format::Bc7Srgb => khr_df::TRANSFER_SRGB,
        }
    }

    /// DFD samples as `(bitOffset, bitLength, channel type byte)`; the
    /// channel type byte is the channel id plus qualifier bits.
    pub fn samples(self) -> &'static [(u16, u8, u8)] {
        match self {
            // Unsigned float: FLOAT qualifier, not SIGNED.
            Format::Bc6hUfloat => &[(
                0,
                128,
                khr_df::CHANNEL_BC_COLOR | khr_df::SAMPLE_DATATYPE_FLOAT,
            )],
            Format::Bc7Srgb | Format::Bc7Unorm => &[(0, 128, khr_df::CHANNEL_BC_COLOR)],
            // Two 64-bit BC4-style halves: red, then green.
            Format::Bc5Unorm => &[
                (0, 64, khr_df::CHANNEL_BC5_RED),
                (64, 64, khr_df::CHANNEL_BC5_GREEN),
            ],
        }
    }

    /// `(sampleLower, sampleUpper)`. Floats store IEEE bit patterns: 0.0 and
    /// 1.0 for unsigned float; UNORM covers the full 32-bit range.
    pub fn sample_bounds(self) -> (u32, u32) {
        match self {
            Format::Bc6hUfloat => (0.0f32.to_bits(), 1.0f32.to_bits()),
            Format::Bc5Unorm | Format::Bc7Srgb | Format::Bc7Unorm => (0, u32::MAX),
        }
    }
}
