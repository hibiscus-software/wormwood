/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Minimal KTX 2.0 writer for block-compressed 2D textures and 2D texture
//! arrays without supercompression.
//!
//! Layout (KTX 2.0 spec §3): identifier, header, index, level index (level 0
//! first), DFD, key/value data, then the mip data with the **smallest level
//! first in the file**, each level aligned to lcm(texel block size, 4) = 16.

use std::io::{self, Write};

use crate::format::{Format, khr_df};

const IDENTIFIER: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];
/// Identifier + header (9 × u32) + index (4 × u32 + 2 × u64).
const HEADER_BYTES: usize = 12 + 9 * 4 + 4 * 4 + 2 * 8;
const LEVEL_INDEX_ENTRY_BYTES: usize = 3 * 8;
/// lcm(16-byte texel block, 4).
const LEVEL_ALIGNMENT: usize = 16;
const WRITER: &str = concat!("wormwood compress_textures ", env!("CARGO_PKG_VERSION"));

/// Basic Data Format Descriptor for a 4×4 BC format, including the leading
/// `dfdTotalSize` word.
pub fn data_format_descriptor(format: Format) -> Vec<u8> {
    let samples = format.samples();
    // Block header (8 bytes) + fixed fields (16 bytes) + 16 bytes per sample.
    let block_size = (8 + 16 + 16 * samples.len()) as u16;
    let mut dfd = Vec::with_capacity(4 + usize::from(block_size));
    dfd.extend_from_slice(&(4 + u32::from(block_size)).to_le_bytes());
    // vendorId 0 (Khronos), descriptorType 0 (basic).
    dfd.extend_from_slice(&0u32.to_le_bytes());
    // versionNumber 2 (KDFS 1.3), descriptorBlockSize.
    dfd.extend_from_slice(&2u16.to_le_bytes());
    dfd.extend_from_slice(&block_size.to_le_bytes());
    dfd.extend_from_slice(&[
        format.color_model(),
        khr_df::PRIMARIES_BT709,
        format.transfer(),
        khr_df::FLAG_ALPHA_STRAIGHT,
    ]);
    // texelBlockDimension0..3, stored minus one: 4×4×1×1.
    dfd.extend_from_slice(&[3, 3, 0, 0]);
    // bytesPlane0..7: one plane of 16-byte blocks.
    dfd.extend_from_slice(&[format.block_bytes() as u8, 0, 0, 0, 0, 0, 0, 0]);
    let (lower, upper) = format.sample_bounds();
    for &(bit_offset, bit_length, channel_type) in samples {
        dfd.extend_from_slice(&bit_offset.to_le_bytes());
        dfd.push(bit_length - 1);
        dfd.push(channel_type);
        dfd.extend_from_slice(&[0, 0, 0, 0]); // samplePosition0..3
        dfd.extend_from_slice(&lower.to_le_bytes());
        dfd.extend_from_slice(&upper.to_le_bytes());
    }
    dfd
}

/// Key/value data: a single `KTXwriter` entry, NUL-terminated, padded to 4.
fn key_value_data() -> Vec<u8> {
    let mut entry = Vec::new();
    entry.extend_from_slice(b"KTXwriter\0");
    entry.extend_from_slice(WRITER.as_bytes());
    entry.push(0);
    let mut kvd = Vec::new();
    kvd.extend_from_slice(&(entry.len() as u32).to_le_bytes());
    kvd.extend_from_slice(&entry);
    while kvd.len() % 4 != 0 {
        kvd.push(0);
    }
    kvd
}

