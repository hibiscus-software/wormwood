/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Whether a sheet of frames is on the grid the effects draw from
//! (handoff W6b), and how bright what is in its cells is.
//!
//! The sheets come as images and are drawn compressed, and a compressed
//! sheet's texels cannot be read by the game. So the check is made on
//! the images, before they are compressed: the tests here read the
//! delivered images where they are on the machine
//! (`assets/source/weapons/effects/`, unpacked there by
//! `tools/weapons/import_weapons.py`), and the stand-ins the game makes
//! pass the same check. A sheet that fails it is not to be compressed.
//! This is for the tests only: nothing of it is in the game.

use bevy::prelude::*;

use super::sheet::{self, Cells, GRID, Sheet};

/// Texels at each side of a cell that are to be clear.
pub const BORDER: u32 = 2;

/// The least a texel of the glow sheet adds, of 255, for it to count:
/// that sheet has no alpha, and black adds nothing.
pub const GLOW_LEAST: u32 = 8;

/// Whether a texel has anything in it.
pub fn shows(sheet: Sheet, texel: [u8; 4]) -> bool {
    let alpha = u32::from(texel[3]);
    match sheet {
        Sheet::Glow => {
            let most = u32::from(texel[0].max(texel[1]).max(texel[2]));
            most * alpha > GLOW_LEAST * 255
        }
        Sheet::Dust | Sheet::Mark => alpha > 0,
    }
}

fn at(rgba: &[u8], side: u32, x: u32, y: u32) -> [u8; 4] {
    let index = ((y * side + x) * 4) as usize;
    [
        rgba[index],
        rgba[index + 1],
        rgba[index + 2],
        rgba[index + 3],
    ]
}

/// Checks an image (eight bits a channel, red, green, blue, alpha, rows
/// from the top) against the grid of `sheet`: it is square and its side
/// divides into [`GRID`] cells; every cell the sheet names has something
/// in it; every other cell is empty; and nothing is within [`BORDER`]
/// texels of the side of a cell. Gives the side of a cell in texels, or
/// what is wrong and in which cell.
pub fn check(sheet: Sheet, (width, height): (u32, u32), rgba: &[u8]) -> Result<u32, String> {
    if width != height {
        return Err(format!("{sheet:?}: {width} by {height} is not square"));
    }
    if width == 0 || !width.is_multiple_of(GRID) {
        return Err(format!(
            "{sheet:?}: a side of {width} is not {GRID} whole cells"
        ));
    }
    if rgba.len() != (width * height * 4) as usize {
        return Err(format!(
            "{sheet:?}: {} bytes are not {width} by {height} texels",
            rgba.len()
        ));
    }
    let cell = width / GRID;
    if cell <= BORDER * 2 {
        return Err(format!("{sheet:?}: cells of {cell} texels are all border"));
    }
    let named = sheet::cells(sheet);
    for index in 0..(GRID * GRID) as u8 {
        let named = named
            .iter()
            .any(|run| (run.first..run.first + run.count).contains(&index));
        let (left, top) = (
            u32::from(index) % GRID * cell,
            u32::from(index) / GRID * cell,
        );
        let mut any = false;
        for y in 0..cell {
            for x in 0..cell {
                if !shows(sheet, at(rgba, width, left + x, top + y)) {
                    continue;
                }
                if !named {
                    return Err(format!(
                        "{sheet:?} cell {index}: is to be empty, and has something at {x}, {y}"
                    ));
                }
                let edge = x.min(y).min(cell - 1 - x).min(cell - 1 - y);
                if edge < BORDER {
                    return Err(format!(
                        "{sheet:?} cell {index}: something at {x}, {y}, within {BORDER} texels \
                         of its side"
                    ));
                }
                any = true;
            }
        }
        if named && !any {
            return Err(format!("{sheet:?} cell {index}: nothing in it"));
        }
    }
    Ok(cell)
}

/// How bright a run of cells is, and how much of it there is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// The glow sheet: what a texel adds, averaged over the cells (linear
    /// light, white being 1). The other sheets: the brightness of what
    /// shows, averaged by how much of it shows.
    pub light: f32,
    /// The share of the cells that is covered: for the glow sheet the
    /// texels that count, for the others the alpha, averaged.
    pub cover: f32,
}

