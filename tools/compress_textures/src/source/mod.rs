/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Source decoding. Every source is area-resampled straight into the largest
//! output size while it is decoded, in linear light.

mod height_tiff;
mod openexr;
mod raster;

use std::path::Path;

use crate::{color::Transfer, filter::LinearImage};

fn is_exr(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exr"))
}

/// Pixel size of the source, read from its header only.
pub fn dimensions(path: &Path) -> Result<(usize, usize), String> {
    if is_exr(path) {
        openexr::dimensions(path)
    } else {
        raster::dimensions(path)
    }
}

/// Decodes `path` and resamples it to `width × height` linear RGB.
pub fn load(
    path: &Path,
    transfer: Transfer,
    width: usize,
    height: usize,
) -> Result<LinearImage, String> {
    if is_exr(path) {
        if transfer != Transfer::Linear {
            return Err(format!(
                "{}: EXR data is linear; set `transfer: Linear`",
                path.display()
            ));
        }
        openexr::load(path, width, height)
    } else {
        raster::load(path, transfer, width, height)
    }
}

/// Pixel size of a single-channel float height map.
pub fn height_dimensions(path: &Path) -> Result<(usize, usize), String> {
    height_tiff::dimensions(path)
}

/// Decodes a float height map and resamples it to `width × height`
/// (one channel, source units).
pub fn load_height(path: &Path, width: usize, height: usize) -> Result<LinearImage, String> {
    height_tiff::load(path, width, height)
}

/// Prints decode progress in 10% steps.
struct Progress {
    total: usize,
    done: usize,
    last_decile: usize,
}

impl Progress {
    fn new(total: usize) -> Self {
        Self {
            total,
            done: 0,
            last_decile: 0,
        }
    }

    fn advance(&mut self, rows: usize) {
        self.done += rows;
        let decile = self.done * 10 / self.total.max(1);
        if decile > self.last_decile {
            self.last_decile = decile;
            println!("    resampled {}%", decile * 10);
        }
    }
}