/// Writes a KTX2 file. `levels[0]` is the full-size level; each following
/// level halves the size (minimum 1) down to 1×1. `layers` is 0 for a plain
/// texture; for an array it is the number of layers, and every level holds
/// its layers one after another, layer 0 first.
pub fn write<W: Write>(
    out: &mut W,
    format: Format,
    width: usize,
    height: usize,
    layers: usize,
    levels: &[&[u8]],
) -> io::Result<()> {
    assert!(!levels.is_empty());
    for (level, data) in levels.iter().enumerate() {
        let (w, h) = ((width >> level).max(1), (height >> level).max(1));
        assert_eq!(
            data.len(),
            format.level_bytes(w, h) * layers.max(1),
            "level {level} size"
        );
    }

    let dfd = data_format_descriptor(format);
    let kvd = key_value_data();
    let level_count = levels.len();
    let dfd_offset = HEADER_BYTES + level_count * LEVEL_INDEX_ENTRY_BYTES;
    let kvd_offset = dfd_offset + dfd.len();
    let metadata_end = kvd_offset + kvd.len();

    // Smallest level first in the file.
    let mut offsets = vec![0usize; level_count];
    let mut cursor = metadata_end;
    for level in (0..level_count).rev() {
        cursor = cursor.next_multiple_of(LEVEL_ALIGNMENT);
        offsets[level] = cursor;
        cursor += levels[level].len();
    }

    let mut header = Vec::with_capacity(metadata_end);
    header.extend_from_slice(&IDENTIFIER);
    for value in [
        format.vk_format(),
        1, // typeSize: 1 for block-compressed formats
        width as u32,
        height as u32,
        0,             // pixelDepth: 2D
        layers as u32, // layerCount: 0 when not an array
        1,             // faceCount
        level_count as u32,
        0, // supercompressionScheme: none
    ] {
        header.extend_from_slice(&value.to_le_bytes());
    }
    for value in [
        dfd_offset as u32,
        dfd.len() as u32,
        kvd_offset as u32,
        kvd.len() as u32,
    ] {
        header.extend_from_slice(&value.to_le_bytes());
    }
    // No supercompression global data.
    header.extend_from_slice(&0u64.to_le_bytes());
    header.extend_from_slice(&0u64.to_le_bytes());
    for (level, data) in levels.iter().enumerate() {
        header.extend_from_slice(&(offsets[level] as u64).to_le_bytes());
        header.extend_from_slice(&(data.len() as u64).to_le_bytes());
        // uncompressedByteLength equals byteLength without supercompression.
        header.extend_from_slice(&(data.len() as u64).to_le_bytes());
    }
    header.extend_from_slice(&dfd);
    header.extend_from_slice(&kvd);
    debug_assert_eq!(header.len(), metadata_end);
    out.write_all(&header)?;

    let mut position = metadata_end;
    for level in (0..level_count).rev() {
        let padding = offsets[level] - position;
        out.write_all(&[0u8; LEVEL_ALIGNMENT][..padding])?;
        out.write_all(levels[level])?;
        position = offsets[level] + levels[level].len();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_levels(format: Format, width: usize, height: usize) -> Vec<Vec<u8>> {
        let count = crate::filter::mip_count(width, height);
        (0..count)
            .map(|level| {
                let (w, h) = crate::filter::mip_size(width, height, level);
                vec![level as u8 + 1; format.level_bytes(w, h)]
            })
            .collect()
    }

    fn ktx2_format(format: Format) -> ktx2::Format {
        match format {
            Format::Bc7Srgb => ktx2::Format::BC7_SRGB_BLOCK,
            Format::Bc7Unorm => ktx2::Format::BC7_UNORM_BLOCK,
            Format::Bc6hUfloat => ktx2::Format::BC6H_UFLOAT_BLOCK,
            Format::Bc5Unorm => ktx2::Format::BC5_UNORM_BLOCK,
        }
    }

    #[test]
    fn dfd_matches_khronos_reference_generator() {
        for format in [
            Format::Bc7Srgb,
            Format::Bc7Unorm,
            Format::Bc6hUfloat,
            Format::Bc5Unorm,
        ] {
            let (basic, type_size) = ktx2::dfd::Basic::from_format(ktx2_format(format)).unwrap();
            assert_eq!(type_size, 1);
            let block = ktx2::dfd::Block::Basic(basic).to_vec();
            let mut expected = ((block.len() + 4) as u32).to_le_bytes().to_vec();
            expected.extend_from_slice(&block);
            assert_eq!(data_format_descriptor(format), expected, "{format:?}");
        }
    }

    #[test]
    fn layout_is_valid_and_parses() {
        let format = Format::Bc7Srgb;
        let levels = fake_levels(format, 64, 32);
        let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
        let mut file = Vec::new();
        write(&mut file, format, 64, 32, 0, &refs).unwrap();

        let reader = ktx2::Reader::new(file.as_slice()).unwrap();
        let header = reader.header();
        assert_eq!(header.format, Some(ktx2::Format::BC7_SRGB_BLOCK));
        assert_eq!(header.type_size, 1);
        assert_eq!((header.pixel_width, header.pixel_height), (64, 32));
        assert_eq!(header.pixel_depth, 0);
        assert_eq!(header.layer_count, 0);
        assert_eq!(header.face_count, 1);
        assert_eq!(header.level_count, 7);
        assert_eq!(header.supercompression_scheme, None);
        assert_eq!(
            reader.writer(),
            Some(concat!(
                "wormwood compress_textures ",
                env!("CARGO_PKG_VERSION"),
                "\0"
            ))
        );
        assert_eq!(
            reader.transfer_function(),
            Some(ktx2::TransferFunction::SRGB)
        );
        assert_eq!(reader.color_model(), Some(ktx2::ColorModel::BC7));

        let parsed: Vec<_> = reader.levels().collect();
        assert_eq!(parsed.len(), levels.len());
        for (parsed, original) in parsed.iter().zip(&levels) {
            assert_eq!(parsed.data, original.as_slice());
            assert_eq!(parsed.uncompressed_byte_length, original.len() as u64);
        }

        // Offsets: 16-byte aligned, smallest level first, data ends the file.
        let mut previous_offset = u64::MAX;
        for level in 0..levels.len() {
            let entry = &file[80 + level * 24..][..8];
            let offset = u64::from_le_bytes(entry.try_into().unwrap());
            assert_eq!(offset % 16, 0, "level {level}");
            assert!(
                offset < previous_offset,
                "level {level} not before level {}",
                level - 1
            );
            previous_offset = offset;
        }
        let level0_offset = u64::from_le_bytes(file[80..88].try_into().unwrap()) as usize;
        assert_eq!(level0_offset + levels[0].len(), file.len());
    }
}
