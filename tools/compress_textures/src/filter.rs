/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Area (box) resampling of linear images (RGB colour or one-channel height).
//!
//! Every output pixel is the exact area-weighted mean of the source pixels it
//! covers, so the mean of the image (and, for HDR, the total radiance per solid
//! angle) is preserved at any ratio, integer or not.

use rayon::prelude::*;

/// A linear image, `f32` per channel, interleaved, rows top to bottom.
/// Colour is linear-light RGB (3 channels); height maps have 1 channel.
#[derive(Clone, Debug)]
pub struct LinearImage {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    /// `width * height * channels` values.
    pub data: Vec<f32>,
}

impl LinearImage {
    pub fn row(&self, y: usize) -> &[f32] {
        let stride = self.width * self.channels;
        &self.data[y * stride..][..stride]
    }

    /// Clamped RGB fetch (used to pad partial 4×4 blocks).
    pub fn pixel_clamped(&self, x: usize, y: usize) -> [f32; 3] {
        debug_assert_eq!(self.channels, 3);
        let x = x.min(self.width - 1);
        let y = y.min(self.height - 1);
        let i = (y * self.width + x) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
}

/// Area weights mapping `src_len` samples onto `dst_len` samples along one
/// axis. For destination sample `d`, `weights(d)` lists `(source index,
/// weight)` pairs whose weights sum to 1.
#[derive(Debug)]
struct Taps {
    first: Vec<usize>,
    offsets: Vec<usize>,
    weights: Vec<f32>,
}

impl Taps {
    fn new(src_len: usize, dst_len: usize) -> Self {
        assert!(src_len > 0 && dst_len > 0);
        let scale = src_len as f64 / dst_len as f64;
        let mut first = Vec::with_capacity(dst_len);
        let mut offsets = Vec::with_capacity(dst_len + 1);
        let mut weights = Vec::new();
        offsets.push(0);
        for d in 0..dst_len {
            let lo = d as f64 * scale;
            let hi = ((d + 1) as f64 * scale).min(src_len as f64);
            let start = (lo.floor() as usize).min(src_len - 1);
            let end = (hi.ceil() as usize).clamp(start + 1, src_len);
            let mut raw: Vec<f64> = (start..end)
                .map(|s| (hi.min((s + 1) as f64) - lo.max(s as f64)).max(0.0))
                .collect();
            // Drop slivers created by rounding at the interval ends.
            let mut start = start;
            while raw.len() > 1 && raw[0] < 1e-9 {
                raw.remove(0);
                start += 1;
            }
            while raw.len() > 1 && raw[raw.len() - 1] < 1e-9 {
                raw.pop();
            }
            let total: f64 = raw.iter().sum();
            first.push(start);
            weights.extend(raw.iter().map(|w| (w / total) as f32));
            offsets.push(weights.len());
        }
        Self {
            first,
            offsets,
            weights,
        }
    }

    fn weights(&self, d: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
        let start = self.first[d];
        self.weights[self.offsets[d]..self.offsets[d + 1]]
            .iter()
            .enumerate()
            .map(move |(i, &w)| (start + i, w))
    }

    /// Resamples one interleaved row of `channels`-channel pixels into `dst`.
    fn apply(&self, src: &[f32], dst: &mut [f32], channels: usize) {
        match channels {
            1 => {
                for (d, out) in dst.iter_mut().enumerate() {
                    *out = self.weights(d).map(|(s, w)| w * src[s]).sum();
                }
            }
            3 => {
                for (d, out) in dst.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let mut acc = [0.0f32; 3];
                    for (s, w) in self.weights(d) {
                        let p = &src[s * 3..s * 3 + 3];
                        acc[0] += w * p[0];
                        acc[1] += w * p[1];
                        acc[2] += w * p[2];
                    }
                    out.copy_from_slice(&acc);
                }
            }
            _ => {
                for (d, out) in dst.chunks_exact_mut(channels).enumerate() {
                    out.fill(0.0);
                    for (s, w) in self.weights(d) {
                        for (o, v) in out.iter_mut().zip(&src[s * channels..][..channels]) {
                            *o += w * v;
                        }
                    }
                }
            }
        }
    }
}

/// Streaming area resampler: source rows are pushed in any order (EXR blocks
/// arrive out of order from the parallel decompressor) and accumulated into
/// the destination, so the source never has to be held in memory.
pub struct AreaResampler {
    src_width: usize,
    src_height: usize,
    dst_width: usize,
    dst_height: usize,
    channels: usize,
    columns: Taps,
    /// For each source row, the destination rows it contributes to.
    row_targets: Vec<Vec<(usize, f32)>>,
    out: Vec<f32>,
    rows_pushed: usize,
}

