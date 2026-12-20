/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Streaming OpenEXR reader. The 65536 × 32768 star map is ~17 GB as f32 RGB,
//! so it is read block by block (16 scan lines per ZIP block) and resampled
//! on the fly. Blocks are decompressed in parallel and may arrive out of
//! order, which the accumulating resampler does not mind.

use std::{fs::File, io::BufReader, path::Path};

use exr::{
    block::{self, reader::ChunksReader},
    prelude::{SampleType, f16},
};
use rayon::prelude::*;

use super::{HdrStats, Progress};
use crate::filter::{AreaResampler, LinearImage};

/// Largest finite half-float. Infinite samples are clamped to this.
const F16_MAX: f32 = 65504.0;

fn open(path: &Path) -> Result<block::reader::Reader<BufReader<File>>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    block::read(BufReader::with_capacity(1 << 20, file), true)
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn dimensions(path: &Path) -> Result<(usize, usize), String> {
    let reader = open(path)?;
    let header = reader
        .headers()
        .first()
        .ok_or_else(|| format!("{}: no layers", path.display()))?;
    Ok((header.layer_size.x(), header.layer_size.y()))
}

/// Radiance sanitised for filtering: NaN and negatives to 0, inf to f16 max.
fn sanitize(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, F16_MAX)
    }
}

pub fn load(path: &Path, width: usize, height: usize) -> Result<LinearImage, String> {
    load_with_stats(path, width, height).map(|(image, _)| image)
}

/// Streams the EXR, resampling it, and collects full-resolution statistics.
pub fn load_with_stats(
    path: &Path,
    width: usize,
    height: usize,
) -> Result<(LinearImage, HdrStats), String> {
    let reader = open(path)?;
    let header = reader
        .headers()
        .first()
        .ok_or_else(|| format!("{}: no layers", path.display()))?;
    if header.deep {
        return Err(format!("{}: deep data is not supported", path.display()));
    }
    let (src_w, src_h) = (header.layer_size.x(), header.layer_size.y());

    // Channel index -> RGB slot. Channels are stored sorted by name (B, G, R).
    let mut slots = Vec::new();
    for channel in &header.channels.list {
        let slot = ["R", "G", "B"]
            .iter()
            .position(|name| channel.name == **name);
        if slot.is_some() && channel.sample_type == SampleType::U32 {
            return Err(format!(
                "{}: u32 colour channels are not supported",
                path.display()
            ));
        }
        slots.push(slot);
    }
    for (slot, name) in ["R", "G", "B"].iter().enumerate() {
        if !slots.contains(&Some(slot)) {
            return Err(format!("{}: no {name} channel", path.display()));
        }
    }
    let sample_types: Vec<SampleType> =
        header.channels.list.iter().map(|c| c.sample_type).collect();
    println!(
        "    streaming {src_w}x{src_h} {:?} -> {width}x{height}",
        header.compression
    );

    let mut resampler = AreaResampler::new(src_w, src_h, width, height, 3);
    let mut stats = HdrStats::new();
    let mut progress = Progress::new(src_h);
    let channel_count = slots.len();

    let chunks = reader
        .filter_chunks(true, |meta, tile, block| {
            block.layer == 0 && !meta.headers[0].deep && tile.is_largest_resolution_level()
        })
        .map_err(|e| format!("{}: {e}", path.display()))?;

    chunks
        .decompress_parallel(true, |meta, block| {
            let first_row = block.index.pixel_position.y();
            let rows = block.index.pixel_size.y();
            let block_x = block.index.pixel_position.x();
            let block_w = block.index.pixel_size.x();
            debug_assert_eq!((block_x, block_w), (0, src_w), "scan-line blocks expected");

            // Index the block's lines by (row, channel).
            let mut lines = vec![None; rows * channel_count];
            for line in block.lines(&meta.headers[0].channels) {
                let y = line.location.position.y() - first_row;
                lines[y * channel_count + line.location.channel] = Some(line);
            }

            let mut data = vec![0.0f32; rows * src_w * 3];
            data.par_chunks_mut(src_w * 3)
                .enumerate()
                .for_each(|(y, row)| {
                    let mut halfs = Vec::new();
                    let mut floats = Vec::new();
                    for (channel, slot) in slots.iter().enumerate() {
                        let (Some(slot), Some(line)) = (slot, lines[y * channel_count + channel])
                        else {
                            continue;
                        };
                        let x0 = line.location.position.x();
                        let count = line.location.sample_count;
                        match sample_types[channel] {
                            SampleType::F16 => {
                                halfs.resize(count, f16::ZERO);
                                line.read_samples_into_slice(&mut halfs)
                                    .expect("line size matches its sample count");
                                for (i, v) in halfs.iter().enumerate() {
                                    row[(x0 + i) * 3 + slot] = sanitize(v.to_f32());
                                }
                            }
                            SampleType::F32 => {
                                floats.resize(count, 0.0f32);
                                line.read_samples_into_slice(&mut floats)
                                    .expect("line size matches its sample count");
                                for (i, v) in floats.iter().enumerate() {
                                    row[(x0 + i) * 3 + slot] = sanitize(*v);
                                }
                            }
                            SampleType::U32 => unreachable!("rejected above"),
                        }
                    }
                });
            stats.observe(&data);
            resampler.push_rows(first_row, &data);
            progress.advance(rows);
            Ok(())
        })
        .map_err(|e| format!("{}: {e}", path.display()))?;

    Ok((resampler.finish()?, stats))
}

