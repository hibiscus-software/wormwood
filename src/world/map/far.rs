/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The land far beyond a map, as coarse rasters: heights and a colour for
//! a wide square round it (`far.json` in the map's folder). The far
//! terrain is drawn from them (`world::terrain::far`); nothing collides
//! with them and nothing grows from them.
//!
//! The first slice's rasters are a **placeholder**: noise from
//! `tools/map/gen_far_placeholder.py`, shaped to meet the slice at its
//! edge. Handoff M6 replaces them with the map's own.

use std::{path::Path, sync::Arc};

use bevy::prelude::*;
use serde::Deserialize;

use super::{folder, grey16, rgb8};

const FAR_FILE: &str = "far.json";

#[derive(Deserialize)]
struct File {
    origin_xz: [f32; 2],
    side: usize,
    cell_m: f32,
    height: HeightFile,
    colour: ColourFile,
}

#[derive(Deserialize)]
struct HeightFile {
    file: String,
    min_m: f32,
    max_m: f32,
}

#[derive(Deserialize)]
struct ColourFile {
    file: String,
}

/// The coarse rasters of the land round a map.
#[derive(Clone, Debug)]
pub struct FarLand {
    /// World XZ of sample (0, 0), the -X, -Z corner.
    origin: Vec2,
    /// Samples a side.
    side: usize,
    /// Metres between samples.
    cell: f32,
    /// The height a sample of 0 stands for, and metres a step of it.
    low: f32,
    step: f32,
    heights: Arc<[u16]>,
    /// sRGB, three bytes a sample.
    colour: Arc<[u8]>,
}

impl FarLand {
    /// The rasters of the map `name`, displaced by `offset` as the map is.
    /// `Ok(None)` for a map that has none.
    pub fn load(name: &str, offset: Vec2) -> Result<Option<Self>, String> {
        let folder = folder(name);
        let path = folder.join(FAR_FILE);
        if !path.exists() {
            return Ok(None);
        }
        Self::read(&folder, &path, offset).map(Some)
    }

    fn read(folder: &Path, path: &Path, offset: Vec2) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
        let file: File =
            serde_json::from_str(&text).map_err(|err| format!("{}: {err}", path.display()))?;
        if file.side < 2 || file.cell_m <= 0.0 || file.height.max_m <= file.height.min_m {
            return Err(format!("{}: not a raster", path.display()));
        }
        Ok(Self {
            origin: Vec2::from(file.origin_xz) + offset,
            side: file.side,
            cell: file.cell_m,
            low: file.height.min_m,
            step: (file.height.max_m - file.height.min_m) / 65535.0,
            heights: grey16(&folder.join(&file.height.file), file.side)?.into(),
            colour: rgb8(&folder.join(&file.colour.file), file.side)?.into(),
        })
    }

    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    pub fn side(&self) -> usize {
        self.side
    }

    pub fn cell(&self) -> f32 {
        self.cell
    }

    /// The edge of the square, metres.
    #[cfg(test)]
    pub fn size(&self) -> f32 {
        (self.side - 1) as f32 * self.cell
    }

    /// The height a sample of 0 stands for, and metres a step of it.
    pub fn decode(&self) -> (f32, f32) {
        (self.low, self.step)
    }

    /// The samples as they are stored, row by row from -Z.
    pub fn samples(&self) -> &[u16] {
        &self.heights
    }

    /// The colour of a sample, sRGB bytes.
    pub fn colour(&self, col: usize, row: usize) -> [u8; 3] {
        let i = (row * self.side + col) * 3;
        [self.colour[i], self.colour[i + 1], self.colour[i + 2]]
    }

    pub fn sample(&self, col: usize, row: usize) -> f32 {
        self.low + self.step * f32::from(self.heights[row * self.side + col])
    }

    /// The height of the far land at world XZ, between its samples; the
    /// edge's height beyond the square. As `far.wesl` reads it.
    pub fn height_at(&self, xz: Vec2) -> f32 {
        let last = (self.side - 1) as f32;
        let g = ((xz - self.origin) / self.cell).clamp(Vec2::ZERO, Vec2::splat(last));
        let (col, row) = (
            (g.x as usize).min(self.side - 2),
            (g.y as usize).min(self.side - 2),
        );
        let (fx, fz) = (g.x - col as f32, g.y - row as f32);
        let north =
            self.sample(col, row) + fx * (self.sample(col + 1, row) - self.sample(col, row));
        let south = self.sample(col, row + 1)
            + fx * (self.sample(col + 1, row + 1) - self.sample(col, row + 1));
        north + fz * (south - north)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::OnceLock;

    use super::*;
    use crate::world::map::tests::slice01;

    /// The first slice's far land, read once for all the tests.
    pub fn slice01_far() -> &'static FarLand {
        static FAR: OnceLock<FarLand> = OnceLock::new();
        FAR.get_or_init(|| {
            FarLand::load("slice01", slice01().0.offset)
                .expect("far.json reads")
                .expect("slice01 has far land")
        })
    }

    /// The placeholder is a 64 km square round the slice, and its heights
    /// are the slice's where the slice ends.
    #[test]
    fn the_far_land_lies_round_the_slice_and_meets_its_edge() {
        let (map, heightmap) = slice01();
        let far = slice01_far();
        assert_eq!((far.side(), far.cell()), (2001, 32.0));
        assert_eq!(far.size(), 64_000.0);
        assert_eq!(far.origin(), map.place(Vec2::splat(-32_000.0)));
        let (low, high) = (heightmap.origin(), heightmap.origin() + heightmap.size());
        assert!(far.origin().cmplt(low).all() && (far.origin() + far.size()).cmpgt(high).all());

        let last = heightmap.side() - 1;
        let (mut worst, mut sum, mut count) = (0.0f32, 0.0, 0);
        for i in (0..=last).step_by(8) {
            for (col, row) in [(i, 0), (i, last), (0, i), (last, i)] {
                let at = heightmap.sample_position(col, row);
                let apart = (far.height_at(at.xz()) - at.y).abs();
                worst = worst.max(apart);
                sum += apart;
                count += 1;
            }
        }
        println!(
            "far land against the slice's edge: {:.2} m apart on average, {worst:.2} m at worst",
            sum / count as f32
        );
        // A 32 m raster cannot follow 1 m ground: the banks of the river
        // are where it is furthest off.
        assert!(sum / (count as f32) < 1.0);
        assert!(worst < 6.0, "{worst} m at the edge");
    }
}