impl AreaResampler {
    pub fn new(
        src_width: usize,
        src_height: usize,
        dst_width: usize,
        dst_height: usize,
        channels: usize,
    ) -> Self {
        let rows = Taps::new(src_height, dst_height);
        let mut row_targets = vec![Vec::new(); src_height];
        for d in 0..dst_height {
            for (s, w) in rows.weights(d) {
                row_targets[s].push((d, w));
            }
        }
        Self {
            src_width,
            src_height,
            dst_width,
            dst_height,
            channels,
            columns: Taps::new(src_width, dst_width),
            row_targets,
            out: vec![0.0; dst_width * dst_height * channels],
            rows_pushed: 0,
        }
    }

    /// Adds `rows.len() / (src_width * channels)` consecutive source rows
    /// starting at `first_row`. Horizontal filtering runs in parallel.
    pub fn push_rows(&mut self, first_row: usize, rows: &[f32]) {
        let channels = self.channels;
        let src_stride = self.src_width * channels;
        let dst_stride = self.dst_width * channels;
        assert_eq!(rows.len() % src_stride, 0);
        let count = rows.len() / src_stride;
        assert!(first_row + count <= self.src_height);

        let mut filtered = vec![0.0f32; count * dst_stride];
        let columns = &self.columns;
        filtered
            .par_chunks_mut(dst_stride)
            .zip(rows.par_chunks(src_stride))
            .for_each(|(dst, src)| columns.apply(src, dst, channels));

        for (i, row) in filtered.chunks_exact(dst_stride).enumerate() {
            for &(d, w) in &self.row_targets[first_row + i] {
                let out = &mut self.out[d * dst_stride..][..dst_stride];
                for (o, v) in out.iter_mut().zip(row) {
                    *o += w * v;
                }
            }
        }
        self.rows_pushed += count;
    }

    pub fn finish(self) -> Result<LinearImage, String> {
        if self.rows_pushed != self.src_height {
            return Err(format!(
                "resampler received {} of {} source rows",
                self.rows_pushed, self.src_height
            ));
        }
        Ok(LinearImage {
            width: self.dst_width,
            height: self.dst_height,
            channels: self.channels,
            data: self.out,
        })
    }
}

/// In-memory area resample, parallel over destination rows.
pub fn resample(src: &LinearImage, width: usize, height: usize) -> LinearImage {
    let columns = Taps::new(src.width, width);
    let rows = Taps::new(src.height, height);
    let stride = width * src.channels;
    let mut data = vec![0.0f32; stride * height];
    data.par_chunks_mut(stride)
        .enumerate()
        .for_each(|(d, out)| {
            let mut filtered = vec![0.0f32; stride];
            for (s, w) in rows.weights(d) {
                columns.apply(src.row(s), &mut filtered, src.channels);
                for (o, v) in out.iter_mut().zip(&filtered) {
                    *o += w * v;
                }
            }
        });
    LinearImage {
        width,
        height,
        channels: src.channels,
        data,
    }
}

/// Size of mip level `level` of a `width × height` texture.
pub fn mip_size(width: usize, height: usize, level: usize) -> (usize, usize) {
    ((width >> level).max(1), (height >> level).max(1))
}

/// Number of levels in a full chain down to 1×1.
pub fn mip_count(width: usize, height: usize) -> usize {
    (usize::BITS - width.max(height).leading_zeros()) as usize
}