fn linear(value: u8) -> f32 {
    let c = f32::from(value) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Measures a run of cells of an image that is on the grid.
pub fn measure(sheet: Sheet, side: u32, rgba: &[u8], cells: Cells) -> Shown {
    let cell = side / GRID;
    let (mut light, mut weight, mut cover) = (0.0_f64, 0.0_f64, 0.0_f64);
    for index in cells.first..cells.first + cells.count {
        let (left, top) = (
            u32::from(index) % GRID * cell,
            u32::from(index) / GRID * cell,
        );
        for y in 0..cell {
            for x in 0..cell {
                let texel = at(rgba, side, left + x, top + y);
                let alpha = f64::from(texel[3]) / 255.0;
                let bright = f64::from(
                    0.2126 * linear(texel[0])
                        + 0.7152 * linear(texel[1])
                        + 0.0722 * linear(texel[2]),
                );
                light += bright * alpha;
                match sheet {
                    Sheet::Glow => {
                        weight += 1.0;
                        cover += f64::from(u8::from(shows(sheet, texel)));
                    }
                    Sheet::Dust | Sheet::Mark => {
                        weight += alpha;
                        cover += alpha;
                    }
                }
            }
        }
    }
    let texels = f64::from(u32::from(cells.count) * cell * cell);
    Shown {
        light: (light / weight.max(1e-9)) as f32,
        cover: (cover / texels.max(1.0)) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weapon::effects::{EffectsTuning, file};

    const SHEETS: [Sheet; 3] = [Sheet::Glow, Sheet::Dust, Sheet::Mark];

    /// The stand-in for a sheet: its side and its texels.
    fn stand_in(sheet: Sheet) -> (u32, Vec<u8>) {
        let image = sheet::image(sheet);
        (
            image.width(),
            image.data.expect("a stand-in has its texels"),
        )
    }

    /// A delivered image, if it is on this machine.
    fn delivered(name: &str) -> Option<((u32, u32), Vec<u8>)> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/source/weapons/effects/WPN_FX_V1_01_Runtime")
            .join(format!("{name}.png"));
        if !path.is_file() {
            println!("{}: not on this machine, not checked", path.display());
            return None;
        }
        let image = image::open(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .to_rgba8();
        Some((image.dimensions(), image.into_raw()))
    }

    fn put(rgba: &mut [u8], side: u32, x: u32, y: u32, texel: [u8; 4]) {
        let index = ((y * side + x) * 4) as usize;
        rgba[index..index + 4].copy_from_slice(&texel);
    }

    /// The stand-ins are on the grid, with cells of their own size.
    #[test]
    fn the_stand_ins_are_on_the_grid() {
        for sheet in SHEETS {
            let (side, rgba) = stand_in(sheet);
            assert_eq!(check(sheet, (side, side), &rgba), Ok(sheet::CELL));
        }
    }

    /// A sheet that is not on the grid is refused, and the cell that is
    /// wrong is named: one that is not square or does not divide, a
    /// named cell with nothing in it, something in a cell that is to be
    /// empty, and something at the side of a cell.
    #[test]
    fn a_sheet_off_the_grid_is_refused_by_its_cell() {
        let (side, whole) = stand_in(Sheet::Dust);
        let cell = side / GRID;
        let refused = |size: (u32, u32), rgba: &[u8]| check(Sheet::Dust, size, rgba).unwrap_err();

        let wide = vec![0; (side * 2 * side * 4) as usize];
        assert!(refused((side * 2, side), &wide).contains("not square"));
        let odd = vec![0; (1001 * 1001 * 4) as usize];
        assert!(refused((1001, 1001), &odd).contains("whole cells"));
        assert!(refused((side, side), &whole[4..]).contains("bytes"));

        // Cell 17 (the second puff) wiped.
        let mut wiped = whole.clone();
        for y in 2 * cell..3 * cell {
            for x in cell..2 * cell {
                put(&mut wiped, side, x, y, [255, 255, 255, 0]);
            }
        }
        let error = refused((side, side), &wiped);
        assert!(
            error.contains("cell 17") && error.contains("nothing"),
            "{error}"
        );

        // The glow sheet's last cell is to be empty: a faint texel is
        // let be, a bright one is not.
        let (side, mut glow) = stand_in(Sheet::Glow);
        put(&mut glow, side, side - 40, side - 40, [8, 8, 8, 255]);
        assert_eq!(check(Sheet::Glow, (side, side), &glow), Ok(cell));
        put(&mut glow, side, side - 40, side - 40, [9, 4, 0, 255]);
        let error = check(Sheet::Glow, (side, side), &glow).unwrap_err();
        assert!(
            error.contains("cell 63") && error.contains("empty"),
            "{error}"
        );

        // Something one texel from the side of the first hole.
        let (side, mut marks) = stand_in(Sheet::Mark);
        put(&mut marks, side, cell / 2, 1, [90, 60, 40, 200]);
        let error = check(Sheet::Mark, (side, side), &marks).unwrap_err();
        assert!(
            error.contains("cell 0") && error.contains("side"),
            "{error}"
        );
        put(&mut marks, side, cell / 2, 1, [0; 4]);
        put(&mut marks, side, cell / 2, 2, [90, 60, 40, 200]);
        assert_eq!(check(Sheet::Mark, (side, side), &marks), Ok(cell));
    }

    /// The delivered sheets are on the grid, cell for cell; the marks'
    /// relief covers what the marks cover. Each is printed for the
    /// report. A machine without the images checks nothing here.
    #[test]
    fn the_delivered_sheets_are_on_the_grid() {
        for sheet in SHEETS {
            let Some((size, rgba)) = delivered(file::name(sheet)) else {
                continue;
            };
            let cell = check(sheet, size, &rgba).unwrap_or_else(|error| panic!("{error}"));
            println!(
                "{}: {} by {}, cells of {cell}, on the grid",
                file::name(sheet),
                size.0,
                size.1
            );
        }
        let (Some((size, relief)), Some((_, marks))) = (
            delivered(file::MARK_NORMAL),
            delivered(file::name(Sheet::Mark)),
        ) else {
            return;
        };
        check(Sheet::Mark, size, &relief).unwrap_or_else(|error| panic!("{error}"));
        let same = relief
            .chunks_exact(4)
            .zip(marks.chunks_exact(4))
            .all(|(relief, mark)| relief[3] == mark[3]);
        assert!(same, "the relief's alpha is the marks'");
        println!("{}: on the grid, its alpha the marks'", file::MARK_NORMAL);
    }

    /// How bright each run of cells is in the stand-in and in the
    /// delivered sheet, printed for the report; and the gains in the
    /// data are what makes up the difference.
    ///
    /// The glow sheet is added to the picture, so its measure is what a
    /// texel adds. The real ball adds more than the stand-in's and a
    /// real jet less, so one gain cannot bring both back: it is set so
    /// that the whole flash of each muzzle in the data (its ball and
    /// its jets, by their sizes) is within three tenths of what the
    /// stand-in gave with the jets as narrow as W5 had them. The sparks
    /// have a brightness of their own in the data. The dust sheet's
    /// grey cells take a tint that was set against a white stand-in:
    /// its gain brings the smoke and the puffs to white. The marks have
    /// no tint and are drawn as they came.
    #[test]
    fn the_gains_make_up_for_the_real_sheets() {
        let tuning = EffectsTuning::from_repository();
        let gains = tuning.sheets;
        for sheet in SHEETS {
            let Some(((side, _), real)) = delivered(file::name(sheet)) else {
                continue;
            };
            let (stand_side, made) = stand_in(sheet);
            let (mut ratios, mut lights) = (Vec::new(), Vec::new());
            for run in sheet::cells(sheet) {
                let was = measure(sheet, stand_side, &made, run);
                let is = measure(sheet, side, &real, run);
                println!(
                    "{sheet:?} cells {:>2} to {:>2}: stand-in light {:.4} cover {:.4}, \
                     delivered light {:.4} cover {:.4}, light x{:.2}, cover x{:.2}",
                    run.first,
                    run.first + run.count - 1,
                    was.light,
                    was.cover,
                    is.light,
                    is.cover,
                    is.light / was.light,
                    is.cover / was.cover,
                );
                ratios.push(is.light / was.light);
                lights.push((was.light, is.light));
            }
            match sheet {
                Sheet::Glow => {
                    let ((ball_was, ball_is), (jet_was, jet_is)) = (lights[0], lights[1]);
                    let flash = &tuning.flash;
                    let ports = &flash.devices["MOD_MUZZLE_PWS_FRC_TRIAD"];
                    // Each muzzle, and how wide W5 had its jets.
                    for (name, device, narrow) in
                        [("bare", &flash.bare, 0.5), ("three ports", ports, 0.45)]
                    {
                        let ball = device.ball_m * device.ball_m;
                        let jets = device.forward_m.powi(2)
                            + device.jets.iter().map(|(_, long)| long * long).sum::<f32>();
                        let was = ball_was * ball + jet_was * jets * narrow;
                        let is = (ball_is * ball + jet_is * jets * device.jet_wide) * gains.glow;
                        println!("Glow, {name}: the flash adds x{:.2}", is / was);
                        assert!((0.7..=1.3).contains(&(is / was)), "{name}: {}", is / was);
                    }
                }
                Sheet::Dust => {
                    let grey = (ratios[0] + ratios[1]) * 0.5 * gains.dust;
                    println!("Dust: the smoke and the puffs are x{grey:.2} of white");
                    assert!((0.9..=1.1).contains(&grey), "dust: {grey}");
                }
                Sheet::Mark => assert_eq!(gains.mark, 1.0),
            }
        }
    }
}
