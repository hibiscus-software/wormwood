/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Blade strips cut out of a texture atlas.
//!
//! A plant model's atlas packs its blades as UV islands among colour padding.
//! The grass shader wants plain blade surface: each listed rectangle is one
//! nearly straight run of a single blade, root at the top. It is cut into
//! `segments` pieces along its length, every piece is area-resampled to
//! `strip_width × piece height`, and the pieces are laid side by side. The
//! result is a strip atlas the shader indexes by strip, with `v` running
//! from root (0) to tip (1).

use serde::Deserialize;

use crate::filter::{self, LinearImage};

#[derive(Deserialize, Clone, Debug)]
pub struct Strips {
    /// Source rectangles `(x, y, width, height)` in source pixels.
    pub rects: Vec<(usize, usize, usize, usize)>,
    /// Pieces each rectangle is cut into along its height.
    pub segments: usize,
    /// Width of one strip in the output, pixels.
    pub strip_width: usize,
}

impl Strips {
    fn piece_height(&self) -> usize {
        self.rects
            .iter()
            .map(|&(_, _, _, h)| h / self.segments.max(1))
            .min()
            .unwrap_or(0)
    }

    /// Size of the assembled strip atlas.
    pub fn output_size(&self) -> (usize, usize) {
        (
            self.rects.len() * self.segments * self.strip_width,
            self.piece_height(),
        )
    }

    pub fn validate(&self, (src_w, src_h): (usize, usize)) -> Result<(), String> {
        if self.rects.is_empty() || self.segments == 0 || self.strip_width == 0 {
            return Err("strips need rects, segments and strip_width".into());
        }
        for &(x, y, w, h) in &self.rects {
            if w == 0 || h < self.segments || x + w > src_w || y + h > src_h {
                return Err(format!(
                    "strip ({x}, {y}, {w}, {h}) is empty or outside the {src_w}x{src_h} source"
                ));
            }
        }
        Ok(())
    }

    /// Cuts the strips out of `source` (at full source resolution).
    pub fn assemble(&self, source: &LinearImage) -> LinearImage {
        let (out_w, out_h) = self.output_size();
        let channels = source.channels;
        let mut data = vec![0.0f32; out_w * out_h * channels];
        let mut column = 0;
        for &(x, y, w, h) in &self.rects {
            let piece = h / self.segments;
            for segment in 0..self.segments {
                let cut = crop(source, x, y + segment * piece, w, piece);
                let strip = filter::resample(&cut, self.strip_width, out_h);
                for row in 0..out_h {
                    let dst = (row * out_w + column) * channels;
                    data[dst..dst + self.strip_width * channels].copy_from_slice(strip.row(row));
                }
                column += self.strip_width;
            }
        }
        LinearImage {
            width: out_w,
            height: out_h,
            channels,
            data,
        }
    }
}

fn crop(source: &LinearImage, x: usize, y: usize, width: usize, height: usize) -> LinearImage {
    let channels = source.channels;
    let mut data = Vec::with_capacity(width * height * channels);
    for row in y..y + height {
        data.extend_from_slice(&source.row(row)[x * channels..(x + width) * channels]);
    }
    LinearImage {
        width,
        height,
        channels,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_are_cut_and_laid_side_by_side() {
        // 8×8 single channel: value = column index.
        let source = LinearImage {
            width: 8,
            height: 8,
            channels: 1,
            data: (0..64).map(|i| (i % 8) as f32).collect(),
        };
        let strips = Strips {
            rects: vec![(2, 0, 2, 8), (6, 0, 2, 8)],
            segments: 2,
            strip_width: 1,
        };
        strips.validate((8, 8)).unwrap();
        assert_eq!(strips.output_size(), (4, 4));
        let out = strips.assemble(&source);
        // Columns 2,3 average to 2.5; columns 6,7 to 6.5; two segments each.
        for row in 0..4 {
            assert_eq!(out.row(row), &[2.5, 2.5, 6.5, 6.5]);
        }
        assert!(strips.validate((7, 8)).is_err());
    }
}