/// Full mip chain, level 0 first. Each level is area-filtered from the
/// previous one in linear light.
pub fn mip_chain(base: LinearImage) -> Vec<LinearImage> {
    let count = mip_count(base.width, base.height);
    let (width, height) = (base.width, base.height);
    let mut levels = Vec::with_capacity(count);
    levels.push(base);
    for level in 1..count {
        let (w, h) = mip_size(width, height, level);
        let next = resample(&levels[level - 1], w, h);
        levels.push(next);
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic pseudo-random HDR test image (xorshift).
    pub(crate) fn noise_image(width: usize, height: usize, seed: u32) -> LinearImage {
        let mut state = seed.max(1);
        let data = (0..width * height * 3)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                // Mostly dim with occasional bright "stars".
                let u = state as f32 / u32::MAX as f32;
                if u > 0.98 { u * 5000.0 } else { u }
            })
            .collect();
        LinearImage {
            width,
            height,
            channels: 3,
            data,
        }
    }

    fn channel_means(image: &LinearImage) -> [f64; 3] {
        let mut sum = [0.0f64; 3];
        for p in image.data.as_chunks::<3>().0 {
            for c in 0..3 {
                sum[c] += f64::from(p[c]);
            }
        }
        let n = (image.width * image.height) as f64;
        sum.map(|s| s / n)
    }

    fn assert_means_close(a: [f64; 3], b: [f64; 3]) {
        for c in 0..3 {
            let rel = (a[c] - b[c]).abs() / a[c].abs().max(1e-12);
            assert!(rel < 1e-5, "channel {c}: {} vs {} (rel {rel})", a[c], b[c]);
        }
    }

    #[test]
    fn weights_sum_to_one_and_cover_source_evenly() {
        for (src, dst) in [(27360, 16384), (37, 16), (65536, 16384), (5, 2), (3, 7)] {
            let taps = Taps::new(src, dst);
            let mut coverage = vec![0.0f64; src];
            for d in 0..dst {
                let total: f32 = taps.weights(d).map(|(_, w)| w).sum();
                assert!((total - 1.0).abs() < 1e-5, "{src}->{dst} dst {d}: {total}");
                for (s, w) in taps.weights(d) {
                    coverage[s] += f64::from(w);
                }
            }
            if src >= dst {
                // Each source sample contributes dst/src in total: energy is
                // neither created nor lost.
                let expected = dst as f64 / src as f64;
                for (s, c) in coverage.iter().enumerate() {
                    assert!((c - expected).abs() < 1e-5, "{src}->{dst} src {s}: {c}");
                }
            }
        }
    }

    #[test]
    fn box_filter_preserves_energy_at_non_integer_ratio() {
        let src = noise_image(37, 23, 7);
        let dst = resample(&src, 16, 8);
        assert_means_close(channel_means(&src), channel_means(&dst));
    }

    #[test]
    fn exact_2x_is_plain_average() {
        let src = noise_image(4, 2, 3);
        let dst = resample(&src, 2, 1);
        for x in 0..2 {
            for c in 0..3 {
                let mut sum = 0.0;
                for (sx, sy) in [(2 * x, 0), (2 * x + 1, 0), (2 * x, 1), (2 * x + 1, 1)] {
                    sum += src.pixel_clamped(sx, sy)[c];
                }
                let got = dst.pixel_clamped(x, 0)[c];
                assert!((got - sum / 4.0).abs() <= 1e-4 * got.abs().max(1.0));
            }
        }
    }

    #[test]
    fn constant_image_stays_constant() {
        let src = LinearImage {
            width: 27,
            height: 13,
            channels: 3,
            data: [0.25f32, 0.5, 1.0].repeat(27 * 13),
        };
        let dst = resample(&src, 8, 4);
        for p in dst.data.as_chunks::<3>().0 {
            assert!((p[0] - 0.25).abs() < 1e-6);
            assert!((p[1] - 0.5).abs() < 1e-6);
            assert!((p[2] - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn streaming_out_of_order_matches_in_memory() {
        let src = noise_image(53, 29, 11);
        let expected = resample(&src, 20, 10);

        let mut stream = AreaResampler::new(53, 29, 20, 10, 3);
        let stride = 53 * 3;
        // Blocks of 4 rows, pushed back to front.
        let blocks: Vec<usize> = (0..29).step_by(4).collect();
        for &y in blocks.iter().rev() {
            let rows = 4.min(29 - y);
            stream.push_rows(y, &src.data[y * stride..(y + rows) * stride]);
        }
        let got = stream.finish().unwrap();
        for (a, b) in expected.data.iter().zip(&got.data) {
            assert!((a - b).abs() <= 1e-3 * a.abs().max(1.0), "{a} vs {b}");
        }
    }

    #[test]
    fn streaming_reports_missing_rows() {
        let mut stream = AreaResampler::new(8, 8, 4, 4, 3);
        stream.push_rows(0, &[0.0; 8 * 3 * 4]);
        assert!(stream.finish().is_err());
    }

    #[test]
    fn mip_chain_reaches_1x1_and_preserves_mean() {
        let base = noise_image(64, 32, 5);
        let mean = channel_means(&base);
        let chain = mip_chain(base);
        assert_eq!(chain.len(), 7);
        for (level, image) in chain.iter().enumerate() {
            assert_eq!((image.width, image.height), mip_size(64, 32, level));
            assert_means_close(mean, channel_means(image));
        }
        let last = chain.last().unwrap();
        assert_eq!((last.width, last.height), (1, 1));

        // Odd sizes too.
        let chain = mip_chain(noise_image(5, 3, 9));
        let dims: Vec<_> = chain.iter().map(|i| (i.width, i.height)).collect();
        assert_eq!(dims, vec![(5, 3), (2, 1), (1, 1)]);
    }

    #[test]
    fn single_channel_matches_rgb() {
        let rgb = noise_image(19, 11, 13);
        let mono = LinearImage {
            width: 19,
            height: 11,
            channels: 1,
            data: rgb.data.iter().step_by(3).copied().collect(),
        };
        let a = resample(&rgb, 7, 4);
        let b = resample(&mono, 7, 4);
        assert_eq!(b.channels, 1);
        for (x, y) in a.data.iter().step_by(3).zip(&b.data) {
            assert!((x - y).abs() <= 1e-4 * x.abs().max(1.0));
        }
        let mut stream = AreaResampler::new(19, 11, 7, 4, 1);
        stream.push_rows(0, &mono.data);
        let c = stream.finish().unwrap();
        for (x, y) in b.data.iter().zip(&c.data) {
            assert!((x - y).abs() <= 1e-4 * x.abs().max(1.0));
        }
    }

    #[test]
    fn mip_counts() {
        assert_eq!(mip_count(16384, 8192), 15);
        assert_eq!(mip_count(1024, 512), 11);
        assert_eq!(mip_count(1, 1), 1);
        assert_eq!(mip_count(5, 3), 3);
    }
}