#[cfg(test)]
mod tests {
    use exr::prelude::*;

    use super::*;

    #[test]
    fn streams_zip_blocks_and_preserves_energy() {
        let dir = std::env::temp_dir().join("compress_textures_exr_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("stars.exr");
        let (w, h) = (128usize, 64usize);
        // Sparse bright "stars" on a dim background, in half precision.
        let value = |x: usize, y: usize, c: usize| -> f32 {
            if (x * 7 + y * 13 + c).is_multiple_of(37) {
                1000.0
            } else {
                0.01 * (c + 1) as f32
            }
        };
        let channels = SpecificChannels::rgb(|Vec2(x, y)| {
            (
                f16::from_f32(value(x, y, 0)),
                f16::from_f32(value(x, y, 1)),
                f16::from_f32(value(x, y, 2)),
            )
        });
        let encoding = Encoding {
            compression: Compression::ZIP16,
            blocks: Blocks::ScanLines,
            line_order: LineOrder::Increasing,
        };
        let layer = Layer::new((w, h), LayerAttributes::default(), encoding, channels);
        Image::from_layer(layer).write().to_file(&path).unwrap();

        assert_eq!(dimensions(&path).unwrap(), (w, h));
        let (out, stats) = load_with_stats(&path, 32, 16).unwrap();
        let peaks = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| (0..3).any(|c| value(x, y, c) == 1000.0))
            .count() as u64;
        assert_eq!(stats.max_channel, [1000.0; 3]);
        assert_eq!(stats.texels, (w * h) as u64);
        assert_eq!(stats.texels_at_max, peaks);
        assert_eq!(stats.texels_at_or_above_one, peaks);
        assert_eq!(stats.histogram.iter().sum::<u64>(), (w * h) as u64);
        for c in 0..3 {
            let mut src_sum = 0.0f64;
            for y in 0..h {
                for x in 0..w {
                    src_sum += f64::from(f16::from_f32(value(x, y, c)).to_f32());
                }
            }
            let dst_sum: f64 = out
                .data
                .iter()
                .skip(c)
                .step_by(3)
                .map(|&v| f64::from(v))
                .sum();
            let src_mean = src_sum / (w * h) as f64;
            let dst_mean = dst_sum / (32 * 16) as f64;
            assert!(
                (src_mean - dst_mean).abs() / src_mean < 1e-5,
                "{c}: {src_mean} vs {dst_mean}"
            );
        }
        // Exact 4×4 averages.
        let mut expected = 0.0f32;
        for y in 0..4 {
            for x in 0..4 {
                expected += f16::from_f32(value(x, y, 0)).to_f32();
            }
        }
        assert!((out.data[0] - expected / 16.0).abs() < 1e-3);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn sanitize_clamps() {
        assert_eq!(sanitize(f32::NAN), 0.0);
        assert_eq!(sanitize(-3.0), 0.0);
        assert_eq!(sanitize(f32::INFINITY), F16_MAX);
        assert_eq!(sanitize(2.5), 2.5);
    }
}
